// SPDX-License-Identifier: GPL-3.0-only
//! What you opened and searched, on this phone only (Reddit's own history isn't asked for):
//! ~/.local/share/redctrl/history.json. The newest 1000 posts and 30 searches.

use std::cell::RefCell;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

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

pub fn data_dir() -> PathBuf {
    gtk::glib::user_data_dir().join("redctrl")
}

fn path() -> PathBuf {
    data_dir().join("history.json")
}

thread_local! {
    static CACHE: RefCell<Option<History>> = const { RefCell::new(None) };
}

pub fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

pub fn get() -> History {
    if let Some(h) = CACHE.with(|c| c.borrow().clone()) {
        return h;
    }
    let h: History = std::fs::read(path()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    CACHE.with(|c| c.replace(Some(h.clone())));
    h
}

pub fn update(f: impl FnOnce(&mut History)) {
    let mut h = get();
    f(&mut h);
    let _ = std::fs::create_dir_all(data_dir());
    if let Ok(j) = serde_json::to_vec(&h) {
        let tmp = path().with_extension("json.tmp");
        if crate::data::write_private(&tmp, &j).is_ok() {
            let _ = std::fs::rename(&tmp, path());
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
    let _ = std::fs::remove_file(path());
    CACHE.with(|c| c.replace(Some(History::default())));
}
