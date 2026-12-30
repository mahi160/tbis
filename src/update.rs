//! Self-update from GitHub Releases (built by .github/workflows/release.yml):
//! find a newer release, download the zip for this OS, check it against the SHA-256
//! GitHub records for the asset (catches corruption) and the signature made with the
//! tbis release key (catches a replaced release), swap it in for the running app, and
//! relaunch.
//! macOS swaps the `tbis.app` bundle; Windows renames the running files aside in-process
//! (`bundle`). Linux has no self-update: `installed` is `None`. Only works when running
//! from an installed bundle.

use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context as _, Result, anyhow, ensure};
use aws_lc_rs::signature::{ED25519, UnparsedPublicKey};
use gpui_kit::http_client::{HttpClient, HttpRequestExt as _, RedirectPolicy, Request};
use sha2::{Digest as _, Sha256};

use crate::body::read_limited;
use crate::platform::update as native;

// Only the Windows updater installs through it; its tests run on every OS.
#[cfg(any(target_os = "windows", test))]
pub mod bundle;

/// A running installed copy of the app, which can replace itself.
pub trait Installed: Send {
    /// Ending of this platform's download among a release's assets.
    fn asset_suffix(&self) -> &'static str;
    /// Swaps a downloaded, checksum-verified release `zip` in for the running app.
    fn install(&self, zip: &[u8]) -> Result<()>;
    /// Starts the updated app after a successful `install`.
    fn relaunch(&self) -> Result<()>;
}

/// A `TBIS_CHANNEL=beta` build (scripts/beta.sh): installed beside the released app, with
/// its own data folder, and never updated in place, which would turn it into that app.
// as bytes: a `str` can't be matched in a constant
pub const BETA: bool = match option_env!("TBIS_CHANNEL") {
    Some(channel) => matches!(channel.as_bytes(), b"beta"),
    None => false,
};

/// The desktop entry's name (packaging/linux, scripts/bundle-linux.sh).
pub const APP_ID: &str = if BETA {
    "io.github.mahi160.tbis.beta"
} else {
    "io.github.mahi160.tbis"
};

/// The installed app, `None` when not running from one (`cargo run`), in a beta, or where
/// the platform has no self-update (Linux).
pub fn installed() -> Option<Box<dyn Installed>> {
    if BETA { None } else { native::installed() }
}

fn unavailable() -> anyhow::Error {
    anyhow!("automatic updates are unavailable for this installation")
}

/// Starts the updated app after a successful `install`.
pub fn relaunch() -> Result<()> {
    installed().ok_or_else(unavailable)?.relaunch()
}

#[cfg(test)]
impl Update {
    pub fn example() -> Self {
        Self {
            version: "9.0.0".into(),
            notes: String::new(),
            page: String::new(),
            url: String::new(),
            size: 0,
            sha256: [0; 32],
            signed_name: String::new(),
            signature_url: String::new(),
        }
    }
}

const REPO: &str = "mahi160/tbis";
pub const CURRENT: &str = env!("CARGO_PKG_VERSION");

#[derive(Clone)]
pub struct Update {
    pub version: String,
    /// Release notes as markdown; empty when the release has none or they failed to load.
    pub notes: String,
    /// The release's GitHub page.
    pub page: String,
    url: String,
    /// Its size as GitHub records it; nothing longer is read.
    size: u64,
    /// SHA-256 of the zip, as recorded by GitHub.
    sha256: [u8; 32],
    /// The name the release workflow signs for this version and platform, so another
    /// release's zip served as this one doesn't verify.
    signed_name: String,
    signature_url: String,
}

/// The public half of the key releases are signed with (scripts/sign-release.sh).
const PUBLIC_KEY: &str = include_str!("../assets/update-public-key.hex");
/// An Ed25519 signature.
const SIGNATURE_LEN: u64 = 64;

/// Far above a hundred releases with the longest notes GitHub allows.
const MAX_LISTING: u64 = 32 << 20;
/// Far above any app zip (the largest so far is 63 MB).
const MAX_DOWNLOAD: u64 = 512 << 20;
/// Longer release notes are cut: they are only for reading.
const MAX_NOTES: usize = 64 << 10;

