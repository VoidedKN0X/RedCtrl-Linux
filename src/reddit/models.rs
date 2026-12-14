// SPDX-License-Identifier: GPL-3.0-only
//! What Reddit sends, read from its JSON "things" (t1 comment, t2 account, t3 post, t4 message,
//! t5 subreddit, more). Read by hand with defaults everywhere: Reddit leaves fields out often.

// Some fields are read only by some screens or kept for completeness of what Reddit sends.
#![allow(dead_code)]

use serde_json::Value;

pub fn s(v: &Value, k: &str) -> String {
    v.get(k).and_then(Value::as_str).unwrap_or_default().to_string()
}
fn os(v: &Value, k: &str) -> Option<String> {
    v.get(k).and_then(Value::as_str).filter(|x| !x.is_empty()).map(str::to_string)
}
fn i(v: &Value, k: &str) -> i64 {
    v.get(k).and_then(|x| x.as_i64().or_else(|| x.as_f64().map(|f| f as i64))).unwrap_or(0)
}
fn b(v: &Value, k: &str) -> bool {
    v.get(k).and_then(Value::as_bool).unwrap_or(false)
}
fn f(v: &Value, k: &str) -> f64 {
    v.get(k).and_then(Value::as_f64).unwrap_or(0.0)
}

/// Reddit's addresses in JSON can still carry &amp; (older fields).
pub fn unamp(u: &str) -> String {
    u.replace("&amp;", "&")
}

/// An image Reddit made in several sizes.
#[derive(Clone, Debug, Default)]
pub struct Image {
    pub url: String,
    pub width: i32,
    pub height: i32,
    /// Smaller copies, smallest first (url, width).
    pub sizes: Vec<(String, i32)>,
    /// An animated image as an mp4 (GIFs), when there is one.
    pub mp4: Option<String>,
    pub caption: String,
    pub link: Option<String>,
}

impl Image {
    /// The smallest copy at least `w` wide, else the largest.
    pub fn for_width(&self, w: i32) -> String {
        self.sizes.iter().find(|(_, sw)| *sw >= w).map(|(u, _)| u.clone()).unwrap_or_else(|| if self.url.is_empty() { self.sizes.last().map(|s| s.0.clone()).unwrap_or_default() } else { self.url.clone() })
    }
    pub fn aspect(&self) -> f64 {
        if self.width > 0 && self.height > 0 { self.width as f64 / self.height as f64 } else { 16.0 / 9.0 }
    }
}

/// A video hosted on v.redd.it (sound in the HLS manifest).
#[derive(Clone, Debug, Default)]
pub struct Video {
    pub hls: String,
    pub dash: String,
    pub fallback: String,
    pub width: i32,
    pub height: i32,
    pub duration: i64,
    pub is_gif: bool,
}

#[derive(Clone, Debug, Default)]
pub struct PollOption {
    pub id: String,
    pub text: String,
    pub votes: Option<i64>,
}

#[derive(Clone, Debug, Default)]
pub struct Poll {
    pub options: Vec<PollOption>,
    pub total: i64,
    pub ends_at: i64,
    pub voted: Option<String>,
}

/// What a post shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Kind {
    #[default]
    Text,
    Link,
    Image,
    Gallery,
    Video,
    /// An embedded player of another site (YouTube, …): shown as a link with its picture.
    Embed,
}

#[derive(Clone, Debug, Default)]
pub struct Post {
    pub id: String,
    pub name: String,
    pub title: String,
    pub subreddit: String,
    pub subreddit_icon: Option<String>,
    pub author: String,
    pub author_flair: String,
    pub created: i64,
    pub edited: bool,
    pub score: i64,
    pub upvote_ratio: f64,
    pub num_comments: i64,
    /// true up, false down, None none.
    pub likes: Option<bool>,
    pub saved: bool,
    pub hidden: bool,
    pub nsfw: bool,
    pub spoiler: bool,
    pub stickied: bool,
    pub locked: bool,
    pub archived: bool,
    pub distinguished: String,
    pub flair: String,
    pub flair_bg: String,
    pub domain: String,
    pub url: String,
    pub permalink: String,
    pub selftext: String,
    pub selftext_html: String,
    pub kind: Kind,
    pub preview: Option<Image>,
    pub gallery: Vec<Image>,
    pub video: Option<Video>,
    pub thumbnail: Option<String>,
    pub poll: Option<Poll>,
    pub crosspost: Option<Box<Post>>,
    pub is_self: bool,
    pub promoted: bool,
    pub can_edit: bool,
    pub removed: bool,
}

