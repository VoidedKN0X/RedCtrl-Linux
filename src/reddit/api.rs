// SPDX-License-Identifier: GPL-3.0-only
//! The Reddit API calls the app makes (docs: reddit.com/dev/api).

use serde_json::Value;

use super::models::{self, Comment, Listing, Multi, Node, Post, Subreddit, User};
use super::{get, post};

pub const PAGE: u32 = 25;

/// Where a feed comes from.
#[derive(Clone, Debug, PartialEq)]
pub enum Feed {
    /// Your home feed (signed in), or Reddit's front page without an account.
    Home,
    Popular,
    All,
    Subreddit(String),
    /// A multireddit by its path ("/user/alex/m/news").
    Multi(String),
    User { name: String, what: String },
    Saved,
    Hidden,
    Upvoted,
}

/// "best", "hot", "new", "top", "rising", "controversial"; `t` for top/controversial.
#[derive(Clone, Debug, PartialEq)]
pub struct Sort {
    pub by: String,
    pub t: String,
}

impl Default for Sort {
    fn default() -> Self {
        Sort { by: "best".into(), t: "day".into() }
    }
}

pub const SORTS: [&str; 6] = ["best", "hot", "new", "top", "rising", "controversial"];
pub const TIMES: [&str; 6] = ["hour", "day", "week", "month", "year", "all"];
pub const COMMENT_SORTS: [&str; 7] = ["confidence", "top", "new", "controversial", "old", "qa", "random"];

fn me() -> anyhow::Result<String> {
    super::auth::username().ok_or_else(|| anyhow::Error::new(crate::ui::util::Message(crate::i18n::t("Sign in to see this").into())))
}

/// One page of a feed.
pub async fn feed(feed: &Feed, sort: &Sort, after: Option<String>) -> anyhow::Result<Listing> {
    let by = sort.by.as_str();
    // "best" only exists for the home feed.
    let sub_by = if by == "best" { "hot" } else { by };
    let path = match feed {
        Feed::Home if super::auth::signed_in() => format!("/{by}"),
        Feed::Home => format!("/{sub_by}"),
        Feed::Popular => format!("/r/popular/{sub_by}"),
        Feed::All => format!("/r/all/{sub_by}"),
        Feed::Subreddit(s) => format!("/r/{s}/{sub_by}"),
        Feed::Multi(p) => format!("{}/{sub_by}", p.trim_end_matches('/')),
        Feed::User { name, what } => format!("/user/{name}/{what}"),
        Feed::Saved => format!("/user/{}/saved", me()?),
        Feed::Hidden => format!("/user/{}/hidden", me()?),
        Feed::Upvoted => format!("/user/{}/upvoted", me()?),
    };
    let mut q: Vec<(&str, String)> = vec![("limit", PAGE.to_string()), ("sr_detail", "1".into())];
    if let Some(a) = after {
        q.push(("after", a));
    }
    if matches!(feed, Feed::User { .. }) {
        q.push(("sort", if SORTS.contains(&by) && by != "best" && by != "rising" { by.to_string() } else { "new".into() }));
    }
    if by == "top" || by == "controversial" {
        q.push(("t", sort.t.clone()));
    }
    let v = get(&path, &q).await?;
    let mut l = models::listing(&v);
    // Never ads.
    l.items.retain(|t| !matches!(t, models::Thing::Post(p) if p.promoted));
    Ok(l)
}

/// A post and its comments (`comment`: just the thread from that comment, with `context` parents).
pub async fn comments(id: &str, sort: &str, comment: Option<&str>, context: Option<u32>) -> anyhow::Result<(Post, Vec<Node>)> {
    let path = match comment {
        Some(c) => format!("/comments/{id}/_/{c}"),
        None => format!("/comments/{id}"),
    };
    let mut q: Vec<(&str, String)> = vec![("sort", sort.to_string()), ("limit", "200".into()), ("sr_detail", "1".into())];
    if let Some(c) = context {
        q.push(("context", c.to_string()));
    }
    let v = get(&path, &q).await?;
    let arr = v.as_array().ok_or_else(|| anyhow::anyhow!("unexpected answer"))?;
    let post = arr.first().and_then(|l| l.pointer("/data/children/0/data")).map(Post::from).ok_or_else(|| anyhow::anyhow!("no post"))?;
    let nodes = arr.get(1).and_then(|l| l.pointer("/data/children")).and_then(Value::as_array).map(|c| models::nodes(c)).unwrap_or_default();
    Ok((post, nodes))
}

