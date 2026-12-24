use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::io::{self, Write as _};
#[cfg(unix)]
use std::os::unix::fs::{OpenOptionsExt as _, PermissionsExt as _};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Duration;

use futures::channel::mpsc::{UnboundedReceiver, unbounded};
use gpui_kit::{Bounds, Pixels, Size, WindowBounds, size};
use serde::{Deserialize, Serialize};

use crate::jellyfin::{Session, Sort};
use crate::shaders::ShaderProfile;

/// Remembered picks for one Movie or Episode. Unset keys are not written, so a
/// config without them keeps its shape.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TrackChoice {
    /// Legacy mpv track ids: never read, since an id cannot identify a track across
    /// routes; kept so an older tbis reading this config still finds its picks.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub audio: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subtitle: Option<i64>,
    pub subtitle_off: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub audio_key: Option<TrackKey>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subtitle_key: Option<TrackKey>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub secondary_key: Option<TrackKey>,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct TrackKey {
    /// Only populated when the stream is the unchanged source container.
    pub source_index: Option<i64>,
    pub title: Option<String>,
    pub lang: Option<String>,
    pub external: bool,
}

/// A remembered audio/subtitle language, scoped to one Series (or, as `TrackPrefs`'s
/// own fields, to the whole app). `subtitles_enabled: None` means "never picked at this
/// scope" -- distinct from `Some(false)`, an explicit off, so it falls through to a
/// wider scope instead of wrongly suppressing that scope's own subtitles.
#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct LanguagePref {
    #[serde(default)]
    pub audio_lang: Option<String>,
    #[serde(default)]
    pub subtitle_lang: Option<String>,
    #[serde(default)]
    pub subtitles_enabled: Option<bool>,
}

#[derive(Clone, Copy, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ItemPlaybackPrefs {
    pub speed: Option<f64>,
    pub bitrate_set: bool,
    pub max_bitrate_mbps: Option<u32>,
    pub subtitle_delay: Option<f64>,
}

/// One account's audio/subtitle and playback memory: exact per-item picks, a per-series
/// language (an Episode never played before still comes up in the language the rest
/// of its Series was watched in, without dragging that pick into an unrelated Series
/// or Movie), and an account-wide language of last resort for content with no series
/// (Movies) or no pick yet.
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct TrackPrefs {
    #[serde(default)]
    pub memory: HashMap<String, TrackChoice>,
    #[serde(default)]
    pub playback: HashMap<String, ItemPlaybackPrefs>,
    #[serde(default)]
    pub series: HashMap<String, LanguagePref>,
    #[serde(default)]
    pub global: LanguagePref,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Config {
    /// Survives Log out, so the server sees one device per install.
    pub device_id: String,
    #[serde(skip)]
    load_failed: bool,
    #[serde(skip)]
    load_error: Option<String>,
    pub session: Option<Session>,
    #[serde(default)]
    pub movies_sort: Sort,
    #[serde(default)]
    pub series_sort: Sort,
    #[serde(default = "full_volume")]
    pub volume: f64,
    /// Track memory per server URL, then Jellyfin user id (never the token).
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    account_track_prefs: HashMap<String, HashMap<String, TrackPrefs>>,
    /// The one shared memory of older versions. `load` moves it to the saved session's
    /// account, or to `unowned_track_prefs` without one.
    #[serde(
        default,
        rename = "track_prefs",
        skip_serializing_if = "Option::is_none"
    )]
    legacy_track_prefs: Option<TrackPrefs>,
    /// Older memory saved with no session: its owner is unknown, so it is kept on disk
    /// but never applied.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    unowned_track_prefs: Option<TrackPrefs>,
    #[serde(default)]
    pub muted: bool,
    /// Settings' preferred languages; below per-item/per-Series memory, above the
    /// app-wide learned language.
    #[serde(default)]
    pub language: LanguagePref,
    /// Text-subtitle look (Settings), for the Player and PiP.
    #[serde(default)]
    pub subtitles: SubtitleStyle,
    /// Streaming cap in Mbps (Settings); `None` always direct plays.
    #[serde(default)]
    pub max_bitrate_mbps: Option<u32>,
    /// Upscaling shaders the Player starts with (Settings).
    #[serde(default)]
    pub shaders: ShaderProfile,
    /// mpv rendering profile the Player starts with (Settings).
    #[serde(default)]
    pub video_quality: VideoQuality,
    /// Player seek distances (Settings).
    #[serde(default)]
    pub seek: SeekSteps,
    /// Recent search queries, newest first.
    #[serde(default)]
    pub recent_searches: Vec<String>,
    /// Last window size/position, restored on launch.
    #[serde(default)]
    pub window: Option<WindowState>,
    /// Theme name (Settings); `None` is the default theme.
    #[serde(default)]
    pub theme: Option<String>,
    /// The user's own theme JSON as pasted or imported (Settings); `theme::CUSTOM` selects it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_theme: Option<String>,
    #[serde(default)]
    pub hide_spoilers: HideSpoilers,
    #[serde(default)]
    pub backdrops: ShowBackdrops,
    /// Home layout (Settings).
    #[serde(default)]
    pub home_layout: HomeLayout,
    /// Movies and Series as one grid, or with a tab per Library (Settings).
    #[serde(default)]
    pub library_grouping: LibraryGrouping,
    #[serde(default)]
    pub auto_skip: AutoSkip,
    /// Audio passthrough and loudness normalization (Settings), for the Player and PiP.
    #[serde(default)]
    pub audio: AudioStyle,
}