fn image_from_preview(img: &Value) -> Option<Image> {
    let src = img.get("source")?;
    let mut im = Image { url: unamp(&s(src, "url")), width: i(src, "width") as i32, height: i(src, "height") as i32, ..Default::default() };
    if let Some(res) = img.get("resolutions").and_then(Value::as_array) {
        im.sizes = res.iter().map(|r| (unamp(&s(r, "url")), i(r, "width") as i32)).collect();
    }
    if let Some(mp4) = img.pointer("/variants/mp4/source/url").and_then(Value::as_str) {
        im.mp4 = Some(unamp(mp4));
    }
    (!im.url.is_empty()).then_some(im)
}

fn image_from_metadata(m: &Value) -> Option<Image> {
    if s(m, "status") != "valid" && m.get("status").is_some() {
        return None;
    }
    let src = m.get("s")?;
    let url = os(src, "u").or_else(|| os(src, "gif")).map(|u| unamp(&u)).unwrap_or_default();
    let mut im = Image { url, width: i(src, "x") as i32, height: i(src, "y") as i32, ..Default::default() };
    if let Some(mp4) = os(src, "mp4") {
        im.mp4 = Some(unamp(&mp4));
    }
    if let Some(p) = m.get("p").and_then(Value::as_array) {
        im.sizes = p.iter().map(|r| (unamp(&s(r, "u")), i(r, "x") as i32)).collect();
    }
    (!im.url.is_empty() || im.mp4.is_some()).then_some(im)
}

fn video_from(v: &Value) -> Option<Video> {
    let rv = v.get("reddit_video")?;
    Some(Video {
        hls: unamp(&s(rv, "hls_url")),
        dash: unamp(&s(rv, "dash_url")),
        fallback: unamp(&s(rv, "fallback_url")),
        width: i(rv, "width") as i32,
        height: i(rv, "height") as i32,
        duration: i(rv, "duration"),
        is_gif: b(rv, "is_gif"),
    })
}

fn likes(v: &Value) -> Option<bool> {
    v.get("likes").and_then(Value::as_bool)
}