/// The comments behind a "load more".
pub async fn more_children(link: &str, children: &[String], sort: &str) -> anyhow::Result<Vec<Node>> {
    let mut out = vec![];
    // At most 100 ids per call.
    for chunk in children.chunks(100) {
        let v = get("/api/morechildren", &[("api_type", "json".into()), ("link_id", link.to_string()), ("children", chunk.join(",")), ("sort", sort.to_string()), ("limit_children", "false".into())]).await?;
        let things = v.pointer("/json/data/things").and_then(Value::as_array).cloned().unwrap_or_default();
        out.extend(models::tree_from_flat(&things));
    }
    Ok(out)
}

/// 1 up, -1 down, 0 none.
pub async fn vote(fullname: &str, dir: i32) -> anyhow::Result<()> {
    post("/api/vote", &[("id", fullname), ("dir", &dir.to_string())]).await.map(|_| ())
}

pub async fn save(fullname: &str, on: bool) -> anyhow::Result<()> {
    post(if on { "/api/save" } else { "/api/unsave" }, &[("id", fullname)]).await.map(|_| ())
}

pub async fn hide(fullname: &str, on: bool) -> anyhow::Result<()> {
    post(if on { "/api/hide" } else { "/api/unhide" }, &[("id", fullname)]).await.map(|_| ())
}

/// Replies to a post (t3), comment (t1) or message (t4); returns the new comment.
pub async fn reply(parent: &str, text: &str) -> anyhow::Result<Option<Comment>> {
    let v = post("/api/comment", &[("api_type", "json"), ("thing_id", parent), ("text", text)]).await?;
    Ok(v.pointer("/json/data/things/0/data").map(Comment::from))
}

pub async fn edit(fullname: &str, text: &str) -> anyhow::Result<Value> {
    let v = post("/api/editusertext", &[("api_type", "json"), ("thing_id", fullname), ("text", text)]).await?;
    Ok(v.pointer("/json/data/things/0/data").cloned().unwrap_or(Value::Null))
}

pub async fn delete(fullname: &str) -> anyhow::Result<()> {
    post("/api/del", &[("id", fullname)]).await.map(|_| ())
}

pub async fn report(fullname: &str, reason: &str, sub_rule: bool) -> anyhow::Result<()> {
    let key = if sub_rule { "rule_reason" } else { "site_reason" };
    post("/api/report", &[("api_type", "json"), ("thing_id", fullname), ("reason", reason), (key, reason)]).await.map(|_| ())
}

pub async fn about(sub: &str) -> anyhow::Result<Subreddit> {
    let v = get(&format!("/r/{sub}/about"), &[]).await?;
    Ok(Subreddit::from(v.get("data").unwrap_or(&Value::Null)))
}

pub async fn rules(sub: &str) -> anyhow::Result<(Vec<models::Rule>, Vec<String>)> {
    Ok(models::rules(&get(&format!("/r/{sub}/about/rules"), &[]).await?))
}

pub async fn link_flairs(sub: &str) -> anyhow::Result<Vec<models::Flair>> {
    Ok(models::flairs(&get(&format!("/r/{sub}/api/link_flair_v2"), &[]).await?))
}

pub async fn subscribe(sub: &str, on: bool) -> anyhow::Result<()> {
    post("/api/subscribe", &[("action", if on { "sub" } else { "unsub" }), ("sr_name", sub), ("skip_initial_defaults", "true")]).await.map(|_| ())
}

/// Every subreddit you follow (all pages).
pub async fn subscriptions() -> anyhow::Result<Vec<Subreddit>> {
    let mut out = vec![];
    let mut after: Option<String> = None;
    for _ in 0..20 {
        let mut q: Vec<(&str, String)> = vec![("limit", "100".into())];
        if let Some(a) = &after {
            q.push(("after", a.clone()));
        }
        let l = models::listing(&get("/subreddits/mine/subscriber", &q).await?);
        for t in l.items {
            if let models::Thing::Subreddit(s) = t {
                out.push(*s);
            }
        }
        after = l.after;
        if after.is_none() {
            break;
        }
    }
    out.sort_by_key(|s| s.name.to_lowercase());
    Ok(out)
}

pub async fn multis() -> anyhow::Result<Vec<Multi>> {
    let v = get("/api/multi/mine", &[("expand_srs", "false".into())]).await?;
    Ok(v.as_array().map(|a| a.iter().filter_map(|m| m.get("data").map(Multi::from)).collect()).unwrap_or_default())
}

/// Makes a multireddit ("name" becomes its path).
pub async fn create_multi(name: &str, subs: &[String]) -> anyhow::Result<()> {
    let user = me()?;
    let slug: String = name.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_').take(50).collect();
    let model = serde_json::json!({"display_name": name, "visibility": "private", "subreddits": subs.iter().map(|s| serde_json::json!({"name": s})).collect::<Vec<_>>()});
    post(&format!("/api/multi/user/{user}/m/{}", slug.to_lowercase()), &[("model", &model.to_string())]).await.map(|_| ())
}

