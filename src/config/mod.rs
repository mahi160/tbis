//! The saved configuration: `prefs` holds the remembered picks, `settings` the types
//! Settings edits, `window` the window's place, and `writer` the thread that saves.

mod prefs;
mod settings;
mod window;
mod writer;

pub use prefs::*;
pub use settings::*;
pub use window::WindowState;
pub use writer::{BARRIER, Saved, Writer, logout_failed, within};

use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::io::{self, Write as _};
#[cfg(unix)]
use std::os::unix::fs::{OpenOptionsExt as _, PermissionsExt as _};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::jellyfin::{Session, Sort};

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Survives Log out, so the server sees one device per install.
    pub device_id: String,
    #[serde(skip)]
    load_failed: bool,
    #[serde(skip)]
    load_error: Option<String>,
    pub session: Option<Session>,
    pub movies_sort: Sort,
    pub series_sort: Sort,
    pub volume: f64,
    /// Track memory per server URL, then Jellyfin user id (never the token). The shared
    /// `track_prefs` map of older versions recorded no owner, so it is not read.
    #[serde(skip_serializing_if = "HashMap::is_empty")]
    account_track_prefs: HashMap<String, HashMap<String, TrackPrefs>>,
    pub muted: bool,
    /// Recent search queries, newest first.
    pub recent_searches: Vec<String>,
    /// Last window size/position, restored on launch.
    pub window: Option<WindowState>,
    /// What the Settings pages edit; its fields sit beside these in the file.
    #[serde(flatten)]
    pub settings: Settings,
}

impl Config {
    /// The signed-in account's track memory; empty for a new account or signed out.
    pub fn track_prefs(&self) -> TrackPrefs {
        self.session
            .as_ref()
            .and_then(|s| self.account_track_prefs.get(&s.server)?.get(&s.user_id))
            .cloned()
            .unwrap_or_default()
    }

    /// Remembers `prefs` for the signed-in account; dropped when signed out.
    pub fn set_track_prefs(&mut self, prefs: TrackPrefs) {
        if let Some(session) = &self.session {
            self.account_track_prefs
                .entry(session.server.clone())
                .or_default()
                .insert(session.user_id.clone(), prefs);
        }
    }
}

fn path() -> PathBuf {
    crate::support_dir::app_support_dir().join("config.json")
}

pub fn load() -> Config {
    load_from(&path())
}

fn load_from(path: &Path) -> Config {
    match fs::read(path) {
        Ok(bytes) => match serde_json::from_slice::<Config>(&bytes) {
            Ok(mut config) if !config.device_id.is_empty() => {
                // an older build's logout left the searches behind
                if config.session.is_none() {
                    config.recent_searches.clear();
                }
                config
            }
            Ok(_) => failed_config("configuration has an empty device identity"),
            Err(_) => failed_config("configuration is invalid JSON"),
        },
        Err(err) if err.kind() == io::ErrorKind::NotFound => defaults(),
        Err(err) => failed_config(&format!("could not read configuration: {err}")),
    }
}

/// What a setting absent from the file takes. The device identity has none: a file
/// without one is rejected.
impl Default for Config {
    fn default() -> Self {
        Self {
            device_id: String::new(),
            load_failed: false,
            load_error: None,
            session: None,
            movies_sort: Sort::default(),
            series_sort: Sort::default(),
            volume: 100.,
            account_track_prefs: HashMap::new(),
            muted: false,
            recent_searches: Vec::new(),
            window: None,
            settings: Settings::default(),
        }
    }
}

/// A first launch.
fn defaults() -> Config {
    Config {
        device_id: uuid::Uuid::new_v4().to_string(),
        ..Config::default()
    }
}

fn failed_config(error: &str) -> Config {
    let mut config = defaults();
    config.load_failed = true;
    config.load_error = Some(format!(
        "Could not load saved configuration ({error}). It was not overwritten; fix or move config.json to recover."
    ));
    config
}

