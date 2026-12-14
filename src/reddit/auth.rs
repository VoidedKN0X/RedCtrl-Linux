// SPDX-License-Identifier: GPL-3.0-only
//! Signing in to Reddit as an "installed app" (OAuth2 without a secret):
//! - you make a free app of type "installed app" at reddit.com/prefs/apps with the redirect
//!   address [REDIRECT_URI] and give RedCtrl its client id;
//! - RedCtrl opens Reddit's sign-in page in your browser and listens on that address, on this
//!   phone only (127.0.0.1), for the answer; you can also paste the address you land on;
//! - the refresh token goes into the keyring; access tokens (an hour each) stay in memory.
//! Without signing in, the same client id gets application-only tokens to read Reddit.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The redirect address to register with the Reddit app (exactly this).
pub const REDIRECT_URI: &str = "http://127.0.0.1:65010/authorize_callback";
const LISTEN: &str = "127.0.0.1:65010";

/// What RedCtrl asks to be allowed (Reddit shows these on its sign-in page).
pub const SCOPES: &str = "identity edit flair history mysubreddits privatemessages read report save submit subscribe vote wikiread account";

/// The signed-in account, kept in the keyring as JSON.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Account {
    pub client_id: String,
    pub refresh_token: String,
    pub username: String,
    pub icon: String,
}

struct Token {
    value: String,
    until: Instant,
    /// Belongs to the signed-in account (false: application-only).
    user: bool,
}

static TOKEN: Mutex<Option<Token>> = Mutex::new(None);
static ACCOUNT: Mutex<Option<Option<Account>>> = Mutex::new(None);
static REFRESHING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// Not set up yet: no client id.
#[derive(Debug)]
pub struct NotSetUp;
impl std::fmt::Display for NotSetUp {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(crate::i18n::t("Add your Reddit app's client id first (Settings → Reddit account)"))
    }
}
impl std::error::Error for NotSetUp {}

/// Signed out by Reddit (the app was removed or access was taken back).
#[derive(Debug)]
pub struct SignedOut;
impl std::fmt::Display for SignedOut {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(crate::i18n::t("Reddit signed you out. Sign in again from You."))
    }
}
impl std::error::Error for SignedOut {}

/// The account from the keyring (read once).
pub fn account() -> Option<Account> {
    if let Some(a) = ACCOUNT.lock().ok().and_then(|g| g.clone()) {
        return a;
    }
    let a = crate::data::keys::get_text(crate::data::keys::ACCOUNT).and_then(|s| serde_json::from_str::<Account>(&s).ok()).filter(|a| !a.refresh_token.is_empty());
    if let Ok(mut g) = ACCOUNT.lock() {
        *g = Some(a.clone());
    }
    a
}

/// Remembered account without asking the keyring (None also when not read yet).
pub fn cached_account() -> Option<Account> {
    ACCOUNT.lock().ok().and_then(|g| g.clone()).flatten()
}

pub fn signed_in() -> bool {
    cached_account().is_some()
}

pub fn username() -> Option<String> {
    cached_account().map(|a| a.username).filter(|u| !u.is_empty())
}

fn store(a: Option<Account>) -> bool {
    let ok = match &a {
        Some(a) => crate::data::keys::put_text(crate::data::keys::ACCOUNT, serde_json::to_string(a).unwrap_or_default()),
        None => {
            crate::data::keys::delete(crate::data::keys::ACCOUNT);
            true
        }
    };
    if let Ok(mut g) = ACCOUNT.lock() {
        *g = Some(a);
    }
    if let Ok(mut t) = TOKEN.lock() {
        *t = None;
    }
    ok
}

/// The client id to use: the account's, else the one in the settings.
pub fn client_id() -> String {
    cached_account().map(|a| a.client_id).filter(|c| !c.is_empty()).unwrap_or_else(|| crate::data::prefs::read_fresh().client_id)
}

