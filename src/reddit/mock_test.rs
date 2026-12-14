// SPDX-License-Identifier: GPL-3.0-only
//! The whole API against the local mock (tests/mock/mock_reddit.py): sign-in, token renewal,
//! rate-limit headers, reading and every write call. Never Reddit itself, never a real account.
//!   cargo test -- --ignored mock_flow

use std::process::{Child, Command};

use super::api::{self, Feed, Sort};
use super::auth;
use super::models::{Node, Thing};

struct Mock(Child);
impl Drop for Mock {
    fn drop(&mut self) {
        let _ = self.0.kill();
    }
}

const PORT: u16 = 18766;

fn mock_log() -> Vec<serde_json::Value> {
    let r = std::process::Command::new("curl").args(["-s", &format!("http://127.0.0.1:{PORT}/_log")]).output().expect("curl");
    serde_json::from_slice(&r.stdout).unwrap_or_default()
}

fn logged(path: &str) -> Option<serde_json::Value> {
    mock_log().into_iter().rev().find(|e| e.get("path").and_then(|p| p.as_str()) == Some(path))
}

#[test]
#[ignore]
fn mock_flow() {
    let dir = std::env::temp_dir().join(format!("redctrl-mocktest-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    // SAFETY: set before anything else reads them; this test runs alone (--ignored mock_flow).
    unsafe {
        std::env::set_var("REDCTRL_TEST", "1");
        std::env::set_var("REDCTRL_FAKE_KEYRING", "1");
        std::env::set_var("REDCTRL_API", format!("http://127.0.0.1:{PORT}"));
        std::env::set_var("XDG_CONFIG_HOME", dir.join("config"));
        std::env::set_var("XDG_DATA_HOME", dir.join("data"));
        std::env::set_var("XDG_CACHE_HOME", dir.join("cache"));
    }
    let script = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/mock/mock_reddit.py");
    let _mock = Mock(Command::new("python3").args(["-I", script, &PORT.to_string()]).spawn().expect("python3"));
    std::thread::sleep(std::time::Duration::from_millis(700));
    crate::rt::rt().block_on(async {
        // Not set up: a clear error.
        let e = api::feed(&Feed::Home, &Sort::default(), None).await.unwrap_err();
        assert!(e.downcast_ref::<auth::NotSetUp>().is_some(), "{e}");
        // Application-only reading.
        crate::data::prefs::update_fresh(|p| p.client_id = "testclient1234".into());
        let l = api::feed(&Feed::Home, &Sort::default(), None).await.unwrap();
        assert!(l.items.len() >= 10);
        // Ads never come through.
        assert!(!l.items.iter().any(|t| matches!(t, Thing::Post(p) if p.promoted)));
        assert!(l.after.is_some());
        let l2 = api::feed(&Feed::Home, &Sort::default(), l.after.clone()).await.unwrap();
        assert!(!l2.items.is_empty());
        let (used, left, _) = super::rate_status().expect("rate headers");
        assert!(used >= 2 && left <= 98);
        assert!(super::user_agent().starts_with("linux:com.vknxworks."));
        assert!(!super::user_agent().contains("(by"));
        // Writing needs an account: the mock says 403 to app-only tokens.
        assert!(api::vote("t3_p1", 1).await.is_err());

        // Sign-in through the loopback listener, as a browser would come back.
        let st = auth::new_state();
        let url = auth::authorize_url("testclient1234", &st);
        let (_tx, rx) = tokio::sync::oneshot::channel();
        let waiter = tokio::spawn(auth::wait_for_redirect(rx));
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        let _ = super::http().get(&url).send().await;
        let addr = waiter.await.unwrap().unwrap();
        let code = auth::parse_redirect(&addr, &st).unwrap();
        assert_eq!(code, "goodcode");
        let a = auth::finish("testclient1234".into(), code).await.unwrap();
        assert_eq!(a.username, "alex_test");
        assert!(auth::signed_in());
        assert!(super::user_agent().ends_with("(by /u/alex_test)"));

        // Reading as you.
        let (post, nodes) = api::comments("p1", "confidence", None, None).await.unwrap();
        assert_eq!(post.id, "p1");
        assert!(nodes.len() >= 4);
        let more = nodes.iter().find_map(|n| if let Node::More(m) = n { Some(m.clone()) } else { None }).unwrap();
        let loaded = api::more_children(&post.name, &more.children, "confidence").await.unwrap();
        assert!(loaded.iter().any(|n| matches!(n, Node::Comment(c) if c.replies.len() == 1)));
        assert_eq!(api::subscriptions().await.unwrap().len(), 3);
        assert_eq!(api::multis().await.unwrap()[0].path, "/user/alex_test/m/phones");
        assert_eq!(api::unread().await.unwrap().len(), 2);
        assert!(!api::inbox("inbox", None).await.unwrap().items.is_empty());
        assert_eq!(api::about("gtkdev").await.unwrap().subscribers, 48210);
        assert_eq!(api::rules("gtkdev").await.unwrap().0.len(), 2);
        assert_eq!(api::link_flairs("gtkdev").await.unwrap().len(), 2);
        assert_eq!(api::user("someone").await.unwrap().link_karma, 4321);
        assert!(!api::search("gtk", "sr", "relevance", "all", None, None, false).await.unwrap().items.is_empty());
        assert_eq!(api::blocked().await.unwrap(), vec!["pesky_user".to_string()]);
        let saved = api::feed(&Feed::Saved, &Sort::default(), None).await.unwrap();
        assert!(saved.items.iter().any(|t| matches!(t, Thing::Comment(_))));

        // Every write call reaches the API with the right fields.
        api::vote("t3_p1", 1).await.unwrap();
        assert_eq!(logged("/api/vote").unwrap()["form"]["dir"], "1");
        api::save("t1_c1", true).await.unwrap();
        assert!(logged("/api/save").is_some());
        api::hide("t3_p2", true).await.unwrap();
        let c = api::reply("t3_p1", "Hello <world>").await.unwrap().unwrap();
        assert_eq!(c.body, "Hello <world>");
        assert!(c.body_html.contains("&lt;world>"));
        let v = api::edit("t1_new1", "edited text").await.unwrap();
        assert_eq!(v["body"], "edited text");
        api::delete("t1_new1").await.unwrap();
        api::report("t3_p2", "Not kind", true).await.unwrap();
        assert_eq!(logged("/api/report").unwrap()["form"]["rule_reason"], "Not kind");
        api::subscribe("mountainpics", false).await.unwrap();
        assert_eq!(logged("/api/subscribe").unwrap()["form"]["action"], "unsub");
        api::compose("friendly_user", "Hi", "text").await.unwrap();
        api::mark_read(&["t4_msg1".into()], true).await.unwrap();
        api::mark_all_read().await.unwrap();
        api::block_user("pesky_user").await.unwrap();
        api::unblock_user("pesky_user").await.unwrap();
        assert_eq!(logged("/api/unfriend").unwrap()["form"]["container"], "t2_abc123");
        api::set_account_nsfw(true).await.unwrap();
        api::create_multi("My feed", &["gtkdev".into()]).await.unwrap();
        api::multi_add("/user/alex_test/m/phones", "mountainpics", true).await.unwrap();
        api::delete_multi("/user/alex_test/m/phones").await.unwrap();
        // A picture post through the media upload.
        let url = api::upload_image("pic.png", "image/png", vec![0x89, b'P', b'N', b'G', 1, 2, 3]).await.unwrap();
        assert!(url.ends_with("/img/uploaded.png"));
        assert!(mock_log().iter().any(|e| e.get("has_key") == Some(&serde_json::json!(true))));
        let s = api::Submission { subreddit: "gtkdev".into(), title: "A picture".into(), kind: "image".into(), url: url.clone(), replies: true, ..Default::default() };
        let link = api::submit(&s).await.unwrap().unwrap();
        assert!(link.contains("/comments/p1/"));
        assert_eq!(logged("/api/submit").unwrap()["form"]["kind"], "image");
        // Reddit's form errors come back as errors.
        let bad = api::Submission { subreddit: "gtkdev".into(), kind: "self".into(), ..Default::default() };
        assert!(api::submit(&bad).await.is_err());

        // Token renewal with the refresh token.
        auth::access_token(true).await.unwrap();
        assert!(mock_log().iter().any(|e| e.get("token") == Some(&serde_json::json!("refresh_token"))));
        // Sign out: Reddit is told, the account is gone.
        auth::sign_out().await;
        assert!(!auth::signed_in());
        assert!(mock_log().iter().any(|e| e.get("revoke").is_some()));
    });
    let _ = std::fs::remove_dir_all(&dir);
}