impl Post {
    pub fn from(d: &Value) -> Post {
        let mut p = Post {
            id: s(d, "id"),
            name: s(d, "name"),
            title: s(d, "title"),
            subreddit: s(d, "subreddit"),
            subreddit_icon: d.pointer("/sr_detail/community_icon").and_then(Value::as_str).or_else(|| d.pointer("/sr_detail/icon_img").and_then(Value::as_str)).filter(|x| !x.is_empty()).map(|u| unamp(u.split('?').next().unwrap_or(u))),
            author: s(d, "author"),
            author_flair: s(d, "author_flair_text"),
            created: i(d, "created_utc"),
            edited: d.get("edited").is_some_and(|e| e.as_f64().is_some()),
            score: i(d, "score"),
            upvote_ratio: f(d, "upvote_ratio"),
            num_comments: i(d, "num_comments"),
            likes: likes(d),
            saved: b(d, "saved"),
            hidden: b(d, "hidden"),
            nsfw: b(d, "over_18"),
            spoiler: b(d, "spoiler"),
            stickied: b(d, "stickied"),
            locked: b(d, "locked"),
            archived: b(d, "archived"),
            distinguished: s(d, "distinguished"),
            flair: s(d, "link_flair_text"),
            flair_bg: s(d, "link_flair_background_color"),
            domain: s(d, "domain"),
            url: unamp(&s(d, "url_overridden_by_dest")).to_string(),
            permalink: s(d, "permalink"),
            selftext: s(d, "selftext"),
            selftext_html: s(d, "selftext_html"),
            is_self: b(d, "is_self"),
            promoted: b(d, "promoted") || b(d, "is_ad") || d.get("promoted_by").is_some_and(|x| !x.is_null()),
            removed: d.get("removed_by_category").is_some_and(|x| !x.is_null()),
            ..Default::default()
        };
        if p.url.is_empty() {
            p.url = unamp(&s(d, "url"));
        }
        p.can_edit = p.is_self;
        if let Some(img) = d.pointer("/preview/images/0") {
            p.preview = image_from_preview(img);
        }
        let th = s(d, "thumbnail");
        if th.starts_with("http") {
            p.thumbnail = Some(unamp(&th));
        }
        // Gallery: the order is gallery_data's, the pictures media_metadata's.
        if b(d, "is_gallery") {
            if let (Some(items), Some(meta)) = (d.pointer("/gallery_data/items").and_then(Value::as_array), d.get("media_metadata")) {
                for it in items {
                    if let Some(mut im) = meta.get(s(it, "media_id")).and_then(image_from_metadata) {
                        im.caption = s(it, "caption");
                        im.link = os(it, "outbound_url");
                        p.gallery.push(im);
                    }
                }
            }
        }
        p.video = d.get("secure_media").and_then(video_from).or_else(|| d.get("media").and_then(video_from)).or_else(|| d.get("preview").and_then(|pv| pv.get("reddit_video_preview")).map(|rv| video_from(&serde_json::json!({"reddit_video": rv}))).flatten());
        let hint = s(d, "post_hint");
        p.kind = if !p.gallery.is_empty() {
            Kind::Gallery
        } else if b(d, "is_video") || hint == "hosted:video" {
            Kind::Video
        } else if hint == "image" || p.domain == "i.redd.it" || [".jpg", ".jpeg", ".png", ".webp", ".gif"].iter().any(|e| p.url.to_lowercase().ends_with(e)) {
            // A GIF as a picture is shown as its mp4 (the video preview).
            if p.video.is_some() && p.url.to_lowercase().ends_with(".gif") { Kind::Video } else { Kind::Image }
        } else if hint == "rich:video" {
            Kind::Embed
        } else if p.is_self || p.domain.starts_with("self.") || (!p.permalink.is_empty() && p.url.contains(&p.permalink)) {
            // Text posts, and polls and others whose link is the post itself.
            Kind::Text
        } else if hint == "link" && p.video.is_some() && p.domain.contains("imgur") {
            Kind::Video
        } else {
            Kind::Link
        };
        if p.kind == Kind::Image && p.preview.is_none() {
            p.preview = Some(Image { url: p.url.clone(), ..Default::default() });
        }
        if let Some(pd) = d.get("poll_data").filter(|x| !x.is_null()) {
            p.poll = Some(Poll {
                options: pd.get("options").and_then(Value::as_array).map(|a| a.iter().map(|o| PollOption { id: s(o, "id"), text: s(o, "text"), votes: o.get("vote_count").and_then(Value::as_i64) }).collect()).unwrap_or_default(),
                total: i(pd, "total_vote_count"),
                ends_at: i(pd, "voting_end_timestamp") / 1000,
                voted: os(pd, "user_selection"),
            });
        }
        if let Some(x) = d.pointer("/crosspost_parent_list/0") {
            p.crosspost = Some(Box::new(Post::from(x)));
        }
        p
    }

    /// reddit.com address of the post.
    pub fn web_url(&self) -> String {
        format!("https://www.reddit.com{}", self.permalink)
    }
    /// The score as shown (Reddit fuzzes it; a fresh vote moves it by one).
    pub fn shown_score(&self, original: Option<bool>) -> i64 {
        let delta = |l: Option<bool>| match l {
            Some(true) => 1,
            Some(false) => -1,
            None => 0,
        };
        self.score - delta(original) + delta(self.likes)
    }
}