pub async fn delete_multi(path: &str) -> anyhow::Result<()> {
    super::call(reqwest::Method::DELETE, &format!("/api/multi{path}"), &[], super::Body::None).await.map(|_| ())
}

pub async fn multi_add(path: &str, sub: &str, on: bool) -> anyhow::Result<()> {
    let p = format!("/api/multi{path}/r/{sub}");
    if on {
        super::call(reqwest::Method::PUT, &p, &[], super::Body::Form(vec![("model".into(), serde_json::json!({"name": sub}).to_string())])).await.map(|_| ())
    } else {
        super::call(reqwest::Method::DELETE, &p, &[], super::Body::None).await.map(|_| ())
    }
}

/// Search: `kind` "link", "sr" or "user".
pub async fn search(q: &str, kind: &str, sort: &str, t: &str, within: Option<&str>, after: Option<String>, nsfw: bool) -> anyhow::Result<Listing> {
    let path = match within {
        Some(s) => format!("/r/{s}/search"),
        None => "/search".into(),
    };
    let mut query: Vec<(&str, String)> = vec![("q", q.to_string()), ("type", kind.to_string()), ("limit", PAGE.to_string()), ("sr_detail", "1".into())];
    if kind == "link" {
        query.push(("sort", sort.to_string()));
        query.push(("t", t.to_string()));
    }
    if within.is_some() {
        query.push(("restrict_sr", "1".into()));
    }
    if nsfw {
        query.push(("include_over_18", "on".into()));
    }
    if let Some(a) = after {
        query.push(("after", a));
    }
    let mut l = models::listing(&get(&path, &query).await?);
    l.items.retain(|t| !matches!(t, models::Thing::Post(p) if p.promoted));
    Ok(l)
}

/// Subreddit names starting with `q` (for the submit and multireddit pickers).
pub async fn autocomplete(q: &str, nsfw: bool) -> anyhow::Result<Vec<Subreddit>> {
    let v = get("/api/subreddit_autocomplete_v2", &[("query", q.to_string()), ("include_over_18", nsfw.to_string()), ("include_profiles", "false".into()), ("limit", "10".into())]).await?;
    Ok(models::listing(&v).items.into_iter().filter_map(|t| if let models::Thing::Subreddit(s) = t { Some(*s) } else { None }).collect())
}

pub async fn user(name: &str) -> anyhow::Result<User> {
    let v = get(&format!("/user/{name}/about"), &[]).await?;
    Ok(User::from(v.get("data").unwrap_or(&Value::Null)))
}

pub async fn me_about() -> anyhow::Result<User> {
    let v = get("/api/v1/me", &[]).await?;
    Ok(User::from(&v))
}

/// "inbox", "unread", "messages", "comments", "selfreply", "mentions", "sent".
pub async fn inbox(which: &str, after: Option<String>) -> anyhow::Result<Listing> {
    let mut q: Vec<(&str, String)> = vec![("limit", PAGE.to_string())];
    if let Some(a) = after {
        q.push(("after", a));
    }
    Ok(models::listing(&get(&format!("/message/{which}"), &q).await?))
}

/// Unread inbox items, without marking them read.
pub async fn unread() -> anyhow::Result<Vec<models::Message>> {
    let l = models::listing(&get("/message/unread", &[("limit", "50".into()), ("mark", "false".into())]).await?);
    Ok(l.items.into_iter().filter_map(|t| match t {
        models::Thing::Message(m) => Some(*m),
        models::Thing::Comment(c) => Some(models::Message { id: c.id.clone(), name: c.name.clone(), author: c.author.clone(), body: c.body.clone(), created: c.created, unread: true, was_comment: true, kind: "comment_reply".into(), ..Default::default() }),
        _ => None,
    }).collect())
}

pub async fn mark_read(fullnames: &[String], read: bool) -> anyhow::Result<()> {
    post(if read { "/api/read_message" } else { "/api/unread_message" }, &[("id", &fullnames.join(","))]).await.map(|_| ())
}

pub async fn mark_all_read() -> anyhow::Result<()> {
    post("/api/read_all_messages", &[]).await.map(|_| ())
}

pub async fn compose(to: &str, subject: &str, text: &str) -> anyhow::Result<()> {
    post("/api/compose", &[("api_type", "json"), ("to", to), ("subject", subject), ("text", text)]).await.map(|_| ())
}

