// SPDX-License-Identifier: GPL-3.0-only
//! Reddit's official API (oauth.reddit.com) as an "installed app": your own client id (made at
//! reddit.com/prefs/apps), a refresh token after you sign in (kept in the keyring), or
//! application-only tokens for reading without an account. Access tokens are renewed by
//! themselves; Reddit's rate-limit headers are respected (requests wait for the window to reset
//! instead of going over); the User-Agent follows Reddit's rules.

pub mod api;
pub mod auth;
pub mod html;
pub mod links;
pub mod models;
#[cfg(test)]
mod mock_test;

use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde_json::Value;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Where the API lives. REDCTRL_TEST=1 with REDCTRL_API=http://127.0.0.1:port sends
/// everything (tokens too) to a local mock instead.
pub fn oauth_base() -> String {
    test_base().unwrap_or_else(|| "https://oauth.reddit.com".into())
}

/// reddit.com itself (sign-in page and tokens).
pub fn www_base() -> String {
    test_base().unwrap_or_else(|| "https://www.reddit.com".into())
}

fn test_base() -> Option<String> {
    if !crate::test_mode() {
        return None;
    }
    crate::hook!("REDCTRL_API").ok().filter(|s| s.starts_with("http://127.0.0.1:") || s.starts_with("http://localhost:")).map(|s| s.trim_end_matches('/').to_string())
}

/// `linux:com.vknxworks.RedCtrl:1.0.0 (by /u/name)` once we know who you are.
pub fn user_agent() -> String {
    let who = auth::username();
    match who {
        Some(u) if !u.is_empty() => format!("linux:{}:{VERSION} (by /u/{u})", crate::APP_ID),
        _ => format!("linux:{}:{VERSION}", crate::APP_ID),
    }
}

/// One shared HTTP client (connection reuse); the User-Agent is set per request.
pub fn http() -> &'static reqwest::Client {
    static C: std::sync::OnceLock<reqwest::Client> = std::sync::OnceLock::new();
    C.get_or_init(|| reqwest::Client::builder().gzip(true).timeout(Duration::from_secs(30)).connect_timeout(Duration::from_secs(12)).build().expect("http client"))
}

/// An error Reddit sent, in its words (shown as is).
#[derive(Debug)]
pub struct ApiError {
    #[allow(dead_code)]
    pub status: u16,
    pub message: String,
}

impl std::fmt::Display for ApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}
impl std::error::Error for ApiError {}

fn api_err(status: u16, message: impl Into<String>) -> anyhow::Error {
    anyhow::Error::new(ApiError { status, message: short(&message.into()) })
}

/// A server's text, cut to a length a message can show (a broken or hostile answer can be huge).
pub fn short(s: &str) -> String {
    const MAX: usize = 80;
    // No control or direction-changing characters (they could turn the rest of the line around).
    let clean: String = s.trim().chars().filter(|c| !c.is_control() && !matches!(c, '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')).collect();
    match clean.char_indices().nth(MAX) {
        Some((i, _)) => format!("{}…", &clean[..i]),
        None => clean,
    }
}

#[cfg(test)]
mod short_tests {
    #[test]
    fn short_texts() {
        assert_eq!(super::short("  Not Found "), "Not Found");
        let long = "\u{202E}😀".repeat(5000);
        let s = super::short(&long);
        assert_eq!(s.chars().count(), 81);
        assert!(!s.contains('\u{202E}'));
        assert!(s.ends_with('…'));
    }
}

// ---------------------------------------------------------------- rate limit

/// Reddit's window: requests left and when it resets.
struct Window {
    remaining: f64,
    reset_at: Instant,
    used: f64,
}

static WINDOW: Mutex<Option<Window>> = Mutex::new(None);

/// What the last answer said (for Settings → Reddit connection): (used, remaining, seconds to reset).
pub fn rate_status() -> Option<(u32, u32, u64)> {
    let w = WINDOW.lock().ok()?;
    let w = w.as_ref()?;
    Some((w.used as u32, w.remaining as u32, w.reset_at.saturating_duration_since(Instant::now()).as_secs()))
}

/// Remembers X-Ratelimit-Remaining / -Reset / -Used.
fn note_headers(h: &reqwest::header::HeaderMap) {
    let num = |k: &str| h.get(k).and_then(|v| v.to_str().ok()).and_then(|v| v.trim().parse::<f64>().ok());
    if let (Some(rem), Some(reset)) = (num("x-ratelimit-remaining"), num("x-ratelimit-reset")) {
        if let Ok(mut w) = WINDOW.lock() {
            *w = Some(Window { remaining: rem, reset_at: Instant::now() + Duration::from_secs_f64(reset.max(0.0)), used: num("x-ratelimit-used").unwrap_or(0.0) });
        }
    }
}

