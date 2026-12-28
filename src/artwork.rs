//! Artwork kept on disk between launches. Jellyfin names each version of an image in
//! its URL (`tag=`) and calls the answer immutable, so a stored copy never goes stale.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, PoisonError, RwLock};
use std::time::Duration;

use futures::future::BoxFuture;
use gpui_kit::http_client::{
    AsyncBody, HttpClient, Method, Request, Response, Url, http::HeaderValue, http::header,
};
use sha2::{Digest as _, Sha256};

use crate::body::read_limited;

/// Above any real artwork.
const MAX_IMAGE: u64 = 32 << 20;
/// The folder's size before its oldest files go.
pub const MAX_STORED: u64 = 200 << 20;
/// A part-written file older than this was left by a run that died.
const ABANDONED: Duration = Duration::from_secs(60);

/// How often each folder was cleared. An answer asked for before a clear belongs to the
/// account that has since signed out, and is not written after it: writers hold the lock
/// shared, `clear` alone.
static CLEARS: RwLock<BTreeMap<PathBuf, u64>> = RwLock::new(BTreeMap::new());

fn clears(dir: &Path) -> u64 {
    let cleared = CLEARS.read().unwrap_or_else(PoisonError::into_inner);
    cleared.get(dir).copied().unwrap_or_default()
}

/// `inner`, answering artwork it has already fetched from `dir`.
pub struct ArtworkCache {
    inner: Arc<dyn HttpClient>,
    dir: PathBuf,
    max: u64,
    /// Bytes stored since the folder was last trimmed.
    stored: Arc<AtomicU64>,
}

impl ArtworkCache {
    pub fn new(inner: Arc<dyn HttpClient>, dir: PathBuf) -> Self {
        Self {
            inner,
            dir,
            max: MAX_STORED,
            stored: Arc::default(),
        }
    }

    /// Where the answer to `request` is kept, when it is one that never changes.
    fn file(&self, request: &Request<AsyncBody>) -> Option<PathBuf> {
        let url = request.uri();
        let versioned = url
            .query()
            .is_some_and(|query| query.split('&').any(|pair| pair.starts_with("tag=")));
        let artwork = *request.method() == Method::GET
            && url.path().contains("/Items/")
            && url.path().contains("/Images/")
            && versioned;
        artwork.then(|| {
            let name: String = Sha256::digest(url.to_string())
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect();
            self.dir.join(name)
        })
    }
}

impl HttpClient for ArtworkCache {
    fn user_agent(&self) -> Option<&HeaderValue> {
        self.inner.user_agent()
    }

    fn proxy(&self) -> Option<&Url> {
        self.inner.proxy()
    }

    fn send(
        &self,
        request: Request<AsyncBody>,
    ) -> BoxFuture<'static, anyhow::Result<Response<AsyncBody>>> {
        let Some(file) = self.file(&request) else {
            return self.inner.send(request);
        };
        if let Ok(bytes) = fs::read(&file) {
            return Box::pin(async move { Ok(Response::new(bytes.into())) });
        }
        let (dir, asked_at) = (self.dir.clone(), clears(&self.dir));
        let (max, stored) = (self.max, self.stored.clone());
        let response = self.inner.send(request);
        Box::pin(async move {
            let response = response.await?;
            let image = (response.headers().get(header::CONTENT_TYPE))
                .and_then(|value| value.to_str().ok())
                .is_some_and(|kind| kind.starts_with("image/"));
            if !response.status().is_success() || !image {
                return Ok(response);
            }
            let (parts, body) = response.into_parts();
            let bytes = read_limited(Response::new(body), MAX_IMAGE).await?;
            let cleared = CLEARS.read().unwrap_or_else(PoisonError::into_inner);
            if cleared.get(&dir).copied().unwrap_or_default() == asked_at {
                store(&file, &bytes);
                // a long session fills the folder too; walking it is not this task's job
                let written = bytes.len() as u64;
                if stored.fetch_add(written, Ordering::Relaxed) + written > max / 4 {
                    stored.store(0, Ordering::Relaxed);
                    std::thread::spawn(move || trim(&dir, max));
                }
            }
            drop(cleared);
            Ok(Response::from_parts(parts, bytes.into()))
        })
    }
}