/// `config` read-only when the data folder could not be locked: without the lock another
/// instance may be writing it, and a save could restore a signed-out session. A
/// filesystem that has no locks at all saves as ever.
pub fn without_ownership(mut config: Config, lock: &io::Error) -> Config {
    if lock.kind() == io::ErrorKind::Unsupported {
        return config;
    }
    config.load_failed = true;
    config.load_error.get_or_insert_with(|| {
        format!(
            "Could not lock the data folder ({}). Changes won't be saved; fix its permissions and restart tbis.",
            lock.kind()
        )
    });
    config
}

/// What `load` gives for a file it can't read; nothing is ever saved from it.
#[cfg(test)]
pub fn unloadable() -> Config {
    failed_config("test")
}

pub fn load_error(config: &Config) -> Option<&str> {
    config.load_error.as_deref()
}

/// Holds the access token in plaintext, so only the user may read it. On Windows the
/// per-user %APPDATA% ACL already restricts it.
fn save_to(config: &Config, path: &Path) -> io::Result<()> {
    if config.load_failed {
        return Err(io::Error::other(
            "configuration was not loaded; refusing to overwrite it",
        ));
    }
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("json.tmp");
    let _ = fs::remove_file(&tmp);
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    options.mode(0o600);
    let mut file = options.open(&tmp)?;
    file.write_all(&serde_json::to_vec_pretty(config)?)?;
    file.sync_all()?;
    #[cfg(unix)]
    fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600))?;
    fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    use std::io;

    use super::{
        Config, HomeLayout, LibraryGrouping, TrackPrefs, VideoQuality, WindowState, Writer,
        defaults, load_from, save_to,
    };
    use crate::jellyfin::Session;
    use std::fs;
    use std::path::{Path, PathBuf};

    use gpui_kit::{Bounds, point, px, size};

    fn forget_session_at(config: &mut Config, path: &Path) -> Result<(), String> {
        let path = path.to_path_buf();
        let writer = Writer::writing(move |config| save_to(config, &path)).0;
        futures::executor::block_on(writer.forget_session(config))
            .map_err(|err| super::logout_failed(&err))
    }

    fn temp_path() -> PathBuf {
        std::env::temp_dir().join(format!("tbis-config-test-{}", uuid::Uuid::new_v4()))
    }

    const TOKEN: &str = "secret-access-token";

    pub(super) fn signed_in() -> Config {
        let mut config = defaults();
        config.session = Some(Session {
            server: "http://jellyfin:8096".into(),
            user_id: "user".into(),
            user_name: "Me".into(),
            token: TOKEN.into(),
        });
        config
    }

    #[test]
    fn an_unlocked_data_folder_is_never_written() {
        let path = std::env::temp_dir().join(format!("tbis-unowned-{}", uuid::Uuid::new_v4()));
        let denied = io::Error::from(io::ErrorKind::PermissionDenied);
        let config = super::without_ownership(signed_in(), &denied);
        // still usable, only never saved
        assert!(config.session.is_some());
        assert!(super::load_error(&config).is_some());
        assert!(save_to(&config, &path).is_err());
        assert!(!path.exists());

        let no_locks = io::Error::from(io::ErrorKind::Unsupported);
        let config = super::without_ownership(signed_in(), &no_locks);
        assert!(super::load_error(&config).is_none());
    }

    #[test]
    fn logout_removes_the_saved_session_across_a_restart() {
        let path = temp_path();
        let mut config = signed_in();
        save_to(&config, &path).unwrap();
        assert!(load_from(&path).session.is_some());
        forget_session_at(&mut config, &path).unwrap();
        let restarted = load_from(&path);
        assert!(!restarted.load_failed);
        assert!(restarted.session.is_none());
        assert!(!fs::read_to_string(&path).unwrap().contains(TOKEN));
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn failed_logout_save_is_reported_without_the_token() {
        // a folder where the file goes: the final rename fails, the old file is untouched
        let path = temp_path();
        fs::create_dir(&path).unwrap();
        fs::write(path.join("keep"), TOKEN).unwrap();
        let mut config = signed_in();
        let err = forget_session_at(&mut config, &path).unwrap_err();
        assert!(err.contains("not durably complete"));
        assert!(err.contains("may remain on disk"));
        assert!(!err.contains(TOKEN));
        // the app still signs out: nothing authenticated is left to reactivate
        assert!(config.session.is_none());
        let _ = fs::remove_file(path.with_extension("json.tmp"));
        fs::remove_dir_all(path).unwrap();
    }

    #[test]
    fn expiry_with_an_unsaveable_config_still_signs_out_and_says_so() {
        // session expiry logs out the same way; a config that failed to load is never
        // overwritten, so the saved session stays and the user is told
        let path = temp_path();
        fs::write(&path, b"{").unwrap();
        let mut config = load_from(&path);
        config.session = signed_in().session;
        let err = forget_session_at(&mut config, &path).unwrap_err();
        assert!(err.contains("may remain on disk"));
        assert!(!err.contains(TOKEN));
        assert!(config.session.is_none());
        assert_eq!(fs::read(&path).unwrap(), b"{");
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn missing_configuration_creates_saveable_defaults() {
        let path = temp_path();
        let config = load_from(&path);
        assert!(!config.load_failed);
        assert!(!config.device_id.is_empty());
        save_to(&config, &path).unwrap();
        assert!(path.exists());
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn invalid_configuration_is_not_overwritten() {
        let path = temp_path();
        fs::write(&path, b"{").unwrap();
        let config = load_from(&path);
        assert!(config.load_failed);
        assert!(save_to(&config, &path).is_err());
        assert_eq!(fs::read(&path).unwrap(), b"{");
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn missing_settings_take_the_first_launch_values_but_not_a_device_identity() {
        let path = temp_path();
        fs::write(&path, br#"{"device_id":"d"}"#).unwrap();
        let mut first_launch = defaults();
        first_launch.device_id = "d".into();
        assert_eq!(
            serde_json::to_value(load_from(&path)).unwrap(),
            serde_json::to_value(first_launch).unwrap()
        );

        fs::write(&path, br#"{"volume":50}"#).unwrap();
        let config = load_from(&path);
        assert!(config.load_failed);
        assert!(save_to(&config, &path).is_err());
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn empty_device_identity_is_rejected_without_overwriting() {
        let path = temp_path();
        fs::write(&path, br#"{"device_id":""}"#).unwrap();
        let config = load_from(&path);
        assert!(config.load_failed);
        assert!(save_to(&config, &path).is_err());
        assert_eq!(fs::read(&path).unwrap(), br#"{"device_id":""}"#);
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn unreadable_configuration_is_not_first_launch() {
        let path = temp_path();
        fs::create_dir(&path).unwrap();
        let config = load_from(&path);
        assert!(config.load_failed);
        assert!(config.load_error.is_some());
        fs::remove_dir(path).unwrap();
    }

    #[test]
    fn valid_configuration_loads_and_remains_saveable() {
        let config = defaults();
        let bytes = serde_json::to_vec(&config).unwrap();
        let path = temp_path();
        fs::write(&path, bytes).unwrap();
        let loaded = load_from(&path);
        assert!(!loaded.load_failed);
        assert_eq!(loaded.device_id, config.device_id);
        save_to(&loaded, &path).unwrap();
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn config_without_video_quality_loads_as_high() {
        let mut json = serde_json::to_value(defaults()).unwrap();
        json.as_object_mut().unwrap().remove("video_quality");
        let config: Config = serde_json::from_value(json).unwrap();
        assert_eq!(config.settings.video_quality, VideoQuality::High);
    }

    #[test]
    fn config_without_home_layout_loads_as_modern() {
        let mut json = serde_json::to_value(defaults()).unwrap();
        json.as_object_mut().unwrap().remove("home_layout");
        let config: Config = serde_json::from_value(json).unwrap();
        assert_eq!(config.settings.home_layout, HomeLayout::Modern);
    }

    #[test]
    fn saved_default_home_layout_loads_as_simple() {
        let mut json = serde_json::to_value(defaults()).unwrap();
        json["home_layout"] = "Default".into();
        let config: Config = serde_json::from_value(json).unwrap();
        assert_eq!(config.settings.home_layout, HomeLayout::Simple);
    }

    #[test]
    fn config_without_library_grouping_loads_as_merged() {
        let mut json = serde_json::to_value(defaults()).unwrap();
        json.as_object_mut().unwrap().remove("library_grouping");
        let config: Config = serde_json::from_value(json).unwrap();
        assert_eq!(config.settings.library_grouping, LibraryGrouping::Merged);
    }

    fn account(server: &str, user_id: &str) -> Option<Session> {
        Some(Session {
            server: server.into(),
            user_id: user_id.into(),
            user_name: "Me".into(),
            token: TOKEN.into(),
        })
    }

    fn prefs_with_pick(audio: i64) -> TrackPrefs {
        serde_json::from_value(serde_json::json!({
            "memory": {"item": {"audio": audio, "subtitle": null}},
            "series": {"show": {"audio": "jpn", "subtitle": null}},
            "global": {}
        }))
        .unwrap()
    }

    fn picked(config: &Config) -> Option<i64> {
        config.track_prefs().memory.get("item")?.audio
    }

    #[test]
    fn logout_clears_recent_searches_and_keeps_device_settings() {
        let path = temp_path();
        let mut config = signed_in();
        config.recent_searches = vec!["private title".into()];
        config.settings.theme = Some("picked theme".into());
        config.window = Some(WindowState {
            bounds: Bounds::new(point(px(1.), px(2.)), size(px(900.), px(600.))),
            maximized: true,
        });
        let device_id = config.device_id.clone();
        save_to(&config, &path).unwrap();

        forget_session_at(&mut config, &path).unwrap();

        assert!(config.recent_searches.is_empty());
        let restarted = load_from(&path);
        assert!(restarted.recent_searches.is_empty());
        assert_eq!(restarted.settings.theme.as_deref(), Some("picked theme"));
        assert_eq!(restarted.device_id, device_id);
        assert!(restarted.window.is_some_and(|w| w.maximized));
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn searches_left_without_a_session_are_dropped() {
        let path = temp_path();
        // what an older build's logout wrote
        let mut config = defaults();
        config.recent_searches = vec!["private title".into()];
        save_to(&config, &path).unwrap();
        assert!(load_from(&path).recent_searches.is_empty());

        let mut config = signed_in();
        config.recent_searches = vec!["mine".into()];
        save_to(&config, &path).unwrap();
        assert_eq!(load_from(&path).recent_searches, ["mine"]);
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn track_memory_belongs_to_one_server_and_user() {
        let path = temp_path();
        let mut config = defaults();
        config.session = account("http://one", "a");
        config.set_track_prefs(prefs_with_pick(1));
        for (server, user) in [("http://one", "b"), ("http://two", "a")] {
            config.session = account(server, user);
            assert_eq!(picked(&config), None, "{server} {user}");
            assert!(config.track_prefs().series.is_empty());
        }
        config.set_track_prefs(prefs_with_pick(2));

        forget_session_at(&mut config, &path).unwrap();
        assert_eq!(picked(&config), None, "signed out");
        config.set_track_prefs(prefs_with_pick(9));

        let mut restarted = load_from(&path);
        restarted.session = account("http://one", "a");
        assert_eq!(picked(&restarted), Some(1));
        restarted.session = account("http://two", "a");
        assert_eq!(picked(&restarted), Some(2));
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn track_memory_without_an_owner_is_discarded() {
        let path = temp_path();
        // older versions' shared map, and where one saved signed out was parked
        for key in ["track_prefs", "unowned_track_prefs"] {
            let mut json = serde_json::to_value(signed_in()).unwrap();
            json[key] = serde_json::to_value(prefs_with_pick(7)).unwrap();
            fs::write(&path, serde_json::to_vec(&json).unwrap()).unwrap();

            let config = load_from(&path);

            assert!(!config.load_failed);
            assert_eq!(picked(&config), None, "{key}");
            save_to(&config, &path).unwrap();
            let saved: serde_json::Value =
                serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
            assert_eq!(saved.get(key), None);
        }
        fs::remove_file(path).unwrap();
    }
}