#[derive(serde::Deserialize)]
struct Release {
    tag_name: String,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    draft: bool,
    body: Option<String>,
    #[serde(default)]
    assets: Vec<Asset>,
}

#[derive(serde::Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
    size: u64,
    /// `sha256:<hex>`.
    digest: Option<String>,
}

/// The newest stable app release for this platform, if it is newer than this build.
pub async fn check(http: Arc<dyn HttpClient>) -> Result<Option<Update>> {
    let url = format!("https://api.github.com/repos/{REPO}/releases?per_page=100");
    let request = Request::get(url)
        .follow_redirects(RedirectPolicy::FollowAll)
        .timeout(Duration::from_secs(10))
        .body(Default::default())?;
    let response = http.send(request).await?;
    ensure!(
        response.status().is_success(),
        "HTTP {}",
        response.status().as_u16()
    );
    let listing = read_limited(response, MAX_LISTING).await?;
    let suffix = installed().map(|installed| installed.asset_suffix());
    pick(serde_json::from_slice(&listing)?, CURRENT, suffix)
}

/// Only `vX.Y.Z` releases count: the repository also holds mirrored dependencies, which
/// are newer by date than the app they were published for.
fn pick(releases: Vec<Release>, current: &str, suffix: Option<&str>) -> Result<Option<Update>> {
    let mut apps: Vec<_> = releases
        .into_iter()
        .filter(|release| !release.draft && !release.prerelease)
        .filter_map(|release| Some((version(&release.tag_name)?, release)))
        .collect();
    ensure!(!apps.is_empty(), "found no app release");
    let current = version(current).context("this build has no x.y.z version")?;
    apps.retain(|(version, _)| *version > current);
    if apps.is_empty() {
        return Ok(None);
    }
    let suffix = suffix.ok_or_else(unavailable)?;
    apps.sort_by_key(|(version, _)| std::cmp::Reverse(*version));
    // a release still missing this platform's zip must not hide the one before it
    let (_, release) = apps
        .into_iter()
        .find(|(_, release)| release.assets.iter().any(|a| a.name.ends_with(suffix)))
        .with_context(|| format!("no newer release has a download ending in {suffix}"))?;
    let version = release.tag_name.trim_start_matches('v').to_string();
    let (signatures, assets): (Vec<_>, Vec<_>) = release
        .assets
        .into_iter()
        .partition(|asset| asset.name.ends_with(".sig"));
    let asset = select_asset(assets, suffix)?;
    let signature = format!("{}.sig", asset.name);
    let signature = signatures
        .into_iter()
        .find(|asset| asset.name == signature)
        .with_context(|| format!("release {version} is not signed"))?;
    let digest = asset.digest.context("release has no SHA-256 checksum")?;
    let sha256 = parse_hex32(digest.strip_prefix("sha256:").unwrap_or(&digest))?;
    ensure!(
        asset.size <= MAX_DOWNLOAD,
        "the download is implausibly large"
    );
    let mut notes = release.body.unwrap_or_default();
    notes.truncate(notes.floor_char_boundary(MAX_NOTES));
    Ok(Some(Update {
        signed_name: format!("tbis-{version}{suffix}"),
        signature_url: signature.browser_download_url,
        version,
        notes,
        page: format!(
            "https://github.com/{REPO}/releases/tag/{}",
            release.tag_name
        ),
        url: asset.browser_download_url,
        size: asset.size,
        sha256,
    }))
}

fn select_asset(assets: Vec<Asset>, suffix: &str) -> Result<Asset> {
    let mut matching = assets
        .into_iter()
        .filter(|asset| asset.name.ends_with(suffix));
    let asset = matching
        .next()
        .ok_or_else(|| anyhow!("release has no download ending in {suffix}"))?;
    ensure!(
        matching.next().is_none(),
        "release has ambiguous downloads for {suffix}"
    );
    Ok(asset)
}

