// SPDX-License-Identifier: GPL-3.0-only
//! What you opened and searched, on this phone only (Reddit's own history isn't asked for):
//! ~/.local/share/redctrl/history.json, encrypted at rest ([crate::data::sealed]) as on Android.
//! The newest 1000 posts and 30 searches.

use std::cell::RefCell;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::data::sealed;

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Seen {
    pub id: String,
    pub title: String,
    pub subreddit: String,
    pub thumbnail: Option<String>,
    pub nsfw: bool,
    pub at: i64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct History {
    pub posts: Vec<Seen>,
    pub searches: Vec<String>,
    /// Inbox items already notified (fullnames), so a check never repeats one.
    pub notified: Vec<String>,
}

const MAX_POSTS: usize = 1000;
const MAX_SEARCHES: usize = 30;

#[cfg(test)]
thread_local! {
    static TEST_DIR: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
}

pub fn data_dir() -> PathBuf {
    #[cfg(test)]
    if let Some(d) = TEST_DIR.with(|d| d.borrow().clone()) {
        return d;
    }
    gtk::glib::user_data_dir().join("redctrl")
}

fn path() -> PathBuf {
    data_dir().join("history.json")
}

thread_local! {
    static CACHE: RefCell<Option<History>> = const { RefCell::new(None) };
    /// Since when the file is sealed and the keyring can't be reached: nothing is written until
    /// it opens (what's opened meanwhile stays in memory).
    static LOCKED: std::cell::Cell<Option<std::time::Instant>> = const { std::cell::Cell::new(None) };
}

pub fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// The file's history; None while it can't be opened.
fn read_file() -> Option<History> {
    match sealed::read(&path()) {
        sealed::Read::Data(b) => Some(serde_json::from_slice(&b).unwrap_or_default()),
        sealed::Read::Missing => Some(History::default()),
        sealed::Read::Locked => None,
    }
}

/// [mem] (kept while the file couldn't be opened) on top of [disk].
fn merged(mut disk: History, mem: History) -> History {
    disk.posts.retain(|p| !mem.posts.iter().any(|m| m.id == p.id));
    disk.posts.splice(0..0, mem.posts);
    disk.posts.truncate(MAX_POSTS);
    disk.searches.retain(|q| !mem.searches.contains(q));
    disk.searches.splice(0..0, mem.searches);
    disk.searches.truncate(MAX_SEARCHES);
    for n in mem.notified {
        if !disk.notified.contains(&n) {
            disk.notified.push(n);
        }
    }
    disk
}

pub fn get() -> History {
    let cached = CACHE.with(|c| c.borrow().clone());
    let locked = LOCKED.with(|l| l.get());
    if let Some(h) = cached {
        // The keyring may answer by now.
        if locked.is_some_and(|t| t.elapsed() > std::time::Duration::from_secs(30)) {
            match read_file() {
                Some(disk) => {
                    LOCKED.with(|l| l.set(None));
                    let h = merged(disk, h);
                    CACHE.with(|c| c.replace(Some(h.clone())));
                    return h;
                }
                None => LOCKED.with(|l| l.set(Some(std::time::Instant::now()))),
            }
        }
        return h;
    }
    let h = read_file().unwrap_or_else(|| {
        LOCKED.with(|l| l.set(Some(std::time::Instant::now())));
        History::default()
    });
    CACHE.with(|c| c.replace(Some(h.clone())));
    h
}

pub fn update(f: impl FnOnce(&mut History)) {
    let mut h = get();
    f(&mut h);
    if LOCKED.with(|l| l.get()).is_none() {
        if let Ok(j) = serde_json::to_vec(&h) {
            let _ = sealed::write(&path(), &j);
        }
    }
    CACHE.with(|c| c.replace(Some(h)));
}

/// Remembers an opened post (when the history is on).
pub fn opened(p: &crate::reddit::models::Post) {
    if !crate::data::prefs::load().history_enabled {
        return;
    }
    let s = Seen { id: p.id.clone(), title: p.title.clone(), subreddit: p.subreddit.clone(), thumbnail: p.thumbnail.clone(), nsfw: p.nsfw, at: now() };
    update(|h| {
        h.posts.retain(|x| x.id != s.id);
        h.posts.insert(0, s);
        h.posts.truncate(MAX_POSTS);
    });
}

pub fn was_opened(id: &str) -> bool {
    CACHE.with(|c| c.borrow().as_ref().map(|h| h.posts.iter().any(|x| x.id == id))).unwrap_or_else(|| get().posts.iter().any(|x| x.id == id))
}

pub fn clear_posts() {
    update(|h| h.posts.clear());
}

pub fn add_search(q: &str) {
    if !crate::data::prefs::load().search_history || q.trim().is_empty() {
        return;
    }
    let q = q.trim().to_string();
    update(|h| {
        h.searches.retain(|x| *x != q);
        h.searches.insert(0, q);
        h.searches.truncate(MAX_SEARCHES);
    });
}

pub fn remove_search(q: &str) {
    update(|h| h.searches.retain(|x| x != q));
}

pub fn clear_searches() {
    update(|h| h.searches.clear());
}

/// Everything (Forgot PIN, sign-out with "forget this phone's data").
pub fn wipe() {
    sealed::delete(&path());
    LOCKED.with(|l| l.set(None));
    CACHE.with(|c| c.replace(Some(History::default())));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seen(id: &str) -> Seen {
        Seen { id: id.into(), title: format!("Title of {id}"), subreddit: "pics".into(), at: 1, ..Default::default() }
    }

    #[test]
    fn sealed_on_disk_moved_from_plain_and_kept_while_locked() {
        let d = std::env::temp_dir().join(format!("redctrl-history-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        TEST_DIR.with(|t| t.replace(Some(d.clone())));
        // A history file from before encryption: read, and sealed in place.
        std::fs::write(path(), br#"{"posts":[{"id":"old1","title":"An old private post","subreddit":"pics","at":5}],"searches":["old search"],"notified":["t1_a"]}"#).unwrap();
        let h = get();
        assert_eq!((h.posts.len(), h.searches.len(), h.notified.len()), (1, 1, 1));
        let disk = std::fs::read(path()).unwrap();
        assert!(sealed::is_sealed(&disk));
        assert!(!disk.windows(7).any(|w| w == b"private"));
        // Changes are written sealed and read back.
        update(|h| h.posts.insert(0, seen("new1")));
        update(|h| h.searches.insert(0, "new search".into()));
        let disk = std::fs::read(path()).unwrap();
        assert!(sealed::is_sealed(&disk) && !disk.windows(6).any(|w| w == b"search"));
        CACHE.with(|c| c.replace(None));
        let h = get();
        assert_eq!(h.posts.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), ["new1", "old1"]);
        assert_eq!(h.searches, ["new search", "old search"]);
        // The keyring can't be reached: the file stays as it is, what's opened is kept in memory.
        CACHE.with(|c| c.replace(None));
        sealed::TEST_KEY.with(|k| k.set(None));
        assert!(get().posts.is_empty());
        update(|h| h.posts.insert(0, seen("mem1")));
        update(|h| h.notified.push("t1_b".into()));
        assert_eq!(std::fs::read(path()).unwrap(), disk);
        // It answers again: both come together.
        sealed::TEST_KEY.with(|k| k.set(Some([7; 32])));
        LOCKED.with(|l| l.set(Some(std::time::Instant::now() - std::time::Duration::from_secs(60))));
        let h = get();
        assert_eq!(h.posts.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), ["mem1", "new1", "old1"]);
        assert_eq!(h.notified, ["t1_a", "t1_b"]);
        update(|_| {});
        CACHE.with(|c| c.replace(None));
        assert_eq!(get().posts.len(), 3);
        wipe();
        assert!(!path().exists());
        std::fs::remove_dir_all(&d).ok();
    }
}
