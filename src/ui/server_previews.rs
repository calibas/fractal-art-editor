//! The server's preview pictures, downloaded in place of rendering them
//! here (docs/main/CATALOG.md, *Previews*).
//!
//! The server holds a picture of every built-in and curated item, rendered
//! by this program (`ui::preview_export`) and stamped with [`source_hash`]:
//! the key the Catalog gives the same preview. So a picture is found by
//! that alone, in an index asked for once a session (`GET /previews`): a
//! hash that matches is exactly what would be rendered here, whichever
//! version of the app made it, and one that does not is never shown. An
//! entry of the user's own has no match, and nothing about it is sent.
//!
//! Whatever goes wrong -- no network, a server without the index, a slow
//! download -- the preview is rendered here, as it was before.

use crate::api::job::{self, Job};
use crate::resources::FetchError;
use std::collections::{HashMap, HashSet};

/// Prefixed to every `source_hash`: a change to how previews are rendered
/// (size, density) moves it, and every picture is made again. A renderer
/// fix that changes pixels without changing a config needs `--force`.
pub const EPOCH: &str = "preview-512-1";

/// What the server's picture of a preview is stamped with.
pub fn source_hash(key: &str) -> String {
    format!("{EPOCH}:{key}")
}

/// Downloads in flight at once.
const JOBS: usize = 4;
/// Seconds the previews wait for the index before they are rendered here;
/// one that comes later serves those still to make.
const INDEX_WAIT: f64 = 4.0;
/// Seconds one picture's download has before it is rendered here.
const PICTURE_WAIT: f64 = 10.0;
/// Seconds before an index that failed is asked for again.
const RETRY: f64 = 60.0;

enum Index {
    Unasked,
    Asking { job: Job<HashMap<String, String>>, since: f64 },
    /// Source hash to URL.
    Here(HashMap<String, String>),
    /// The request failed, at this time.
    Failed(f64),
    /// The server has none (one from before it).
    Absent,
}

/// Where the server's picture of a preview stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Found {
    /// Downloaded: [`ServerPreviews::picture`] gives it.
    Here,
    /// On its way, or not known yet.
    Waiting,
    /// Not to be had: render it.
    No,
}

pub struct ServerPreviews {
    index: Index,
    /// The index was asked for before and failed: nothing waits for it now.
    retried: bool,
    jobs: HashMap<String, (Job<image::RgbaImage>, f64)>,
    pictures: HashMap<String, image::RgbaImage>,
    failed: HashSet<String>,
}

impl Default for ServerPreviews {
    fn default() -> Self {
        // A test never asks the network.
        let index = if cfg!(test) { Index::Absent } else { Index::Unasked };
        Self { index, retried: false, jobs: HashMap::new(), pictures: HashMap::new(), failed: HashSet::new() }
    }
}

impl ServerPreviews {
    /// Take what came in, and give up on what took too long. Once a frame,
    /// at `now` seconds.
    pub fn poll(&mut self, now: f64) {
        if let Index::Asking { job, .. } = &self.index {
            match job.take() {
                Some(Ok(map)) => {
                    log::info!("{} preview pictures on the server", map.len());
                    self.index = Index::Here(map);
                }
                Some(Err(FetchError::NotFound(_))) => self.index = Index::Absent,
                Some(Err(e)) => {
                    log::info!("the server's previews: {e}");
                    self.index = Index::Failed(now);
                    self.retried = true;
                }
                None => {}
            }
        }
        let (pictures, failed) = (&mut self.pictures, &mut self.failed);
        self.jobs.retain(|key, (job, since)| match job.take() {
            Some(Ok(image)) => {
                pictures.insert(key.clone(), image);
                false
            }
            Some(Err(e)) => {
                log::info!("preview {key} from the server: {e}");
                failed.insert(key.clone());
                false
            }
            None if now - *since > PICTURE_WAIT => {
                failed.insert(key.clone());
                false
            }
            None => true,
        });
    }