fn parse_hex32(checksum: &str) -> Result<[u8; 32]> {
    ensure!(
        checksum.len() == 64 && checksum.bytes().all(|byte| byte.is_ascii_hexdigit()),
        "release has an invalid SHA-256 checksum"
    );
    let mut digest = [0; 32];
    for (byte, pair) in digest.iter_mut().zip(checksum.as_bytes().chunks(2)) {
        // all ASCII hex digits, checked above
        *byte = u8::from_str_radix(std::str::from_utf8(pair)?, 16)?;
    }
    Ok(digest)
}

fn verify_checksum(bytes: &[u8], expected: &[u8; 32]) -> Result<()> {
    ensure!(
        Sha256::digest(bytes).as_slice() == expected,
        "download is corrupt (checksum mismatch)"
    );
    Ok(())
}

/// Rejects a zip the release workflow did not sign as `name`. What is signed is the
/// line `shasum -a 256` prints for it.
fn verify_signature(zip: &[u8], name: &str, signature: &[u8], public_key: &str) -> Result<()> {
    let key = parse_hex32(public_key.trim()).context("this build's update key is invalid")?;
    let digest: String = Sha256::digest(zip)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    UnparsedPublicKey::new(&ED25519, key)
        .verify(format!("{digest}  {name}\n").as_bytes(), signature)
        .map_err(|_| anyhow!("the download isn't signed by tbis, so it was not installed"))
}

/// `x.y.z` of a tag, with or without its `v`.
fn version(tag: &str) -> Option<(u64, u64, u64)> {
    let mut parts = tag
        .strip_prefix('v')
        .unwrap_or(tag)
        .split('.')
        .map(|part| part.parse().ok());
    let version = (parts.next()??, parts.next()??, parts.next()??);
    parts.next().is_none().then_some(version)
}

/// The release zip of `update`, downloaded and verified. Dropping this changes nothing.
pub async fn fetch_release(http: Arc<dyn HttpClient>, update: &Update) -> Result<Vec<u8>> {
    download(http, update, PUBLIC_KEY).await
}

/// Swaps the verified `zip` in for the running bundle. The old app is only replaced
/// once the new one is fully in place; it must not be interrupted.
pub fn install(zip: &[u8]) -> Result<()> {
    installed().ok_or_else(unavailable)?.install(zip)
}

/// The release zip, once it is both what GitHub recorded and what tbis signed.
async fn download(http: Arc<dyn HttpClient>, update: &Update, public_key: &str) -> Result<Vec<u8>> {
    // first: it is tiny, and there is no point fetching a zip that can't be checked
    let signature = fetch(&http, &update.signature_url, SIGNATURE_LEN)
        .await
        .context("could not download the update's signature")?;
    let zip = fetch(&http, &update.url, update.size)
        .await
        .context("download failed")?;
    verify_checksum(&zip, &update.sha256)?;
    verify_signature(&zip, &update.signed_name, &signature, public_key)?;
    Ok(zip)
}