/// Writes `bytes` beside `file` and renames, so a reader never sees half of them. A
/// failure only means the image is fetched again.
fn store(file: &Path, bytes: &[u8]) {
    static WRITES: AtomicU64 = AtomicU64::new(0);
    let Some(dir) = file.parent() else {
        return;
    };
    let partial = file.with_extension(WRITES.fetch_add(1, Ordering::Relaxed).to_string());
    let written = fs::create_dir_all(dir)
        .and_then(|()| fs::write(&partial, bytes))
        .and_then(|()| fs::rename(&partial, file));
    if written.is_err() {
        let _ = fs::remove_file(&partial);
    }
}

/// Removes the oldest files once `dir` holds more than `max` bytes, down to three
/// quarters of it.
pub fn trim(dir: &Path, max: u64) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut files: Vec<_> = entries
        .filter_map(|entry| {
            let entry = entry.ok()?;
            let data = entry.metadata().ok()?;
            let (modified, path) = (data.modified().ok()?, entry.path());
            // only a part-written file has an extension: leave one being written
            let writing =
                path.extension().is_some() && modified.elapsed().is_ok_and(|age| age < ABANDONED);
            (!writing).then_some((modified, data.len(), path))
        })
        .collect();
    let mut total: u64 = files.iter().map(|(_, len, _)| len).sum();
    if total <= max {
        return;
    }
    files.sort();
    for (_, len, file) in files {
        if total <= max / 4 * 3 {
            break;
        }
        if fs::remove_file(file).is_ok() {
            total -= len;
        }
    }
}

/// Drops every stored image: they show what one account could see.
pub fn clear(dir: &Path) {
    let mut cleared = CLEARS.write().unwrap_or_else(PoisonError::into_inner);
    *cleared.entry(dir.to_path_buf()).or_default() += 1;
    if let Err(err) = fs::remove_dir_all(dir)
        && err.kind() != std::io::ErrorKind::NotFound
    {
        crate::log::write(&format!("could not clear stored artwork: {err}"));
    }
}

#[cfg(test)]
mod tests {
    // both globs below bring gpui's `test` attribute, which would shadow the built-in one
    use core::prelude::v1::test;
    use std::sync::atomic::AtomicUsize;
    use std::time::SystemTime;

    use futures::{AsyncReadExt as _, executor::block_on};
    use gpui_kit::http_client::FakeHttpClient;

    use super::*;