/// Streaming caps offered in Settings and the Player; `None` plays the original file.
pub const BITRATE_CAPS: [(Option<u32>, &str); 6] = [
    (None, "Original"),
    (Some(40), "40 Mbps"),
    (Some(20), "20 Mbps"),
    (Some(10), "10 Mbps"),
    (Some(4), "4 Mbps"),
    (Some(2), "2 Mbps"),
];

/// Blur the stills and hide the descriptions of unwatched Episodes (Settings).
/// Also an app global, so Episode lists read the live value.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct HideSpoilers(pub bool);

impl gpui_kit::Global for HideSpoilers {}

impl Default for HideSpoilers {
    fn default() -> Self {
        Self(true)
    }
}

/// Skip intros and credits without asking (Settings).
/// Also an app global, so the Player reads the live value.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct AutoSkip(pub bool);

impl gpui_kit::Global for AutoSkip {}

impl Default for AutoSkip {
    fn default() -> Self {
        Self(true)
    }
}

/// Dimmed library backdrops behind Home, Movies and Series (Settings); on by default.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ShowBackdrops(pub bool);

impl Default for ShowBackdrops {
    fn default() -> Self {
        Self(true)
    }
}

/// Text-subtitle styling; image subtitles (PGS/VobSub) keep their own look.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct SubtitleStyle {
    /// Percent of mpv's default size.
    pub scale: u16,
    /// `#RRGGBB`.
    pub color: String,
    /// Vertical position, 100 = mpv's default bottom placement, lower is higher up.
    pub position: u8,
    /// Dark box behind the text instead of an outline.
    pub background: bool,
}

impl Default for SubtitleStyle {
    fn default() -> Self {
        Self {
            scale: 100,
            color: "#FFFFFF".into(),
            position: 100,
            background: false,
        }
    }
}

/// mpv rendering profile the Player starts with (Settings).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum VideoQuality {
    Fast,
    Balanced,
    #[default]
    High,
}

impl VideoQuality {
    pub const ALL: [Self; 3] = [Self::Fast, Self::Balanced, Self::High];

    pub fn label(self) -> &'static str {
        match self {
            Self::Fast => "Fast",
            Self::Balanced => "Balanced",
            Self::High => "High",
        }
    }

    /// mpv built-in profile to apply; `None` keeps mpv's defaults.
    pub fn mpv_profile(self) -> Option<&'static str> {
        match self {
            Self::Fast => Some("fast"),
            Self::Balanced => None,
            Self::High => Some("high-quality"),
        }
    }
}

/// How Home arranges its rows (Settings).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum HomeLayout {
    /// A Hero, Continue Watching, Next Up, then one row per Library.
    #[default]
    Modern,
    /// Continue Watching, Next Up, then Movies and Series rows merged from every Library.
    // configs saved before the rename say "Default"
    #[serde(alias = "Default")]
    Simple,
}

impl HomeLayout {
    pub const ALL: [Self; 2] = [Self::Modern, Self::Simple];

    pub fn label(self) -> &'static str {
        match self {
            Self::Modern => "Modern",
            Self::Simple => "Simple",
        }
    }
}

