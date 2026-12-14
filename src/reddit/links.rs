// SPDX-License-Identifier: GPL-3.0-only
//! Reddit addresses opened in the app: reddit.com (www., old., new., np., m., i.), redd.it short
//! links, the reddit: scheme (reddit://r/x, reddit:/u/y) and bare "r/x", "u/y".

#[derive(Clone, Debug, PartialEq)]
pub enum Target {
    /// A subreddit (or several joined with +), with a sort when the address has one.
    Subreddit(String, Option<String>),
    /// A post by id, optionally one comment in it (the thread from there) and the context depth.
    Post { id: String, comment: Option<String>, context: Option<u32> },
    User(String),
    Multi { user: String, name: String },
    Search(String, Option<String>),
    /// A share link (/r/x/s/abc) that only Reddit can resolve: followed to where it points.
    Share(String),
    Inbox,
    Submit(Option<String>),
    /// A picture or video file on Reddit's servers.
    Media(String),
    Home,
}

fn host_ok(h: &str) -> bool {
    let h = h.trim_start_matches("www.");
    matches!(h, "reddit.com" | "old.reddit.com" | "new.reddit.com" | "np.reddit.com" | "m.reddit.com" | "i.reddit.com" | "sh.reddit.com" | "amp.reddit.com" | "redd.it" | "i.redd.it" | "v.redd.it" | "preview.redd.it")
}

/// Is `link` something this app opens?
pub fn parse(link: &str) -> Option<Target> {
    let link = link.trim();
    // Bare r/x, /r/x, u/x.
    if link.starts_with("r/") || link.starts_with("/r/") || link.starts_with("u/") || link.starts_with("/u/") {
        return path_target(&format!("/{}", link.trim_start_matches('/')), "");
    }
    let (rest, scheme_app) = if let Some(r) = link.strip_prefix("reddit://") {
        (format!("https://www.reddit.com/{r}"), true)
    } else if let Some(r) = link.strip_prefix("reddit:") {
        (format!("https://www.reddit.com/{}", r.trim_start_matches('/')), true)
    } else {
        (link.to_string(), false)
    };
    let u = url::Url::parse(&rest).ok()?;
    if !matches!(u.scheme(), "http" | "https") {
        return None;
    }
    let host = u.host_str()?.to_lowercase();
    if !scheme_app && !host_ok(&host) {
        return None;
    }
    let path = u.path().to_string();
    let query = u.query().unwrap_or("").to_string();
    match host.as_str() {
        "i.redd.it" | "preview.redd.it" | "v.redd.it" => {
            // v.redd.it/<id> is a post's video: open the post.
            if host == "v.redd.it" {
                let id = path.trim_matches('/').split('/').next().unwrap_or("");
                return (!id.is_empty()).then(|| Target::Share(format!("https://v.redd.it/{id}")));
            }
            return Some(Target::Media(link.to_string()));
        }
        "redd.it" => {
            let id = path.trim_matches('/');
            return (!id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric())).then(|| Target::Post { id: id.to_lowercase(), comment: None, context: None });
        }
        _ => {}
    }
    path_target(&path, &query)
}

