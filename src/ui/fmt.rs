// SPDX-License-Identifier: GPL-3.0-only
//! Numbers and times in your language: scores, member counts, ages.

use crate::i18n::{p, t};

/// "1:02:03" or "2:03".
pub fn clock(ms: i64) -> String {
    let total = (ms / 1000).max(0);
    let (h, m, s) = (total / 3600, (total % 3600) / 60, total % 60);
    if h > 0 { format!("{h}:{m:02}:{s:02}") } else { format!("{m}:{s:02}") }
}

/// 1234 → "1.2K", 1700000 → "1.7M" (the decimal sign of your language); negative too.
pub fn compact(n: i64) -> String {
    let neg = n < 0;
    let a = n.unsigned_abs();
    let (v, unit) = match a {
        a if a >= 1_000_000_000 => (a as f64 / 1e9, t("B")),
        a if a >= 1_000_000 => (a as f64 / 1e6, t("M")),
        a if a >= 10_000 => (a as f64 / 1e3, t("K")),
        _ => return n.to_string(),
    };
    let s = if v < 10.0 { format!("{v:.1}") } else { format!("{v:.0}") };
    let s = s.trim_end_matches(".0").to_string();
    let s = if crate::i18n::language() == "en" { s } else { s.replace('.', ",") };
    format!("{}{s}{unit}", if neg { "-" } else { "" })
}

/// "3d", "5h", "2mo": Reddit's short ages.
pub fn short_ago(at: i64) -> String {
    let d = (crate::data::history::now() - at).max(0);
    let (n, unit) = match d {
        d if d >= 365 * 86_400 => (d / (365 * 86_400), t("y")),
        d if d >= 30 * 86_400 => (d / (30 * 86_400), t("mo")),
        d if d >= 86_400 => (d / 86_400, t("d")),
        d if d >= 3600 => (d / 3600, t("h")),
        d if d >= 60 => (d / 60, t("min")),
        _ => return t("now").to_string(),
    };
    format!("{n}{unit}")
}

pub fn members(n: i64) -> String {
    p("{n} member", "{n} members", n, &[]).replace(&n.to_string(), &compact(n))
}

pub fn comments(n: i64) -> String {
    p("{n} comment", "{n} comments", n, &[]).replace(&n.to_string(), &compact(n))
}

pub fn points(n: i64) -> String {
    p("{n} point", "{n} points", n, &[]).replace(&n.to_string(), &compact(n))
}

/// A date like "14 Dec 2026" in the phone's language.
pub fn date(at: i64) -> String {
    gtk::glib::DateTime::from_unix_local(at).ok().map(|d| crate::i18n::format_date(&d, "%e %b %Y")).map(|s| s.trim().to_string()).unwrap_or_default()
}