/// A comment, with its replies; `more` is "load more" under it.
#[derive(Clone, Debug, Default)]
pub struct Comment {
    pub id: String,
    pub name: String,
    pub parent: String,
    pub link_id: String,
    pub author: String,
    pub author_flair: String,
    pub body: String,
    pub body_html: String,
    pub score: i64,
    pub score_hidden: bool,
    pub created: i64,
    pub edited: bool,
    pub likes: Option<bool>,
    pub saved: bool,
    pub stickied: bool,
    pub locked: bool,
    pub distinguished: String,
    pub is_op: bool,
    pub depth: i32,
    pub collapsed: bool,
    pub replies: Vec<Node>,
    pub permalink: String,
    /// For comments listed on a profile or in saved: the post's title and subreddit.
    pub link_title: String,
    pub subreddit: String,
    /// Pictures put in the comment (media_metadata).
    pub images: Vec<Image>,
}

/// "Load more comments": the ids still to fetch (none with count 0: "continue this thread").
#[derive(Clone, Debug, Default)]
pub struct More {
    pub id: String,
    pub parent: String,
    pub count: i64,
    pub children: Vec<String>,
    pub depth: i32,
}

#[derive(Clone, Debug)]
pub enum Node {
    Comment(Box<Comment>),
    More(More),
}

impl Comment {
    pub fn from(d: &Value) -> Comment {
        let mut c = Comment {
            id: s(d, "id"),
            name: s(d, "name"),
            parent: s(d, "parent_id"),
            link_id: s(d, "link_id"),
            author: s(d, "author"),
            author_flair: s(d, "author_flair_text"),
            body: s(d, "body"),
            body_html: s(d, "body_html"),
            score: i(d, "score"),
            score_hidden: b(d, "score_hidden"),
            created: i(d, "created_utc"),
            edited: d.get("edited").is_some_and(|e| e.as_f64().is_some()),
            likes: likes(d),
            saved: b(d, "saved"),
            stickied: b(d, "stickied"),
            locked: b(d, "locked"),
            distinguished: s(d, "distinguished"),
            is_op: b(d, "is_submitter"),
            depth: i(d, "depth") as i32,
            collapsed: b(d, "collapsed"),
            permalink: s(d, "permalink"),
            link_title: s(d, "link_title"),
            subreddit: s(d, "subreddit"),
            ..Default::default()
        };
        if let Some(meta) = d.get("media_metadata").and_then(Value::as_object) {
            for m in meta.values() {
                if let Some(im) = image_from_metadata(m) {
                    c.images.push(im);
                }
            }
        }
        if let Some(children) = d.pointer("/replies/data/children").and_then(Value::as_array) {
            c.replies = nodes(children);
        }
        c
    }
    pub fn shown_score(&self, original: Option<bool>) -> i64 {
        let delta = |l: Option<bool>| match l {
            Some(true) => 1,
            Some(false) => -1,
            None => 0,
        };
        self.score - delta(original) + delta(self.likes)
    }
    pub fn deleted(&self) -> bool {
        self.author == "[deleted]"
    }
}

/// Comment trees from a listing's children.
pub fn nodes(children: &[Value]) -> Vec<Node> {
    children
        .iter()
        .filter_map(|c| {
            let d = c.get("data")?;
            match c.get("kind").and_then(Value::as_str)? {
                "t1" => Some(Node::Comment(Box::new(Comment::from(d)))),
                "more" => Some(Node::More(More {
                    id: s(d, "id"),
                    parent: s(d, "parent_id"),
                    count: i(d, "count"),
                    children: d.get("children").and_then(Value::as_array).map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect()).unwrap_or_default(),
                    depth: i(d, "depth") as i32,
                })),
                _ => None,
            }
        })
        .collect()
}