/// How the Movies and Series pages show several Libraries of one kind (Settings).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum LibraryGrouping {
    /// One grid merged from every Library.
    #[default]
    Merged,
    /// Tabs: All, then one per Library.
    Separate,
}

impl LibraryGrouping {
    pub const ALL: [Self; 2] = [Self::Merged, Self::Separate];

    pub fn label(self) -> &'static str {
        match self {
            Self::Merged => "Merged",
            Self::Separate => "Separate",
        }
    }
}

/// Bitstream passthrough to an AV receiver, and loudness normalization (Settings).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct AudioStyle {
    /// AC3/DTS/E-AC3 sent to the receiver undecoded, in CoreAudio exclusive mode.
    pub passthrough: bool,
    /// "Night mode": mpv's `dynaudnorm` af filter evens out quiet and loud passages.
    pub loudness_norm: bool,
}

impl AudioStyle {
    /// mpv options applying this style, shared by the Player and PiP.
    pub fn mpv_options(&self) -> Vec<(&'static str, String)> {
        let mut options = vec![
            (
                "audio-spdif",
                if self.passthrough {
                    "ac3,dts,eac3".to_string()
                } else {
                    String::new()
                },
            ),
            (
                "af",
                if self.loudness_norm {
                    "dynaudnorm".to_string()
                } else {
                    String::new()
                },
            ),
        ];
        // only when on, so a user's own `audio-exclusive` in mpv.conf still applies
        if self.passthrough {
            options.push(("audio-exclusive", "yes".to_string()));
        }
        options
    }
}

/// Seconds per seek: `short` for arrows (and media keys), `long` for Option+arrows.
/// Also an app global, so the Player and shortcuts help read the live values.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SeekSteps {
    pub short: u32,
    pub long: u32,
}

impl Default for SeekSteps {
    fn default() -> Self {
        Self {
            short: 10,
            long: 60,
        }
    }
}

impl gpui_kit::Global for SeekSteps {}

impl SubtitleStyle {
    /// mpv options applying this style, shared by the Player and PiP.
    pub fn mpv_options(&self) -> [(&'static str, String); 4] {
        [
            ("sub-scale", format!("{}", f64::from(self.scale) / 100.)),
            ("sub-color", self.color.clone()),
            ("sub-pos", self.position.to_string()),
            (
                "sub-border-style",
                if self.background {
                    "background-box"
                } else {
                    "outline-and-shadow"
                }
                .into(),
            ),
        ]
    }
}

/// Restore bounds of the main window; fullscreen is saved as its windowed bounds.
#[derive(Clone, Copy, Serialize, Deserialize)]
pub struct WindowState {
    pub bounds: Bounds<Pixels>,
    pub maximized: bool,
}

impl From<WindowBounds> for WindowState {
    fn from(bounds: WindowBounds) -> Self {
        match bounds {
            WindowBounds::Windowed(bounds) | WindowBounds::Fullscreen(bounds) => Self {
                bounds,
                maximized: false,
            },
            WindowBounds::Maximized(bounds) => Self {
                bounds,
                maximized: true,
            },
        }
    }
}

impl WindowState {
    /// `None` when no display shows any part of it (e.g. its monitor was unplugged).
    pub fn restore(self, displays: &[Bounds<Pixels>], min: Size<Pixels>) -> Option<WindowBounds> {
        if !displays.iter().any(|d| d.intersects(&self.bounds)) {
            return None;
        }
        let bounds = Bounds::new(
            self.bounds.origin,
            size(
                self.bounds.size.width.max(min.width),
                self.bounds.size.height.max(min.height),
            ),
        );
        Some(if self.maximized {
            WindowBounds::Maximized(bounds)
        } else {
            WindowBounds::Windowed(bounds)
        })
    }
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