/// Blocks someone: you no longer see them, they can't message you.
pub async fn block_user(name: &str) -> anyhow::Result<()> {
    post("/api/block_user", &[("name", name)]).await.map(|_| ())
}

pub async fn unblock_user(name: &str) -> anyhow::Result<()> {
    let my = super::get("/api/v1/me", &[]).await?;
    let container = format!("t2_{}", models::s(&my, "id"));
    post("/api/unfriend", &[("name", name), ("type", "enemy"), ("container", &container)]).await.map(|_| ())
}

/// The people you blocked.
pub async fn blocked() -> anyhow::Result<Vec<String>> {
    let v = get("/prefs/blocked", &[]).await?;
    Ok(v.pointer("/data/children").and_then(Value::as_array).map(|a| a.iter().map(|x| models::s(x, "name")).collect()).unwrap_or_default())
}

/// Your Reddit account's "show mature content" setting.
pub async fn set_account_nsfw(on: bool) -> anyhow::Result<()> {
    super::call(reqwest::Method::PATCH, "/api/v1/me/prefs", &[], super::Body::Json(serde_json::json!({"over_18": on, "search_include_over_18": on}))).await.map(|_| ())
}

/// A new post.
#[derive(Clone, Debug, Default)]
pub struct Submission {
    pub subreddit: String,
    pub title: String,
    /// "self", "link" or "image".
    pub kind: String,
    pub text: String,
    pub url: String,
    pub nsfw: bool,
    pub spoiler: bool,
    pub flair_id: String,
    pub flair_text: String,
    pub replies: bool,
}

/// Sends a post; returns its address when Reddit says it.
pub async fn submit(s: &Submission) -> anyhow::Result<Option<String>> {
    let mut f: Vec<(&str, &str)> = vec![("api_type", "json"), ("sr", &s.subreddit), ("title", &s.title), ("kind", &s.kind), ("resubmit", "true"), ("sendreplies", if s.replies { "true" } else { "false" })];
    match s.kind.as_str() {
        "self" => f.push(("text", &s.text)),
        _ => f.push(("url", &s.url)),
    }
    if s.nsfw {
        f.push(("nsfw", "true"));
    }
    if s.spoiler {
        f.push(("spoiler", "true"));
    }
    if !s.flair_id.is_empty() {
        f.push(("flair_id", &s.flair_id));
        if !s.flair_text.is_empty() {
            f.push(("flair_text", &s.flair_text));
        }
    }
    let v = post("/api/submit", &f).await?;
    Ok(v.pointer("/json/data/url").and_then(Value::as_str).map(str::to_string).or_else(|| v.pointer("/json/data/user_submitted_page").and_then(Value::as_str).map(str::to_string)))
}

/// Uploads a picture through Reddit's media asset flow: ask for an upload slot, send the file to
/// the storage address Reddit names, return the picture's address for an "image" post.
pub async fn upload_image(name: &str, mime: &str, bytes: Vec<u8>) -> anyhow::Result<String> {
    let v = post("/api/media/asset.json", &[("filepath", name), ("mimetype", mime)]).await?;
    let action = v.pointer("/args/action").and_then(Value::as_str).ok_or_else(|| anyhow::anyhow!("no upload address"))?;
    // "//bucket.s3…": https (plain http only for the local test mock).
    let scheme = if super::oauth_base().starts_with("http://") { "http:" } else { "https:" };
    let action = if action.starts_with("//") { format!("{scheme}{action}") } else { action.to_string() };
    let fields = v.pointer("/args/fields").and_then(Value::as_array).cloned().unwrap_or_default();
    let mut form = reqwest::multipart::Form::new();
    let mut key = String::new();
    for fld in &fields {
        let (n, val) = (models::s(fld, "name"), models::s(fld, "value"));
        if n == "key" {
            key = val.clone();
        }
        form = form.text(n, val);
    }
    form = form.part("file", reqwest::multipart::Part::bytes(bytes).file_name(name.to_string()).mime_str(mime)?);
    let r = super::http().post(&action).header(reqwest::header::USER_AGENT, super::user_agent()).multipart(form).send().await?;
    if !r.status().is_success() {
        return Err(anyhow::Error::new(crate::ui::util::Message(crate::i18n::f("The picture upload failed ({a0})", &[("a0", &r.status().as_u16())]))));
    }
    let body = r.text().await.unwrap_or_default();
    // The storage answers with XML: <Location>…</Location>.
    if let Some(loc) = body.split("<Location>").nth(1).and_then(|x| x.split("</Location>").next()) {
        return Ok(super::html::unescape(loc));
    }
    Ok(format!("{}/{}", action.trim_end_matches('/'), key))
}