/// A client id looks like Reddit's: 14-30 letters, digits, - and _.
pub fn valid_client_id(s: &str) -> bool {
    let s = s.trim();
    (10..=40).contains(&s.len()) && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn basic(client_id: &str) -> String {
    use base64::Engine;
    format!("Basic {}", base64::engine::general_purpose::STANDARD.encode(format!("{client_id}:")))
}

async fn token_request(client_id: &str, form: &[(&str, &str)]) -> anyhow::Result<Value> {
    let r = super::http()
        .post(format!("{}/api/v1/access_token", super::www_base()))
        .header(reqwest::header::USER_AGENT, super::user_agent())
        .header(reqwest::header::AUTHORIZATION, basic(client_id))
        .form(form)
        .send()
        .await?;
    let status = r.status().as_u16();
    let v: Value = r.json().await.unwrap_or(Value::Null);
    if let Some(e) = v.get("error").and_then(|e| e.as_str().map(str::to_string).or_else(|| e.as_u64().map(|n| n.to_string()))) {
        if e == "invalid_grant" || e == "401" {
            return Err(anyhow::Error::new(SignedOut));
        }
        let msg = match e.as_str() {
            "unsupported_grant_type" | "invalid_client" | "unauthorized_client" => crate::i18n::t("Reddit doesn't accept this client id. Check that the app is of type \"installed app\".").to_string(),
            _ => crate::i18n::f("Reddit refused the sign-in ({a0})", &[("a0", &super::short(&e))]),
        };
        return Err(anyhow::Error::new(super::ApiError { status, message: msg }));
    }
    if !(200..300).contains(&status) || v.get("access_token").is_none() {
        let msg = match status {
            401 => crate::i18n::t("Reddit doesn't accept this client id. Check that the app is of type \"installed app\".").to_string(),
            200..=299 => crate::i18n::t("Reddit sent an answer the app doesn't understand").to_string(),
            500..=599 => crate::i18n::t("Reddit is having trouble; try again later").to_string(),
            _ => crate::i18n::f("Reddit answered with error {a0}", &[("a0", &status)]),
        };
        return Err(anyhow::Error::new(super::ApiError { status, message: msg }));
    }
    Ok(v)
}

fn keep(v: &Value, user: bool) -> String {
    let value = v.get("access_token").and_then(Value::as_str).unwrap_or_default().to_string();
    let secs = v.get("expires_in").and_then(Value::as_u64).unwrap_or(3600);
    if let Ok(mut t) = TOKEN.lock() {
        *t = Some(Token { value: value.clone(), until: Instant::now() + Duration::from_secs(secs.saturating_sub(90).max(30)), user });
    }
    value
}

/// A valid access token: the cached one, a renewed one for the account, or an application-only one.
pub async fn access_token(force: bool) -> anyhow::Result<String> {
    let want_user = account().is_some();
    let cached = |force: bool| -> Option<String> {
        let t = TOKEN.lock().ok()?;
        let t = t.as_ref()?;
        (!force && t.until > Instant::now() && t.user == want_user).then(|| t.value.clone())
    };
    if let Some(v) = cached(force) {
        return Ok(v);
    }
    let _one = REFRESHING.lock().await;
    // Someone else renewed it while we waited.
    if !force {
        if let Some(v) = cached(false) {
            return Ok(v);
        }
    }
    if let Some(a) = account() {
        return match token_request(&a.client_id, &[("grant_type", "refresh_token"), ("refresh_token", &a.refresh_token)]).await {
            Ok(v) => Ok(keep(&v, true)),
            Err(e) if e.downcast_ref::<SignedOut>().is_some() => {
                store(None);
                Err(e)
            }
            Err(e) => Err(e),
        };
    }
    let cid = client_id();
    if cid.is_empty() {
        return Err(anyhow::Error::new(NotSetUp));
    }
    let device = crate::data::prefs::device_id();
    let v = token_request(&cid, &[("grant_type", "https://oauth.reddit.com/grants/installed_client"), ("device_id", &device)]).await?;
    Ok(keep(&v, false))
}

/// The page that asks you to allow RedCtrl, for `state`.
pub fn authorize_url(client_id: &str, state: &str) -> String {
    let mut u = url::Url::parse(&format!("{}/api/v1/authorize.compact", super::www_base())).expect("url");
    u.query_pairs_mut()
        .append_pair("client_id", client_id)
        .append_pair("response_type", "code")
        .append_pair("state", state)
        .append_pair("redirect_uri", REDIRECT_URI)
        .append_pair("duration", "permanent")
        .append_pair("scope", SCOPES);
    u.to_string()
}

pub fn new_state() -> String {
    use rand::Rng;
    rand::thread_rng().sample_iter(&rand::distributions::Alphanumeric).take(24).map(char::from).collect()
}

/// The code from the address Reddit sends you back to (`?state=…&code=…` or `?error=…`).
pub fn parse_redirect(addr: &str, state: &str) -> anyhow::Result<String> {
    let q = addr.split_once('?').map(|(_, q)| q).unwrap_or(addr);
    let q = q.split('#').next().unwrap_or(q);
    let mut code = None;
    let mut got_state = None;
    let mut error = None;
    for (k, v) in url::form_urlencoded::parse(q.as_bytes()) {
        match k.as_ref() {
            "code" => code = Some(v.to_string()),
            "state" => got_state = Some(v.to_string()),
            "error" => error = Some(v.to_string()),
            _ => {}
        }
    }
    if let Some(e) = error {
        let msg = if e == "access_denied" { crate::i18n::f("You didn't allow {app} on Reddit's page", &[("app", &crate::APP_NAME)]) } else { crate::i18n::f("Reddit refused the sign-in ({a0})", &[("a0", &e)]) };
        return Err(anyhow::Error::new(crate::ui::util::Message(msg)));
    }
    if got_state.as_deref() != Some(state) {
        return Err(anyhow::Error::new(crate::ui::util::Message(crate::i18n::t("That answer belongs to another sign-in; start again").into())));
    }
    code.filter(|c| !c.is_empty()).ok_or_else(|| anyhow::Error::new(crate::ui::util::Message(crate::i18n::t("There's no sign-in code in that address").into())))
}

const DONE_PAGE: &str = "<!doctype html><meta charset=utf-8><meta name=viewport content='width=device-width'><title>APP</title><body style='font-family:sans-serif;background:#120a10;color:#f6e9f2;display:flex;align-items:center;justify-content:center;height:90vh;text-align:center'><div><h2>APP</h2><p>MSG</p></div>";

/// Waits (up to 10 minutes) for the browser to come back to [REDIRECT_URI] on this phone, and
/// returns the address it asked for. `cancel` stops waiting.
pub async fn wait_for_redirect(cancel: tokio::sync::oneshot::Receiver<()>) -> anyhow::Result<String> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind(LISTEN).await.map_err(|_| anyhow::Error::new(crate::ui::util::Message(crate::i18n::t("Port 65010 on this phone is in use; paste the address instead").into())))?;
    let work = async {
        loop {
            let (mut s, _) = listener.accept().await?;
            let mut buf = vec![0u8; 8192];
            let n = tokio::time::timeout(Duration::from_secs(10), s.read(&mut buf)).await.unwrap_or(Ok(0)).unwrap_or(0);
            let req = String::from_utf8_lossy(&buf[..n]).to_string();
            let path = req.lines().next().and_then(|l| l.split_whitespace().nth(1)).unwrap_or("").to_string();
            if !path.starts_with("/authorize_callback") {
                let _ = s.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").await;
                continue;
            }
            let page = DONE_PAGE.replace("MSG", &crate::i18n::f("You can go back to {app} now.", &[("app", &crate::APP_NAME)])).replace("<title>APP</title>", &format!("<title>{}</title>", crate::APP_NAME)).replace("<h2>APP</h2>", &format!("<h2>{}</h2>", crate::APP_NAME));
            let resp = format!("HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{page}", page.len());
            let _ = s.write_all(resp.as_bytes()).await;
            let _ = s.shutdown().await;
            return anyhow::Ok(format!("{REDIRECT_URI}{}", path.trim_start_matches("/authorize_callback")));
        }
    };
    tokio::select! {
        r = work => r,
        _ = cancel => Err(anyhow::anyhow!("cancelled")),
        _ = tokio::time::sleep(Duration::from_secs(600)) => Err(anyhow::Error::new(crate::ui::util::Message(crate::i18n::t("The sign-in took too long; start again").into()))),
    }
}