    /// Older versions recorded no owner and kept the memory across logouts, so it may
    /// mix several accounts' picks; all of it goes to the saved session's account.
    fn claim_legacy_track_prefs(&mut self) {
        let Some(legacy) = self.legacy_track_prefs.take() else {
            return;
        };
        if self.session.is_some() {
            self.set_track_prefs(legacy);
        } else {
            self.unowned_track_prefs = Some(legacy);
        }
    }
}

fn full_volume() -> f64 {
    100.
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
                config.claim_legacy_track_prefs();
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

fn defaults() -> Config {
    Config {
        device_id: uuid::Uuid::new_v4().to_string(),
        load_failed: false,
        load_error: None,
        session: None,
        movies_sort: Sort::default(),
        series_sort: Sort::default(),
        volume: full_volume(),
        account_track_prefs: HashMap::new(),
        legacy_track_prefs: None,
        unowned_track_prefs: None,
        muted: false,
        language: LanguagePref::default(),
        window: None,
        subtitles: SubtitleStyle::default(),
        max_bitrate_mbps: None,
        shaders: ShaderProfile::Off,
        video_quality: VideoQuality::default(),
        seek: SeekSteps::default(),
        recent_searches: Vec::new(),
        theme: None,
        custom_theme: None,
        hide_spoilers: HideSpoilers::default(),
        backdrops: ShowBackdrops::default(),
        home_layout: HomeLayout::default(),
        library_grouping: LibraryGrouping::default(),
        auto_skip: AutoSkip::default(),
        audio: AudioStyle::default(),
    }
}

fn failed_config(error: &str) -> Config {
    let mut config = defaults();
    config.load_failed = true;
    config.load_error = Some(error.to_string());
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

/// How long login, logout and quit wait for the configuration to reach disk.
const BARRIER: Duration = Duration::from_secs(5);

/// How an ordinary save ended.
pub type Saved = Result<(), io::ErrorKind>;

struct Job {
    config: Box<Config>,
    what: &'static str,
    /// Set by a barrier, whose caller is waiting for this very write.
    done: Option<mpsc::Sender<io::Result<()>>>,
}

/// The one thread that writes the configuration. Snapshots reach disk in the order they
/// were given, so an older one can't undo a newer one, and an ordinary one a newer one
/// has already replaced is skipped. Dropping it lets the thread finish and exit.
pub struct Writer {
    jobs: mpsc::Sender<Job>,
}

impl Writer {
    /// The writer of the user's configuration, and how each ordinary save ended.
    pub fn new() -> (Self, UnboundedReceiver<Saved>) {
        let path = path();
        Self::writing(move |config| save_to(config, &path))
    }

    fn writing(
        mut write: impl FnMut(&Config) -> io::Result<()> + Send + 'static,
    ) -> (Self, UnboundedReceiver<Saved>) {
        let (jobs, queue) = mpsc::channel::<Job>();
        let (saved, results) = unbounded();
        // should the thread not start, every save reports the closed channel
        let thread = std::thread::Builder::new().name("config-writer".into());
        let started = thread.spawn(move || {
            while let Ok(mut job) = queue.recv() {
                while job.done.is_none() {
                    let Ok(newer) = queue.try_recv() else { break };
                    job = newer;
                }
                let result = write(&job.config);
                if let Err(err) = &result {
                    // the kind only: an error can quote the configuration
                    crate::log::write(&format!("failed to save {}: {}", job.what, err.kind()));
                }
                match job.done {
                    Some(done) => drop(done.send(result)),
                    None => drop(saved.unbounded_send(result.map_err(|err| err.kind()))),
                }
            }
        });
        if let Err(err) = started {
            crate::log::write(&format!(
                "failed to start the config writer: {}",
                err.kind()
            ));
        }
        (Self { jobs }, results)
    }

    /// Queues an ordinary change; the result arrives on the receiver.
    pub fn save(&self, config: &Config, what: &'static str) {
        let job = Job {
            config: Box::new(config.clone()),
            what,
            done: None,
        };
        // only fails without a thread, which the next barrier reports
        drop(self.jobs.send(job));
    }

    /// Writes `config` after everything queued and waits for it, up to `BARRIER`.
    pub fn save_now(&self, config: &Config, what: &'static str) -> io::Result<()> {
        self.save_within(config, what, BARRIER)
    }

    fn save_within(&self, config: &Config, what: &'static str, wait: Duration) -> io::Result<()> {
        let (done, result) = mpsc::channel();
        let job = Job {
            config: Box::new(config.clone()),
            what,
            done: Some(done),
        };
        let stopped = || io::Error::other("the configuration writer stopped");
        self.jobs.send(job).map_err(|_| stopped())?;
        match result.recv_timeout(wait) {
            Ok(result) => result,
            Err(mpsc::RecvTimeoutError::Timeout) => Err(io::ErrorKind::TimedOut.into()),
            Err(mpsc::RecvTimeoutError::Disconnected) => Err(stopped()),
        }
    }

    /// Drops the session and its recent searches in memory and on disk. `Err` is the
    /// user-facing reason logout is not durably complete: the saved session may remain
    /// on disk.
    pub fn forget_session(&self, config: &mut Config) -> Result<(), String> {
        config.session = None;
        config.recent_searches.clear();
        self.save_now(config, "logout").map_err(|err| {
            format!("Logout is not durably complete: the saved session may remain on disk ({err}).")
        })
    }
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
    use super::{
        AudioStyle, Config, HomeLayout, LibraryGrouping, VideoQuality, WindowState, Writer,
        defaults, load_from, save_to,
    };
    use crate::jellyfin::Session;
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::sync::mpsc;
    use std::time::Duration;

    use gpui_kit::{Bounds, WindowBounds, point, px, size};

    fn forget_session_at(config: &mut super::Config, path: &Path) -> Result<(), String> {
        let path = path.to_path_buf();
        Writer::writing(move |config| save_to(config, &path))
            .0
            .forget_session(config)
    }

    /// A writer whose disk waits for a release per write, and the volumes and sessions
    /// it wrote.
    fn gated_writer() -> (Writer, mpsc::Receiver<(f64, bool)>, mpsc::Sender<()>) {
        let (wrote, written) = mpsc::channel();
        let (release, gate) = mpsc::channel::<()>();
        let (writer, _) = Writer::writing(move |config| {
            wrote
                .send((config.volume, config.session.is_some()))
                .unwrap();
            gate.recv().map_err(std::io::Error::other)
        });
        (writer, written, release)
    }

    #[test]
    fn a_slow_disk_skips_replaced_saves_and_never_restores_a_session() {
        let (writer, written, release) = gated_writer();
        let mut config = signed_in();
        config.volume = 1.;
        writer.save(&config, "test");
        // the first write is now stuck on the disk
        assert_eq!(written.recv().unwrap(), (1., true));
        for volume in [2., 3.] {
            config.volume = volume;
            writer.save(&config, "test");
        }
        for _ in 0..3 {
            release.send(()).unwrap();
        }
        writer.forget_session(&mut config).unwrap();
        // 2 is never written, 3 only if the disk got to it before the logout did, and
        // nothing follows the logout
        let writes: Vec<_> = written.try_iter().collect();
        assert!(
            matches!(writes[..], [(3., false)] | [(3., true), (3., false)]),
            "{writes:?}"
        );
    }

    #[test]
    fn a_barrier_gives_up_on_a_stuck_disk() {
        let (writer, _written, _release) = gated_writer();
        let err = writer
            .save_within(&signed_in(), "test", Duration::from_millis(20))
            .unwrap_err();
        assert_eq!(err.kind(), std::io::ErrorKind::TimedOut);
    }

    fn temp_path() -> PathBuf {
        std::env::temp_dir().join(format!("tbis-config-test-{}", uuid::Uuid::new_v4()))
    }

    const TOKEN: &str = "secret-access-token";

    fn signed_in() -> super::Config {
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
    fn playback_preferences_preserve_old_track_memory() {
        let mut prefs: super::TrackPrefs =
            serde_json::from_str(r#"{"memory":{"episode":{"audio":2,"subtitle":3}},"global":{}}"#)
                .unwrap();
        assert!(prefs.playback.is_empty());
        assert_eq!(prefs.memory["episode"].audio, Some(2));
        prefs.playback.insert(
            "episode".into(),
            super::ItemPlaybackPrefs {
                speed: Some(1.5),
                bitrate_set: true,
                max_bitrate_mbps: None,
                subtitle_delay: Some(-5.),
            },
        );
        let saved = serde_json::to_string(&prefs).unwrap();
        let loaded: super::TrackPrefs = serde_json::from_str(&saved).unwrap();
        assert_eq!(loaded.memory["episode"].subtitle, Some(3));
        let item = loaded.playback["episode"];
        assert_eq!(item.speed, Some(1.5));
        assert!(item.bitrate_set);
        assert_eq!(item.max_bitrate_mbps, None);
        assert_eq!(item.subtitle_delay, Some(-5.));
        assert!(!loaded.playback.contains_key("other"));
    }

    #[test]
    fn config_without_video_quality_loads_as_high() {
        let mut json = serde_json::to_value(defaults()).unwrap();
        json.as_object_mut().unwrap().remove("video_quality");
        let config: Config = serde_json::from_value(json).unwrap();
        assert_eq!(config.video_quality, VideoQuality::High);
    }

    #[test]
    fn config_without_home_layout_loads_as_modern() {
        let mut json = serde_json::to_value(defaults()).unwrap();
        json.as_object_mut().unwrap().remove("home_layout");
        let config: Config = serde_json::from_value(json).unwrap();
        assert_eq!(config.home_layout, HomeLayout::Modern);
    }

    #[test]
    fn saved_default_home_layout_loads_as_simple() {
        let mut json = serde_json::to_value(defaults()).unwrap();
        json["home_layout"] = "Default".into();
        let config: Config = serde_json::from_value(json).unwrap();
        assert_eq!(config.home_layout, HomeLayout::Simple);
    }

    #[test]
    fn config_without_library_grouping_loads_as_merged() {
        let mut json = serde_json::to_value(defaults()).unwrap();
        json.as_object_mut().unwrap().remove("library_grouping");
        let config: Config = serde_json::from_value(json).unwrap();
        assert_eq!(config.library_grouping, LibraryGrouping::Merged);
    }

    #[test]
    fn audio_exclusive_is_set_only_with_passthrough() {
        let exclusive = |passthrough| {
            AudioStyle {
                passthrough,
                loudness_norm: false,
            }
            .mpv_options()
            .into_iter()
            .find(|(name, _)| *name == "audio-exclusive")
            .map(|(_, value)| value)
        };
        assert_eq!(
            exclusive(false),
            None,
            "leaves the user's mpv.conf in charge"
        );
        assert_eq!(exclusive(true).as_deref(), Some("yes"));
    }

    fn account(server: &str, user_id: &str) -> Option<Session> {
        Some(Session {
            server: server.into(),
            user_id: user_id.into(),
            user_name: "Me".into(),
            token: TOKEN.into(),
        })
    }

    fn prefs_with_pick(audio: i64) -> super::TrackPrefs {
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
        config.theme = Some("picked theme".into());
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
        assert_eq!(restarted.theme.as_deref(), Some("picked theme"));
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

    /// A config file as older versions wrote it: one shared `track_prefs` map.
    fn legacy_file(session: Option<Session>) -> PathBuf {
        let path = temp_path();
        let mut json = serde_json::to_value(defaults()).unwrap();
        json["session"] = serde_json::to_value(session).unwrap();
        json["track_prefs"] = serde_json::to_value(prefs_with_pick(7)).unwrap();
        fs::write(&path, serde_json::to_vec(&json).unwrap()).unwrap();
        path
    }

    #[test]
    fn legacy_track_memory_goes_to_the_saved_account_only() {
        let path = legacy_file(account("http://one", "a"));
        let mut config = load_from(&path);
        assert_eq!(picked(&config), Some(7));
        save_to(&config, &path).unwrap();
        config = load_from(&path);
        assert_eq!(picked(&config), Some(7));
        config.session = account("http://one", "b");
        assert_eq!(picked(&config), None);
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn unowned_legacy_track_memory_is_kept_but_never_applied() {
        let path = legacy_file(None);
        let mut config = load_from(&path);
        config.session = account("http://one", "a");
        assert_eq!(picked(&config), None);
        save_to(&config, &path).unwrap();
        assert_eq!(picked(&load_from(&path)), None);
        let saved: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(saved["unowned_track_prefs"]["memory"]["item"]["audio"], 7);
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn restores_only_on_a_visible_display() {
        let display = Bounds::new(point(px(0.), px(0.)), size(px(1440.), px(900.)));
        let min = size(px(800.), px(560.));
        let saved = |x: f32, w: f32| WindowState {
            bounds: Bounds::new(point(px(x), px(40.)), size(px(w), px(700.))),
            maximized: false,
        };

        let Some(WindowBounds::Windowed(b)) = saved(100., 1000.).restore(&[display], min) else {
            panic!("on-screen bounds restore windowed");
        };
        assert_eq!(b.origin.x, px(100.));
        assert!(
            saved(3000., 1000.).restore(&[display], min).is_none(),
            "off-screen"
        );
        let Some(WindowBounds::Windowed(b)) = saved(100., 300.).restore(&[display], min) else {
            panic!();
        };
        assert_eq!(b.size.width, px(800.), "clamped to minimum");
    }
}
