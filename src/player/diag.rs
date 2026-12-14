// SPDX-License-Identifier: GPL-3.0-only
//! A small playback diagnostics log, only when you turn on "Save playback diagnostics" (off by
//! default), so a report like "it got stuck" can be looked into:
//! ~/.local/state/redctrl/playback.log (the previous one in playback.log.1). Only technical
//! facts go in: which client gave the streams, codecs, picture size, bit rates, the decoder
//! GStreamer picked, frames shown and dropped, the buffer, CPU use, network speed and what the
//! watchdog did. Never addresses, tokens, titles, names or other user data.

use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;


const MAX_BYTES: u64 = 256 * 1024;

static LOCK: Mutex<()> = Mutex::new(());

pub fn path() -> PathBuf {
    let base = std::env::var_os("XDG_STATE_HOME").map(PathBuf::from).filter(|p| p.is_absolute()).unwrap_or_else(|| gtk::glib::home_dir().join(".local").join("state"));
    base.join("redctrl").join("playback.log")
}

/// Appends one line (`event` and `key=value` pairs), starting a new file when this one is full.
pub fn log(event: &str, fields: &str) {
    if !crate::data::prefs::load().playback_diagnostics {
        return;
    }
    let _g = LOCK.lock();
    let p = path();
    if let Some(dir) = p.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if std::fs::metadata(&p).map(|m| m.len() > MAX_BYTES).unwrap_or(false) {
        let _ = std::fs::rename(&p, p.with_extension("log.1"));
    }
    let now = gtk::glib::DateTime::now_local().ok().and_then(|d| d.format("%Y-%m-%d %H:%M:%S").ok()).map(|s| s.to_string()).unwrap_or_default();
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&p) {
        let _ = writeln!(f, "{now} {event} {fields}");
    }
}

/// Deletes the log (when diagnostics are turned off).
pub fn clear() {
    let p = path();
    let _ = std::fs::remove_file(p.with_extension("log.1"));
    let _ = std::fs::remove_file(p);
}