/// The flat list /api/morechildren sends, put back into trees by parent ids.
pub fn tree_from_flat(things: &[Value]) -> Vec<Node> {
    let flat = nodes(things);
    let mut roots: Vec<Node> = vec![];
    fn insert(list: &mut Vec<Node>, n: Node) -> Result<(), Node> {
        let parent = match &n {
            Node::Comment(c) => c.parent.clone(),
            Node::More(m) => m.parent.clone(),
        };
        for x in list.iter_mut() {
            if let Node::Comment(c) = x {
                if c.name == parent {
                    c.replies.push(n);
                    return Ok(());
                }
                let mut n2 = n;
                match insert(&mut c.replies, n2) {
                    Ok(()) => return Ok(()),
                    Err(back) => n2 = back,
                }
                return insert_rest(list, n2, parent);
            }
        }
        Err(n)
    }
    fn insert_rest(_list: &mut [Node], n: Node, _parent: String) -> Result<(), Node> {
        Err(n)
    }
    for n in flat {
        // Look through every tree for the parent; not found: a new root.
        let mut pending = Some(n);
        for r in roots.iter_mut() {
            let Some(n) = pending.take() else { break };
            if let Node::Comment(c) = r {
                let parent = match &n {
                    Node::Comment(x) => x.parent.clone(),
                    Node::More(m) => m.parent.clone(),
                };
                if c.name == parent {
                    c.replies.push(n);
                    continue;
                }
                match find_and_insert(&mut c.replies, n) {
                    Ok(()) => {}
                    Err(back) => pending = Some(back),
                }
            } else {
                pending = Some(n);
            }
        }
        if let Some(n) = pending {
            roots.push(n);
        }
    }
    let _ = insert;
    roots
}

fn find_and_insert(list: &mut Vec<Node>, n: Node) -> Result<(), Node> {
    let parent = match &n {
        Node::Comment(c) => c.parent.clone(),
        Node::More(m) => m.parent.clone(),
    };
    let mut n = n;
    for x in list.iter_mut() {
        if let Node::Comment(c) = x {
            if c.name == parent {
                c.replies.push(n);
                return Ok(());
            }
            match find_and_insert(&mut c.replies, n) {
                Ok(()) => return Ok(()),
                Err(back) => n = back,
            }
        }
    }
    Err(n)
}

#[derive(Clone, Debug, Default)]
pub struct Subreddit {
    pub name: String,
    pub fullname: String,
    pub title: String,
    pub description: String,
    pub sidebar_html: String,
    pub subscribers: i64,
    pub active: i64,
    pub icon: Option<String>,
    pub banner: Option<String>,
    pub colour: String,
    pub subscribed: bool,
    pub nsfw: bool,
    pub created: i64,
    pub kind: String,
    pub is_user: bool,
    pub submit_text: String,
    pub allow_images: bool,
    pub allow_text: bool,
    pub allow_links: bool,
    pub allow_polls: bool,
}

fn clean_img(u: Option<String>) -> Option<String> {
    u.filter(|x| x.starts_with("http")).map(|x| unamp(x.split('?').next().unwrap_or(&x)))
}