/// Waits when the window is used up (at most a minute; longer is an error to show).
async fn wait_for_window() -> anyhow::Result<()> {
    let wait = {
        let mut g = WINDOW.lock().map_err(|_| anyhow::anyhow!("lock"))?;
        match g.as_mut() {
            Some(w) if w.remaining < 1.0 => {
                let left = w.reset_at.saturating_duration_since(Instant::now());
                if left.is_zero() {
                    *g = None;
                    None
                } else {
                    Some(left)
                }
            }
            Some(w) => {
                // Count this request now, so parallel requests don't all go out on the last one.
                w.remaining -= 1.0;
                None
            }
            None => None,
        }
    };
    if let Some(d) = wait {
        if d > Duration::from_secs(60) {
            return Err(api_err(429, crate::i18n::f("Reddit's request limit is reached; try again in {a0} s", &[("a0", &d.as_secs())])));
        }
        tokio::time::sleep(d).await;
    }
    Ok(())
}

// ---------------------------------------------------------------- requests

/// What a request sends.
pub enum Body {
    None,
    Form(Vec<(String, String)>),
    Json(Value),
}

/// Calls the API with the current token (renewing it when needed, once more after a 401).
pub async fn call(method: reqwest::Method, path: &str, query: &[(&str, String)], body: Body) -> anyhow::Result<Value> {
    let mut retried = false;
    loop {
        let token = auth::access_token(retried).await?;
        wait_for_window().await?;
        let url = if path.starts_with("http") { path.to_string() } else { format!("{}{}", oauth_base(), path) };
        let mut q: Vec<(&str, String)> = query.to_vec();
        q.push(("raw_json", "1".into()));
        let mut rb = http().request(method.clone(), &url).query(&q).header(reqwest::header::USER_AGENT, user_agent()).bearer_auth(&token);
        rb = match &body {
            Body::None => rb,
            Body::Form(f) => rb.form(f),
            Body::Json(v) => rb.json(v),
        };
        let r = rb.send().await?;
        note_headers(r.headers());
        let status = r.status().as_u16();
        if status == 401 && !retried {
            retried = true;
            continue;
        }
        let text = r.text().await.unwrap_or_default();
        if status == 429 {
            return Err(api_err(429, crate::i18n::t("Reddit says too many requests; wait a minute")));
        }
        if !(200..300).contains(&status) {
            let v: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
            let msg = v.get("message").and_then(Value::as_str).or_else(|| v.get("explanation").and_then(Value::as_str)).or_else(|| v.get("reason").and_then(Value::as_str)).map(str::to_string);
            // Reddit's own texts for these ("Not Found", "Forbidden", …) are English only.
            let known = matches!(status, 403 | 404 | 500..=599);
            return Err(api_err(status, if known { status_text(status) } else { msg.unwrap_or_else(|| status_text(status)) }));
        }
        if text.trim().is_empty() {
            return Ok(Value::Null);
        }
        let Ok(v) = serde_json::from_str::<Value>(&text) else {
            return Err(api_err(status, crate::i18n::t("Reddit sent an answer the app doesn't understand")));
        };
        check_json_errors(&v)?;
        return Ok(v);
    }
}

fn status_text(status: u16) -> String {
    use crate::i18n::t;
    match status {
        403 => t("Reddit doesn't allow this (private, quarantined or banned)").into(),
        404 => t("Not found on Reddit").into(),
        500..=599 => t("Reddit is having trouble; try again later").into(),
        _ => crate::i18n::f("Reddit answered with error {a0}", &[("a0", &status)]),
    }
}

/// `{"json": {"errors": [["RATELIMIT", "you are doing that too much…", "ratelimit"]]}}`
fn check_json_errors(v: &Value) -> anyhow::Result<()> {
    if let Some(errs) = v.pointer("/json/errors").and_then(Value::as_array) {
        if let Some(e) = errs.first() {
            let msg = e.get(1).and_then(Value::as_str).or_else(|| e.get(0).and_then(Value::as_str)).unwrap_or("error");
            return Err(api_err(400, msg.to_string()));
        }
    }
    Ok(())
}

pub async fn get(path: &str, query: &[(&str, String)]) -> anyhow::Result<Value> {
    call(reqwest::Method::GET, path, query, Body::None).await
}

pub async fn post(path: &str, form: &[(&str, &str)]) -> anyhow::Result<Value> {
    let f = form.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
    call(reqwest::Method::POST, path, &[], Body::Form(f)).await
}
