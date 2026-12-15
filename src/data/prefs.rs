// SPDX-License-Identifier: GPL-3.0-only
//! The app's settings: a JSON file in ~/.config/redctrl. Nothing secret is in here.

use std::cell::RefCell;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Prefs {
    /// The app may run without its window (inbox checks, or NtfyCtrl waking it for them).
    pub run_in_background: bool,
    /// Keep a small technical playback log (for bug reports). Off unless you turn it on.
    pub playback_diagnostics: bool,
    /// "system", "light", "dark" or "black".
    pub theme: String,
    /// The tones come from the phone's accent colour instead of the app's own.
    pub wallpaper_colour: bool,
    /// Solid panels instead of glass.
    pub reduce_transparency: bool,
    /// App lock: "IMMEDIATELY", "MINUTE_1", "MINUTES_5", "MINUTES_15", "HOUR_1" or "RESTART".
    pub lock_timeout: String,

    // Reddit connection
    /// Your Reddit app's client id (reddit.com/prefs/apps, type "installed app"). Not secret.
    pub client_id: String,
    /// A random id for application-only tokens (Reddit asks for one per device).
    pub device_id: String,

    // Feeds
    /// "home", "popular" or "all".
    pub start_feed: String,
    pub sort: String,
    pub sort_time: String,
    /// Comments: "confidence" (best), "top", "new", "controversial", "old", "qa".
    pub comment_sort: String,
    /// "card" (big pictures) or "compact" (small picture on the side).
    pub layout: String,
    /// Posts you opened look dimmer.
    pub dim_read: bool,
    /// Subreddits you never want to see in Popular and All (names, lower case).
    pub filtered_subs: Vec<String>,
    /// Words that hide a post when its title has one (lower case).
    pub filtered_words: Vec<String>,

    // Content
    pub show_nsfw: bool,
    pub blur_nsfw: bool,
    pub blur_spoilers: bool,
    /// Data saver: "mobile" (on mobile data), "always" or "off". Smaller pictures, videos only when tapped, lower video quality.
    pub data_saver: String,
    /// Videos start without sound.
    pub mute_videos: bool,
    pub loop_videos: bool,

    // Notifications
    /// New messages, replies and mentions while the app is closed.
    pub notify_inbox: bool,
    pub check_minutes: u32,

    // Privacy
    pub history_enabled: bool,
    pub search_history: bool,
    /// The browser that had web links before the app took them (desktop entry id).
    pub browser_id: String,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            run_in_background: true,
            playback_diagnostics: false,
            theme: "system".into(),
            wallpaper_colour: true,
            reduce_transparency: false,
            lock_timeout: "IMMEDIATELY".into(),
            client_id: String::new(),
            device_id: String::new(),
            start_feed: "home".into(),
            sort: "best".into(),
            sort_time: "day".into(),
            comment_sort: "confidence".into(),
            layout: "card".into(),
            dim_read: true,
            filtered_subs: vec![],
            filtered_words: vec![],
            show_nsfw: false,
            blur_nsfw: true,
            blur_spoilers: true,
            data_saver: "mobile".into(),
            mute_videos: false,
            loop_videos: true,
            notify_inbox: true,
            check_minutes: 30,
            history_enabled: true,
            search_history: true,
            browser_id: String::new(),
        }
    }
}

impl Prefs {
    /// Seconds away before the app lock asks again; None = only after a restart.
    pub fn lock_timeout_secs(&self) -> Option<i64> {
        match self.lock_timeout.as_str() {
            "MINUTE_1" => Some(60),
            "MINUTES_5" => Some(300),
            "MINUTES_15" => Some(900),
            "HOUR_1" => Some(3600),
            "RESTART" => None,
            _ => Some(0),
        }
    }

    /// Saving data now (the setting and the network).
    pub fn saving_data(&self) -> bool {
        match self.data_saver.as_str() {
            "always" => true,
            "off" => false,
            _ => super::network::state() == super::network::Net::Metered,
        }
    }
}

/// The random device id for application-only tokens, made once.
pub fn device_id() -> String {
    let p = read_fresh();
    if p.device_id.len() >= 20 {
        return p.device_id;
    }
    use rand::Rng;
    let id: String = rand::thread_rng().sample_iter(&rand::distributions::Alphanumeric).take(25).map(char::from).collect();
    update_fresh(|p| p.device_id = id.clone());
    id
}

/// Changes the settings from any thread (reads the file, not the main thread's copy).
pub fn update_fresh(f: impl FnOnce(&mut Prefs)) {
    let mut p = read_fresh();
    f(&mut p);
    write(&p);
}

pub fn dir() -> PathBuf {
    gtk::glib::user_config_dir().join("redctrl")
}

fn path() -> PathBuf {
    dir().join("settings.json")
}

thread_local! {
    static CACHE: RefCell<Option<Prefs>> = const { RefCell::new(None) };
    static WATCHERS: RefCell<Vec<(gtk::glib::WeakRef<gtk::Widget>, std::rc::Rc<dyn Fn(&Prefs)>)>> = const { RefCell::new(Vec::new()) };
}

/// The settings. (Each thread keeps its own cached copy; the main thread's is the one that changes.)
pub fn load() -> Prefs {
    if let Some(p) = CACHE.try_with(|c| c.borrow().clone()).ok().flatten() {
        return p;
    }
    let p = read_fresh();
    let _ = CACHE.try_with(|c| c.replace(Some(p.clone())));
    p
}

/// Reads the file again, without the cache (from Tokio threads).
pub fn read_fresh() -> Prefs {
    std::fs::read(path()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

fn write(p: &Prefs) {
    let path = path();
    if let Some(d) = path.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    if let Ok(j) = serde_json::to_vec_pretty(p) {
        let tmp = path.with_extension("json.tmp");
        if crate::data::write_private(&tmp, &j).is_ok() {
            let _ = std::fs::rename(&tmp, &path);
        }
    }
}

pub fn save(p: &Prefs) {
    write(p);
    let _ = CACHE.try_with(|c| c.replace(Some(p.clone())));
    let list: Vec<_> = WATCHERS
        .try_with(|w| {
            let mut w = w.borrow_mut();
            w.retain(|(r, _)| r.upgrade().is_some());
            w.iter().map(|(_, f)| f.clone()).collect()
        })
        .unwrap_or_default();
    for f in list {
        f(p);
    }
}

/// Changes the settings with `f` and saves them.
pub fn update(f: impl FnOnce(&mut Prefs)) -> Prefs {
    let mut p = load();
    f(&mut p);
    save(&p);
    p
}