/// Swaps the code for tokens, finds out who you are and keeps the account.
pub async fn finish(client_id: String, code: String) -> anyhow::Result<Account> {
    let v = token_request(&client_id, &[("grant_type", "authorization_code"), ("code", &code), ("redirect_uri", REDIRECT_URI)]).await?;
    let refresh = v.get("refresh_token").and_then(Value::as_str).unwrap_or_default().to_string();
    if refresh.is_empty() {
        return Err(anyhow::Error::new(crate::ui::util::Message(crate::i18n::t("Reddit sent no refresh token; try again").into())));
    }
    let access = v.get("access_token").and_then(Value::as_str).unwrap_or_default().to_string();
    // Who you are, with the new token.
    let me: Value = super::http()
        .get(format!("{}/api/v1/me", super::oauth_base()))
        .query(&[("raw_json", "1")])
        .header(reqwest::header::USER_AGENT, super::user_agent())
        .bearer_auth(&access)
        .send()
        .await?
        .json()
        .await?;
    let username = me.get("name").and_then(Value::as_str).unwrap_or_default().to_string();
    let icon = me.get("icon_img").and_then(Value::as_str).map(|s| s.split('?').next().unwrap_or(s).to_string()).unwrap_or_default();
    let a = Account { client_id: client_id.clone(), refresh_token: refresh, username, icon };
    if !store(Some(a.clone())) {
        return Err(anyhow::Error::new(crate::ui::util::Message(crate::i18n::t("Couldn't save the sign-in in the keyring").into())));
    }
    keep(&v, true);
    crate::data::prefs::update_fresh(|p| p.client_id = client_id);
    Ok(a)
}