    /// The server's picture of the preview `key`, asking for it when the
    /// server has it.
    pub fn ask(&mut self, key: &str, ctx: &egui::Context) -> Found {
        let now = ctx.input(|i| i.time);
        let again = match self.index {
            Index::Unasked => true,
            Index::Failed(at) => now - at > RETRY,
            _ => false,
        };
        if again {
            let wake = ctx.clone();
            let job = job::spawn(crate::api::preview_index(), move || wake.request_repaint());
            self.index = Index::Asking { job, since: now };
        }
        let (found, url) = self.standing(key, now);
        if let Some(url) = url {
            let wake = ctx.clone();
            let job = job::spawn(download(url), move || wake.request_repaint());
            self.jobs.insert(key.to_string(), (job, now));
        }
        found
    }

    /// Where `key` stands at `now`, and the URL to download when that is
    /// the next step.
    fn standing(&self, key: &str, now: f64) -> (Found, Option<String>) {
        if self.pictures.contains_key(key) {
            return (Found::Here, None);
        }
        if self.jobs.contains_key(key) {
            return (Found::Waiting, None);
        }
        if self.failed.contains(key) {
            return (Found::No, None);
        }
        match &self.index {
            Index::Asking { since, .. } if !self.retried && now - since < INDEX_WAIT => (Found::Waiting, None),
            Index::Here(map) => match map.get(&source_hash(key)) {
                None => (Found::No, None),
                Some(_) if self.jobs.len() >= JOBS => (Found::Waiting, None),
                Some(url) => (Found::Waiting, Some(url.clone())),
            },
            _ => (Found::No, None),
        }
    }

    /// The downloaded picture of `key`: a copy when `keep` (one that other
    /// previews show too), otherwise given up.
    pub fn picture(&mut self, key: &str, keep: bool) -> Option<image::RgbaImage> {
        if keep { self.pictures.get(key).cloned() } else { self.pictures.remove(key) }
    }

    /// With `items` for its index: (preview key, URL).
    #[cfg(test)]
    pub fn with_index(items: &[(&str, &str)]) -> Self {
        let map = items.iter().map(|(k, u)| (source_hash(k), u.to_string())).collect();
        Self { index: Index::Here(map), ..Default::default() }
    }

    /// `key`'s picture as if downloaded.
    #[cfg(test)]
    pub fn land(&mut self, key: &str, image: image::RgbaImage) {
        self.pictures.insert(key.to_string(), image);
    }
}