impl Subreddit {
    pub fn from(d: &Value) -> Subreddit {
        let st = s(d, "submission_type");
        Subreddit {
            name: s(d, "display_name"),
            fullname: s(d, "name"),
            title: s(d, "title"),
            description: s(d, "public_description"),
            sidebar_html: s(d, "description_html"),
            subscribers: i(d, "subscribers"),
            active: d.get("active_user_count").and_then(Value::as_i64).or_else(|| d.get("accounts_active").and_then(Value::as_i64)).unwrap_or(0),
            icon: clean_img(os(d, "community_icon")).or_else(|| clean_img(os(d, "icon_img"))),
            banner: clean_img(os(d, "banner_background_image")).or_else(|| clean_img(os(d, "banner_img"))).or_else(|| clean_img(os(d, "mobile_banner_image"))),
            colour: os(d, "primary_color").or_else(|| os(d, "key_color")).unwrap_or_default(),
            subscribed: b(d, "user_is_subscriber"),
            nsfw: b(d, "over18"),
            created: i(d, "created_utc"),
            kind: s(d, "subreddit_type"),
            is_user: s(d, "subreddit_type") == "user",
            submit_text: s(d, "submit_text"),
            allow_images: b(d, "allow_images") || d.get("allow_images").is_none(),
            allow_text: st != "link",
            allow_links: st != "self",
            allow_polls: b(d, "allow_polls"),
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Rule {
    pub name: String,
    pub description: String,
    pub reason: String,
    pub kind: String,
}

pub fn rules(v: &Value) -> (Vec<Rule>, Vec<String>) {
    let list = v.get("rules").and_then(Value::as_array).map(|a| a.iter().map(|r| Rule { name: s(r, "short_name"), description: s(r, "description"), reason: os(r, "violation_reason").unwrap_or_else(|| s(r, "short_name")), kind: s(r, "kind") }).collect()).unwrap_or_default();
    let site = v.get("site_rules").and_then(Value::as_array).map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect()).unwrap_or_default();
    (list, site)
}

#[derive(Clone, Debug, Default)]
pub struct Flair {
    pub id: String,
    pub text: String,
    pub bg: String,
    pub editable: bool,
}

pub fn flairs(v: &Value) -> Vec<Flair> {
    v.as_array().map(|a| a.iter().map(|f| Flair { id: s(f, "id"), text: s(f, "text"), bg: s(f, "background_color"), editable: b(f, "text_editable") }).collect()).unwrap_or_default()
}

#[derive(Clone, Debug, Default)]
pub struct User {
    pub name: String,
    pub fullname: String,
    pub icon: Option<String>,
    pub banner: Option<String>,
    pub link_karma: i64,
    pub comment_karma: i64,
    pub created: i64,
    pub description: String,
    pub nsfw: bool,
    pub is_blocked: bool,
    pub suspended: bool,
}

impl User {
    pub fn from(d: &Value) -> User {
        User {
            name: s(d, "name"),
            fullname: s(d, "name").is_empty().then(String::new).unwrap_or_else(|| format!("t2_{}", s(d, "id"))),
            icon: clean_img(os(d, "icon_img")).or_else(|| d.pointer("/subreddit/icon_img").and_then(Value::as_str).map(str::to_string).and_then(|u| clean_img(Some(u)))),
            banner: d.pointer("/subreddit/banner_img").and_then(Value::as_str).map(str::to_string).and_then(|u| clean_img(Some(u))),
            link_karma: i(d, "link_karma"),
            comment_karma: i(d, "comment_karma"),
            created: i(d, "created_utc"),
            description: d.pointer("/subreddit/public_description").and_then(Value::as_str).unwrap_or_default().to_string(),
            nsfw: d.pointer("/subreddit/over_18").and_then(Value::as_bool).unwrap_or(false),
            is_blocked: b(d, "is_blocked"),
            suspended: b(d, "is_suspended"),
        }
    }
}

/// An inbox item: a private message (t4) or a reply/mention (t1 in the inbox).
#[derive(Clone, Debug, Default)]
pub struct Message {
    pub id: String,
    pub name: String,
    pub author: String,
    pub dest: String,
    pub subject: String,
    pub body: String,
    pub body_html: String,
    pub created: i64,
    pub unread: bool,
    pub was_comment: bool,
    pub context: String,
    pub link_title: String,
    pub subreddit: String,
    /// "comment_reply", "post_reply", "username_mention" or "" for private messages.
    pub kind: String,
    pub likes: Option<bool>,
    pub score: i64,
    pub replies: Vec<Message>,
}

impl Message {
    pub fn from(d: &Value) -> Message {
        let subject = s(d, "subject");
        let was_comment = b(d, "was_comment");
        let kind = if !was_comment {
            String::new()
        } else if subject == "username mention" || s(d, "type") == "username_mention" {
            "username_mention".into()
        } else if subject == "post reply" || s(d, "type") == "post_reply" {
            "post_reply".into()
        } else {
            "comment_reply".into()
        };
        Message {
            id: s(d, "id"),
            name: s(d, "name"),
            author: os(d, "author").unwrap_or_else(|| s(d, "subreddit")),
            dest: s(d, "dest"),
            subject,
            body: s(d, "body"),
            body_html: s(d, "body_html"),
            created: i(d, "created_utc"),
            unread: b(d, "new"),
            was_comment,
            context: s(d, "context"),
            link_title: s(d, "link_title"),
            subreddit: s(d, "subreddit"),
            kind,
            likes: likes(d),
            score: i(d, "score"),
            replies: d.pointer("/replies/data/children").and_then(Value::as_array).map(|a| a.iter().filter_map(|c| c.get("data").map(Message::from)).collect()).unwrap_or_default(),
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Multi {
    pub name: String,
    pub display_name: String,
    pub path: String,
    pub subreddits: Vec<String>,
    pub icon: Option<String>,
    pub owner: String,
    pub visibility: String,
    pub description: String,
}

impl Multi {
    pub fn from(d: &Value) -> Multi {
        Multi {
            name: s(d, "name"),
            display_name: os(d, "display_name").unwrap_or_else(|| s(d, "name")),
            path: s(d, "path").trim_end_matches('/').to_string(),
            subreddits: d.get("subreddits").and_then(Value::as_array).map(|a| a.iter().map(|x| s(x, "name")).collect()).unwrap_or_default(),
            icon: clean_img(os(d, "icon_url")),
            owner: s(d, "owner"),
            visibility: s(d, "visibility"),
            description: s(d, "description_md"),
        }
    }
}

/// One item of a mixed listing (profiles, saved, search).
#[derive(Clone, Debug)]
pub enum Thing {
    Post(Box<Post>),
    Comment(Box<Comment>),
    Subreddit(Box<Subreddit>),
    User(Box<User>),
    Message(Box<Message>),
}

/// A page of a listing and the cursor for the next one.
#[derive(Clone, Debug, Default)]
pub struct Listing {
    pub items: Vec<Thing>,
    pub after: Option<String>,
}

pub fn listing(v: &Value) -> Listing {
    let data = v.get("data").unwrap_or(v);
    let items = data
        .get("children")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|c| {
                    let d = c.get("data")?;
                    Some(match c.get("kind").and_then(Value::as_str)? {
                        "t3" => Thing::Post(Box::new(Post::from(d))),
                        "t1" => Thing::Comment(Box::new(Comment::from(d))),
                        "t5" => Thing::Subreddit(Box::new(Subreddit::from(d))),
                        "t2" => Thing::User(Box::new(User::from(d))),
                        "t4" => Thing::Message(Box::new(Message::from(d))),
                        _ => return None,
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    Listing { items, after: data.get("after").and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn post_kinds() {
        let img = Post::from(&json!({"id":"a","name":"t3_a","title":"T","url":"https://i.redd.it/x.jpg","domain":"i.redd.it","post_hint":"image","preview":{"images":[{"source":{"url":"https://preview.redd.it/x.jpg?a=1&amp;b=2","width":1000,"height":500},"resolutions":[{"url":"https://p/108","width":108},{"url":"https://p/640","width":640}]}]}}));
        assert_eq!(img.kind, Kind::Image);
        let pv = img.preview.unwrap();
        assert_eq!(pv.url, "https://preview.redd.it/x.jpg?a=1&b=2");
        assert_eq!(pv.for_width(300), "https://p/640");
        assert_eq!(pv.for_width(2000), pv.url);
        let vid = Post::from(&json!({"id":"b","is_video":true,"secure_media":{"reddit_video":{"hls_url":"https://v.redd.it/x/HLSPlaylist.m3u8","width":720,"height":1280,"duration":12}}}));
        assert_eq!(vid.kind, Kind::Video);
        assert_eq!(vid.video.unwrap().hls, "https://v.redd.it/x/HLSPlaylist.m3u8");
        let gal = Post::from(&json!({"id":"c","is_gallery":true,"gallery_data":{"items":[{"media_id":"m2","caption":"two"},{"media_id":"m1"}]},"media_metadata":{"m1":{"status":"valid","s":{"u":"https://i/1","x":10,"y":10}},"m2":{"status":"valid","s":{"u":"https://i/2","x":10,"y":20},"p":[{"u":"https://i/2s","x":5,"y":10}]}}}));
        assert_eq!(gal.kind, Kind::Gallery);
        assert_eq!(gal.gallery[0].url, "https://i/2");
        assert_eq!(gal.gallery[0].caption, "two");
        let txt = Post::from(&json!({"id":"d","is_self":true,"selftext":"hi","likes":true,"score":10}));
        assert_eq!(txt.kind, Kind::Text);
        assert_eq!(txt.likes, Some(true));
        assert_eq!(txt.shown_score(Some(true)), 10);
        let ad = Post::from(&json!({"id":"e","promoted":true}));
        assert!(ad.promoted);
        let poll = Post::from(&json!({"id":"f","is_self":true,"poll_data":{"options":[{"id":"1","text":"Yes","vote_count":3},{"id":"2","text":"No"}],"total_vote_count":3,"voting_end_timestamp":1700000000000u64}}));
        let pl = poll.poll.unwrap();
        assert_eq!(pl.options.len(), 2);
        assert_eq!(pl.options[0].votes, Some(3));
        assert_eq!(pl.ends_at, 1700000000);
        let own = Post::from(&json!({"id":"i","domain":"self.x","url":"https://www.reddit.com/r/x/comments/i/t/","permalink":"/r/x/comments/i/t/"}));
        assert_eq!(own.kind, Kind::Text);
        let xp = Post::from(&json!({"id":"g","crosspost_parent_list":[{"id":"h","title":"orig","subreddit":"pics"}]}));
        assert_eq!(xp.crosspost.unwrap().subreddit, "pics");
    }

    #[test]
    fn comment_tree() {
        let v = json!([
            {"kind":"t1","data":{"id":"c1","name":"t1_c1","parent_id":"t3_p","body":"top","replies":{"kind":"Listing","data":{"children":[
                {"kind":"t1","data":{"id":"c2","name":"t1_c2","parent_id":"t1_c1","body":"reply","replies":""}},
                {"kind":"more","data":{"id":"m","parent_id":"t1_c1","count":5,"children":["x","y"]}}
            ]}}}}
        ]);
        let n = nodes(v.as_array().unwrap());
        let Node::Comment(c) = &n[0] else { panic!() };
        assert_eq!(c.replies.len(), 2);
        assert!(matches!(&c.replies[1], Node::More(m) if m.children.len() == 2 && m.count == 5));
    }

    #[test]
    fn flat_to_tree() {
        let flat = json!([
            {"kind":"t1","data":{"id":"a","name":"t1_a","parent_id":"t1_root"}},
            {"kind":"t1","data":{"id":"b","name":"t1_b","parent_id":"t1_a"}},
            {"kind":"t1","data":{"id":"c","name":"t1_c","parent_id":"t1_b"}},
            {"kind":"t1","data":{"id":"d","name":"t1_d","parent_id":"t1_root"}},
            {"kind":"more","data":{"id":"e","parent_id":"t1_c","count":1,"children":["z"]}}
        ]);
        let t = tree_from_flat(flat.as_array().unwrap());
        assert_eq!(t.len(), 2);
        let Node::Comment(a) = &t[0] else { panic!() };
        let Node::Comment(b) = &a.replies[0] else { panic!() };
        let Node::Comment(c) = &b.replies[0] else { panic!() };
        assert!(matches!(&c.replies[0], Node::More(_)));
    }

    #[test]
    fn listing_mixed() {
        let l = listing(&json!({"kind":"Listing","data":{"after":"t3_x","children":[{"kind":"t3","data":{"id":"1"}},{"kind":"t1","data":{"id":"2"}},{"kind":"t5","data":{"display_name":"rust"}},{"kind":"t2","data":{"name":"alex","id":"9"}}]}}));
        assert_eq!(l.items.len(), 4);
        assert_eq!(l.after.as_deref(), Some("t3_x"));
        assert!(matches!(&l.items[3], Thing::User(u) if u.fullname == "t2_9"));
    }

    #[test]
    fn messages() {
        let m = Message::from(&json!({"id":"1","name":"t1_1","was_comment":true,"subject":"username mention","new":true,"author":"alex","body":"hi"}));
        assert_eq!(m.kind, "username_mention");
        assert!(m.unread);
        let pm = Message::from(&json!({"id":"2","name":"t4_2","was_comment":false,"subject":"Hello"}));
        assert_eq!(pm.kind, "");
    }
}