/// Signs out: tells Reddit to forget the refresh token, then forgets it here.
pub async fn sign_out() {
    if let Some(a) = account() {
        let _ = super::http()
            .post(format!("{}/api/v1/revoke_token", super::www_base()))
            .header(reqwest::header::USER_AGENT, super::user_agent())
            .header(reqwest::header::AUTHORIZATION, basic(&a.client_id))
            .form(&[("token", a.refresh_token.as_str()), ("token_type_hint", "refresh_token")])
            .send()
            .await;
    }
    store(None);
}

/// Forgets the account without asking Reddit (Delete all data, Forgot PIN).
pub fn forget() {
    store(None);
}

/// After changing the client id: tokens of the old one go.
pub fn client_changed() {
    if let Ok(mut t) = TOKEN.lock() {
        *t = None;
    }
}

/// Updates the account picture once it's known.
pub fn set_icon(icon: &str) {
    if let Some(mut a) = cached_account() {
        if a.icon != icon {
            a.icon = icon.to_string();
            store(Some(a));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redirect_parsing() {
        assert_eq!(parse_redirect("http://127.0.0.1:65010/authorize_callback?state=abc&code=XYZ#_", "abc").unwrap(), "XYZ");
        assert!(parse_redirect("http://127.0.0.1:65010/authorize_callback?state=zzz&code=XYZ", "abc").is_err());
        assert!(parse_redirect("http://127.0.0.1:65010/authorize_callback?state=abc&error=access_denied", "abc").is_err());
        assert!(parse_redirect("state=abc", "abc").is_err());
    }

    #[test]
    fn client_ids() {
        assert!(valid_client_id("aB3dE5fG7hI9jK"));
        assert!(valid_client_id(" p-q_r1234567890 "));
        assert!(!valid_client_id("short"));
        assert!(!valid_client_id("has space inside it"));
    }

    #[test]
    fn authorize_has_everything() {
        let u = authorize_url("abcdefghij1234", "st4te");
        assert!(u.contains("client_id=abcdefghij1234"));
        assert!(u.contains("duration=permanent"));
        assert!(u.contains("redirect_uri=http%3A%2F%2F127.0.0.1%3A65010%2Fauthorize_callback"));
        assert!(u.contains("state=st4te"));
    }
}