    /// A folder of its own, removed by `clear` at the end of the test.
    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("tbis-{name}-{}", std::process::id()));
        clear(&dir);
        dir
    }

    fn get(client: &impl HttpClient, url: &str) -> (u16, String) {
        block_on(async {
            let mut response = client.get(url, ().into(), true).await.unwrap();
            let mut body = String::new();
            response.body_mut().read_to_string(&mut body).await.unwrap();
            (response.status().as_u16(), body)
        })
    }

    #[test]
    fn a_tagged_image_is_fetched_once_and_nothing_else_is_kept() {
        let dir = folder("artwork");
        let fetches = Arc::new(AtomicUsize::new(0));
        let count = fetches.clone();
        let server = FakeHttpClient::create(move |request| {
            count.fetch_add(1, Ordering::SeqCst);
            let missing = request.uri().path().contains("gone");
            async move {
                Ok(Response::builder()
                    .status(if missing { 404 } else { 200 })
                    .header("Content-Type", "image/jpeg")
                    .body("art".into())?)
            }
        });
        let cache = ArtworkCache::new(server, dir.clone());
        let poster = "https://jf/Items/a/Images/Primary?fillWidth=340&tag=1";

        assert_eq!(get(&cache, poster), (200, "art".into()));
        assert_eq!(get(&cache, poster), (200, "art".into()));
        assert_eq!(fetches.load(Ordering::SeqCst), 1);

        // a new version, a failure and anything untagged go to the server every time
        for url in [
            "https://jf/Items/a/Images/Primary?fillWidth=340&tag=2",
            "https://jf/Items/gone/Images/Primary?tag=1",
            "https://jf/Items/gone/Images/Primary?tag=1",
            "https://jf/Items/a/Images/Primary",
            "https://jf/Items/a/Images/Primary",
        ] {
            get(&cache, url);
        }
        assert_eq!(fetches.load(Ordering::SeqCst), 6);

        clear(&dir);
        get(&cache, poster);
        assert_eq!(fetches.load(Ordering::SeqCst), 7);
        clear(&dir);
    }

    #[test]
    fn trimming_removes_the_oldest_files_first() {
        let dir = folder("trim");
        fs::create_dir_all(&dir).unwrap();
        for (name, age) in [("old", 30), ("middle", 20), ("new", 10)] {
            let file = fs::File::create(dir.join(name)).unwrap();
            file.set_len(40).unwrap();
            file.set_modified(SystemTime::now() - Duration::from_secs(age))
                .unwrap();
        }
        let left = || {
            ["old", "middle", "new"]
                .into_iter()
                .filter(|name| dir.join(name).exists())
                .collect::<Vec<_>>()
        };
        trim(&dir, 120);
        assert_eq!(left(), ["old", "middle", "new"]);
        trim(&dir, 110);
        assert_eq!(left(), ["middle", "new"]);
        clear(&dir);
    }

    #[test]
    fn art_still_on_its_way_at_logout_is_not_stored() {
        let dir = folder("artwork-late");
        let (release, held) = futures::channel::oneshot::channel::<()>();
        let held = std::sync::Mutex::new(Some(held));
        let server = FakeHttpClient::create(move |_| {
            let held = held.lock().unwrap().take();
            async move {
                if let Some(held) = held {
                    let _ = held.await;
                }
                Ok(Response::builder()
                    .header("Content-Type", "image/jpeg")
                    .body("art".into())?)
            }
        });
        let cache = ArtworkCache::new(server, dir.clone());
        let poster = "https://jf/Items/a/Images/Primary?tag=1";

        let request = Request::builder().uri(poster).body(AsyncBody::empty());
        let late = cache.send(request.unwrap());
        clear(&dir);
        release.send(()).unwrap();
        block_on(late).unwrap();
        assert!(
            !dir.exists(),
            "the signed-out account's art is back on disk"
        );

        // what the next sign-in fetches is kept as ever
        get(&cache, poster);
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        clear(&dir);
    }

    #[test]
    fn a_long_session_is_trimmed_without_a_restart() {
        let dir = folder("artwork-budget");
        let server = FakeHttpClient::create(|_| async {
            Ok(Response::builder()
                .header("Content-Type", "image/jpeg")
                .body("x".repeat(40).into())?)
        });
        let cache = ArtworkCache {
            max: 200,
            ..ArtworkCache::new(server, dir.clone())
        };
        // one being written now, and one a run that died left behind
        fs::create_dir_all(&dir).unwrap();
        let writing = dir.join("writing.0");
        fs::write(&writing, [0; 40]).unwrap();
        let dead = fs::File::create(dir.join("dead.0")).unwrap();
        dead.set_len(40).unwrap();
        dead.set_modified(SystemTime::now() - ABANDONED * 2)
            .unwrap();

        for n in 0..30 {
            get(
                &cache,
                &format!("https://jf/Items/a/Images/Primary?tag={n}"),
            );
        }
        let kept = || {
            fs::read_dir(&dir)
                .unwrap()
                .filter_map(|entry| entry.ok()?.metadata().ok())
                .map(|data| data.len())
                .sum::<u64>()
        };
        // the trim is a thread's: 1200 bytes went in, with at most the budget and what
        // arrived since the last one staying
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while kept() > 320 {
            assert!(std::time::Instant::now() < deadline, "{} kept", kept());
            std::thread::yield_now();
        }
        assert!(writing.exists() && !dir.join("dead.0").exists());
        clear(&dir);
    }
}