fn path_target(path: &str, query: &str) -> Option<Target> {
    let parts: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
    let q = |k: &str| url::form_urlencoded::parse(query.as_bytes()).find(|(a, _)| a == k).map(|(_, v)| v.to_string());
    let sorts = ["hot", "new", "top", "rising", "controversial", "best"];
    match parts.as_slice() {
        [] => Some(Target::Home),
        [s] if sorts.contains(s) => Some(Target::Home),
        ["comments", id, rest @ ..] | ["r", _, "comments", id, rest @ ..] => {
            let comment = rest.get(1).filter(|c| !c.is_empty()).map(|c| c.to_string());
            Some(Target::Post { id: id.to_string(), comment, context: q("context").and_then(|c| c.parse().ok()) })
        }
        ["r", _, "s", _] => Some(Target::Share(format!("https://www.reddit.com{}", path.trim_end_matches('/')))),
        ["r", sub, "search"] | ["r", sub, "search", ..] => Some(Target::Search(q("q").unwrap_or_default(), Some(sub.to_string()))),
        ["r", sub, "submit"] => Some(Target::Submit(Some(sub.to_string()))),
        ["r", sub, "wiki", ..] | ["r", sub, "about", ..] => Some(Target::Subreddit(sub.to_string(), None)),
        ["r", sub, sort, ..] if sorts.contains(sort) => Some(Target::Subreddit(sub.to_string(), Some(sort.to_string()))),
        ["r", sub, ..] => Some(Target::Subreddit(sub.to_string(), None)),
        ["u" | "user", user, "m", name, ..] => Some(Target::Multi { user: user.to_string(), name: name.to_string() }),
        ["u" | "user", _, "comments", id, rest @ ..] => Some(Target::Post { id: id.to_string(), comment: rest.get(1).map(|c| c.to_string()), context: None }),
        ["u" | "user", user, "s", _] => {
            let _ = user;
            Some(Target::Share(format!("https://www.reddit.com{}", path.trim_end_matches('/'))))
        }
        ["u" | "user", user, ..] => Some(Target::User(user.to_string())),
        ["search", ..] => Some(Target::Search(q("q").unwrap_or_default(), None)),
        ["message", ..] => Some(Target::Inbox),
        ["submit"] => Some(Target::Submit(None)),
        ["gallery", id] | ["video", id] => Some(Target::Post { id: id.to_string(), comment: None, context: None }),
        [id] if id.len() >= 5 && id.len() <= 8 && id.chars().all(|c| c.is_ascii_alphanumeric()) => Some(Target::Post { id: id.to_string(), comment: None, context: None }),
        _ => None,
    }
}

/// Follows a share link (/r/x/s/abc, v.redd.it/<id>) to the address it points to, without
/// downloading the page.
pub async fn resolve(link: &str) -> anyhow::Result<String> {
    let client = reqwest::Client::builder().redirect(reqwest::redirect::Policy::none()).timeout(std::time::Duration::from_secs(15)).build()?;
    let mut cur = link.to_string();
    for _ in 0..5 {
        let r = client.head(&cur).header(reqwest::header::USER_AGENT, super::user_agent()).send().await?;
        let Some(loc) = r.headers().get(reqwest::header::LOCATION).and_then(|v| v.to_str().ok()) else { break };
        cur = url::Url::parse(&cur)?.join(loc)?.to_string();
        if let Some(Target::Post { .. }) = parse(&cur) {
            return Ok(cur);
        }
    }
    Ok(cur)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links() {
        assert_eq!(parse("https://www.reddit.com/r/rust/"), Some(Target::Subreddit("rust".into(), None)));
        assert_eq!(parse("https://old.reddit.com/r/rust/top/?t=week"), Some(Target::Subreddit("rust".into(), Some("top".into()))));
        assert_eq!(parse("https://www.reddit.com/r/rust/comments/abc123/some_title/"), Some(Target::Post { id: "abc123".into(), comment: None, context: None }));
        assert_eq!(parse("https://reddit.com/r/rust/comments/abc123/t/def456/?context=3"), Some(Target::Post { id: "abc123".into(), comment: Some("def456".into()), context: Some(3) }));
        assert_eq!(parse("https://redd.it/abc123"), Some(Target::Post { id: "abc123".into(), comment: None, context: None }));
        assert_eq!(parse("https://www.reddit.com/user/alex/"), Some(Target::User("alex".into())));
        assert_eq!(parse("https://www.reddit.com/u/alex/m/news"), Some(Target::Multi { user: "alex".into(), name: "news".into() }));
        assert_eq!(parse("https://www.reddit.com/r/rust/s/AbCdEf"), Some(Target::Share("https://www.reddit.com/r/rust/s/AbCdEf".into())));
        assert_eq!(parse("https://www.reddit.com/search/?q=gtk"), Some(Target::Search("gtk".into(), None)));
        assert_eq!(parse("reddit://r/linux"), Some(Target::Subreddit("linux".into(), None)));
        assert_eq!(parse("r/linux"), Some(Target::Subreddit("linux".into(), None)));
        assert_eq!(parse("/u/alex"), Some(Target::User("alex".into())));
        assert_eq!(parse("https://i.redd.it/x.jpg"), Some(Target::Media("https://i.redd.it/x.jpg".into())));
        assert_eq!(parse("https://example.com/r/rust"), None);
        assert_eq!(parse("https://www.reddit.com/"), Some(Target::Home));
        assert_eq!(parse("https://www.reddit.com/message/inbox"), Some(Target::Inbox));
    }
}