async fn fetch(http: &Arc<dyn HttpClient>, url: &str, limit: u64) -> Result<Vec<u8>> {
    let response = http.get(url, Default::default(), true).await?;
    ensure!(
        response.status().is_success(),
        "HTTP {}",
        response.status().as_u16()
    );
    Ok(read_limited(response, limit).await?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures::executor::block_on;
    use gpui_kit::http_client::{FakeHttpClient, Response};

    fn asset(name: &str) -> Asset {
        Asset {
            name: name.into(),
            browser_download_url: format!("https://example.com/{name}"),
            size: 10,
            digest: Some(format!("sha256:{}", "ab".repeat(32))),
        }
    }

    /// A published release: each of `assets` with its signature beside it.
    fn release(tag: &str, assets: &[&str]) -> Release {
        Release {
            tag_name: tag.into(),
            prerelease: false,
            draft: false,
            body: Some(format!("notes for {tag}")),
            assets: assets
                .iter()
                .flat_map(|name| [asset(name), asset(&format!("{name}.sig"))])
                .collect(),
        }
    }

    // Made by scripts/sign-release.sh with a throwaway key: a file holding `release zip`,
    // signed as tbis-1.2.3-macos-arm64.zip.
    const KEY: &str = "3dfddcc1d077b2528e1c1589063aaf30df0ce958fea3641c986da363a611edd1\n";
    const SIGNATURE: &str = "197139463597721d6efd1739bff9eb171d5bf0de9a113b4b5efaec2dc52dab12\
                             f72d49f7f6247009a1ea3758c0610d04e221cf1ec6efd734e2ebd205804afe07";

    fn signature() -> Vec<u8> {
        (0..SIGNATURE.len())
            .step_by(2)
            .map(|at| u8::from_str_radix(&SIGNATURE[at..at + 2], 16).unwrap())
            .collect()
    }

    /// Downloads release 1.2.3 from a server holding `zip`, whose checksum GitHub
    /// records correctly, and `signature`.
    fn downloaded(zip: &'static [u8], signature: Option<Vec<u8>>) -> Result<Vec<u8>> {
        let http = FakeHttpClient::create(move |request| {
            let found = if request.uri().path().ends_with(".sig") {
                signature.clone()
            } else {
                Some(zip.to_vec())
            };
            async move {
                let status = if found.is_some() { 200 } else { 404 };
                let body = found.unwrap_or_default().into();
                Ok(Response::builder().status(status).body(body)?)
            }
        });
        let update = Update {
            version: "1.2.3".into(),
            notes: String::new(),
            page: String::new(),
            url: "https://example.com/tbis-1.2.3-macos-arm64.zip".into(),
            size: 64,
            sha256: Sha256::digest(zip).into(),
            signed_name: "tbis-1.2.3-macos-arm64.zip".into(),
            signature_url: "https://example.com/tbis-1.2.3-macos-arm64.zip.sig".into(),
        };
        block_on(download(http, &update, KEY))
    }

    #[test]
    fn a_zip_the_release_script_signed_is_accepted() {
        let zip = downloaded(b"release zip", Some(signature())).unwrap();
        assert_eq!(zip, b"release zip");
    }

    #[test]
    fn a_replaced_or_unsigned_download_is_refused() {
        // the checksum matches, as it does when the release itself was replaced
        assert!(downloaded(b"release zap", Some(signature())).is_err());
        assert!(downloaded(b"release zip", None).is_err());
        assert!(downloaded(b"release zip", Some(Vec::new())).is_err());
    }

    #[test]
    fn a_signature_holds_for_its_own_version_and_platform_only() {
        let verified = |name| verify_signature(b"release zip", name, &signature(), KEY);
        assert!(verified("tbis-1.2.3-macos-arm64.zip").is_ok());
        assert!(verified("tbis-9.0.0-macos-arm64.zip").is_err());
        assert!(verified("tbis-1.2.3-windows-x86_64.zip").is_err());
        // what pick asks for is that name
        let release = release("v1.2.3", &["tbis-1.2.3-macos-arm64.zip"]);
        let update = pick(vec![release], "0.9.0", Some("-macos-arm64.zip"))
            .unwrap()
            .unwrap();
        assert_eq!(update.signed_name, "tbis-1.2.3-macos-arm64.zip");
    }

    #[test]
    fn the_embedded_key_is_a_public_key() {
        assert!(parse_hex32(PUBLIC_KEY.trim()).is_ok());
    }

    #[test]
    fn a_newer_release_without_a_signature_is_not_offered() {
        let mut unsigned = release("v1.0.0", &["tbis-mac.zip"]);
        unsigned
            .assets
            .retain(|asset| !asset.name.ends_with(".sig"));
        assert!(picked(vec![unsigned]).is_err());
    }

    const SUFFIX: Option<&str> = Some("-mac.zip");

    fn picked(releases: Vec<Release>) -> Result<Option<String>> {
        Ok(pick(releases, "0.9.0", SUFFIX)?.map(|update| update.version))
    }

    #[test]
    fn mirrors_and_prereleases_never_hide_an_app_release() {
        let mut beta = release("v2.0.0", &["tbis-mac.zip"]);
        beta.prerelease = true;
        let releases = vec![
            release("v3.0.0-rc1", &["tbis-mac.zip"]),
            release("libmpv-20261111", &["mpv-dev.7z"]),
            beta,
            release("v0.9.1", &["tbis-mac.zip"]),
            release("v0.10.0", &["tbis-mac.zip"]),
        ];
        // by version, not by the order they were published in
        assert_eq!(picked(releases).unwrap().as_deref(), Some("0.10.0"));
    }

    #[test]
    fn a_release_without_this_platforms_zip_gives_way_to_the_one_before() {
        let releases = vec![
            release("v1.1.0", &["tbis-windows.zip"]),
            release("v1.0.0", &["tbis-mac.zip"]),
        ];
        assert_eq!(picked(releases).unwrap().as_deref(), Some("1.0.0"));
    }

    #[test]
    fn nothing_newer_is_up_to_date_but_a_broken_check_is_an_error() {
        let current = vec![release("v0.9.0", &["tbis-mac.zip"])];
        assert_eq!(picked(current).unwrap(), None);
        // only mirrors came back
        assert!(picked(vec![release("libmpv-1", &["mpv.7z"])]).is_err());
        // newer, but nothing to install
        assert!(picked(vec![release("v1.0.0", &[])]).is_err());
        // two candidates, no checksum, or an absurd size
        assert!(picked(vec![release("v1.0.0", &["a-mac.zip", "b-mac.zip"])]).is_err());
        let mut unhashed = release("v1.0.0", &["tbis-mac.zip"]);
        unhashed.assets[0].digest = None;
        assert!(picked(vec![unhashed]).is_err());
        let mut huge = release("v1.0.0", &["tbis-mac.zip"]);
        huge.assets[0].size = MAX_DOWNLOAD + 1;
        assert!(picked(vec![huge]).is_err());
    }

    #[test]
    fn long_notes_are_cut_without_splitting_a_character() {
        let mut long = release("v1.0.0", &["tbis-mac.zip"]);
        long.body = Some("é".repeat(MAX_NOTES));
        let update = pick(vec![long], "0.9.0", SUFFIX).unwrap().unwrap();
        assert!(update.notes.len() <= MAX_NOTES);
    }

    #[test]
    fn selects_only_the_platform_asset() {
        for suffix in ["-macos-arm64.zip", "-windows-x86_64.zip"] {
            let selected = select_asset(
                vec![
                    asset("tbis-1.0.0-macos-arm64.zip"),
                    asset("tbis-1.0.0-windows-x86_64.zip"),
                ],
                suffix,
            )
            .unwrap();
            assert!(selected.name.ends_with(suffix));
        }
        assert!(
            select_asset(vec![asset("tbis-windows-arm64.zip")], "-windows-x86_64.zip").is_err()
        );
        assert!(
            select_asset(
                vec![asset("a-windows-x86_64.zip"), asset("b-windows-x86_64.zip")],
                "-windows-x86_64.zip",
            )
            .is_err()
        );
    }

    #[test]
    fn requires_exact_sha256_and_checks_download_bytes() {
        let digest = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        let parsed_digest = parse_hex32(digest).unwrap();
        assert!(verify_checksum(b"abc", &parsed_digest).is_ok());
        assert!(verify_checksum(b"abc", &parse_hex32(&digest.to_uppercase()).unwrap()).is_ok());
        assert!(verify_checksum(b"changed", &parsed_digest).is_err());
        for invalid in [
            String::new(),
            "f".repeat(63),
            "f".repeat(65),
            "g".repeat(64),
            format!("sha256:{digest}"),
            format!("{digest}\n"),
        ] {
            assert!(parse_hex32(&invalid).is_err());
        }
        // GitHub names the hash kind; the release listing is read with it
        let mut listed = release("v1.0.0", &["tbis-mac.zip"]);
        listed.assets[0].digest = Some(format!("sha256:{digest}"));
        let update = pick(vec![listed], "0.9.0", SUFFIX).unwrap().unwrap();
        assert_eq!(update.sha256, parsed_digest);
    }
}