/// Download a picture and shrink it to a preview's size.
async fn download(url: String) -> crate::resources::FetchResult<image::RgbaImage> {
    let bytes = crate::api::preview_picture(&url).await?;
    let image = image::load_from_memory(&bytes).map_err(|e| FetchError::Parse(e.to_string()))?.to_rgba8();
    let side = crate::renderer::PREVIEW_SIZE;
    Ok(image::imageops::resize(&image, side, side, image::imageops::FilterType::Triangle))
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    /// A job whose result is in.
    fn done(result: crate::resources::FetchResult<image::RgbaImage>) -> Job<image::RgbaImage> {
        let (tx, rx) = std::sync::mpsc::channel();
        let job = job::spawn(async move { result }, move || drop(tx.send(())));
        rx.recv().unwrap();
        job
    }

    /// One that never comes in.
    fn stuck<T: Send + 'static>() -> Job<T> {
        job::spawn(std::future::pending(), || {})
    }

    #[test]
    fn a_picture_is_found_by_its_hash_alone_downloaded_and_given_once() {
        let mut s = ServerPreviews::with_index(&[("aa", "/a?v=1")]);
        assert_eq!(s.standing("bb", 0.0), (Found::No, None), "not on the server: rendered here");
        assert_eq!(s.standing("aa", 0.0), (Found::Waiting, Some("/a?v=1".into())));
        s.jobs.insert("aa".into(), (done(Ok(image::RgbaImage::new(2, 2))), 0.0));
        assert_eq!(s.standing("aa", 0.0), (Found::Waiting, None), "asked for once");
        s.poll(0.1);
        assert_eq!(s.standing("aa", 0.1).0, Found::Here);
        assert!(s.picture("aa", true).is_some() && s.picture("aa", false).is_some());
        assert!(s.picture("aa", false).is_none(), "given up");
    }

    #[test]
    fn a_failed_or_slow_download_is_rendered_here() {
        let mut s = ServerPreviews::with_index(&[("aa", "/a"), ("bb", "/b")]);
        s.jobs.insert("aa".into(), (done(Err(FetchError::Network("gone".into()))), 0.0));
        s.jobs.insert("bb".into(), (stuck(), 0.0));
        s.poll(1.0);
        assert_eq!(s.standing("aa", 1.0), (Found::No, None));
        assert_eq!(s.standing("bb", 1.0).0, Found::Waiting);
        s.poll(PICTURE_WAIT + 1.0);
        assert_eq!(s.standing("bb", PICTURE_WAIT + 1.0), (Found::No, None));
        assert!(s.jobs.is_empty(), "its place is free");
    }

    #[test]
    fn previews_wait_for_the_index_briefly_and_once() {
        let mut s = ServerPreviews { index: Index::Asking { job: stuck(), since: 10.0 }, ..Default::default() };
        assert_eq!(s.standing("aa", 11.0).0, Found::Waiting);
        assert_eq!(s.standing("aa", 10.0 + INDEX_WAIT).0, Found::No, "a slow server holds nothing up");
        s.retried = true;
        assert_eq!(s.standing("aa", 11.0).0, Found::No, "asked again: not waited for");
        s.index = Index::Absent;
        assert_eq!(s.standing("aa", 11.0).0, Found::No);
    }

    /// Against a live ffapi holding uploaded previews: `FAE_API_URL=http://127.0.0.1:3000`.
    /// Forty of its pictures through `ask` and `poll`, as frames do it.
    #[test]
    #[ignore = "needs a running ffapi with previews"]
    fn pictures_come_from_a_live_server() {
        let ctx = egui::Context::default();
        let start = std::time::Instant::now();
        let mut s = ServerPreviews { index: Index::Unasked, ..Default::default() };
        let mut keys = vec!["nothing-by-this-name".to_string()];
        while start.elapsed().as_secs() < 30 {
            let now = start.elapsed().as_secs_f64();
            let _ = ctx.run_ui(egui::RawInput { time: Some(now), ..Default::default() }, |_| {});
            s.poll(now);
            let found: Vec<Found> = keys.iter().map(|k| s.ask(k, &ctx)).collect();
            if let (1, Index::Here(map)) = (keys.len(), &s.index) {
                println!("the index: {} pictures in {now:.2} s", map.len());
                assert!(!map.is_empty(), "previews were uploaded");
                keys.extend(map.keys().take(40).filter_map(|h| h.strip_prefix(EPOCH)?.strip_prefix(':').map(String::from)));
            } else if keys.len() > 1 && !found.contains(&Found::Waiting) {
                println!("{} pictures by {now:.2} s", s.pictures.len());
                assert_eq!(found[0], Found::No);
                assert!(found[1..].iter().all(|f| *f == Found::Here), "{:?}", s.failed);
                assert!(s.pictures.values().all(|p| p.dimensions() == (256, 256)));
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(16));
        }
        panic!("nothing came: is the server at FAE_API_URL running?");
    }

    #[test]
    fn only_a_few_download_at_once() {
        let mut s = ServerPreviews::with_index(&[("aa", "/a")]);
        for i in 0..JOBS {
            s.jobs.insert(format!("j{i}"), (stuck(), 0.0));
        }
        assert_eq!(s.standing("aa", 0.0), (Found::Waiting, None), "its turn comes");
    }
}
