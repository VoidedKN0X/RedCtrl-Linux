// SPDX-License-Identifier: GPL-3.0-only
//! Settings: appearance, privacy and security (the app lock, history), feeds and filters,
//! content (NSFW, spoilers, blocked people), the data saver and videos, notifications, links,
//! the Reddit connection and backups.

use adw::prelude::*;

use crate::data::{defaults, history, lock, prefs};
use crate::i18n::{f, p, t};
use crate::rt;
use crate::ui::lock::Request;
use crate::ui::widgets::{self, Group};
use crate::ui::window::Window;

pub fn lock_timeouts() -> Vec<(String, String)> {
    vec![
        ("IMMEDIATELY".into(), t("As soon as you leave the app").into()),
        ("MINUTE_1".into(), t("After 1 minute away").into()),
        ("MINUTES_5".into(), t("After 5 minutes away").into()),
        ("MINUTES_15".into(), t("After 15 minutes away").into()),
        ("HOUR_1".into(), t("After 1 hour away").into()),
        ("RESTART".into(), t("Only when the app restarts").into()),
    ]
}

pub fn open(win: &Window) {
    let body = widgets::column();
    let (page, _) = widgets::page(t("Settings"), &widgets::scroll(&body));
    page.set_tag(Some("settings"));
    fill(win, &body);
    let (w, b) = (win.clone(), body.clone());
    let first = std::cell::Cell::new(true);
    page.connect_showing(move |_| {
        if !first.replace(false) {
            fill(&w, &b);
        }
    });
    win.push(&page);
    if crate::env("PAGE").is_some_and(|p| p.ends_with("settings:end")) {
        let sc = page.child().and_then(|c| c.last_child()).and_downcast::<gtk::ScrolledWindow>();
        gtk::glib::timeout_add_local_once(std::time::Duration::from_millis(600), move || {
            if let Some(sc) = sc {
                let a = sc.vadjustment();
                a.set_value(a.upper());
            }
        });
    }
}

fn update(f: impl FnOnce(&mut prefs::Prefs)) {
    prefs::update(f);
}

fn fill(win: &Window, body: &gtk::Box) {
    while let Some(c) = body.first_child() {
        body.remove(&c);
    }
    let s = prefs::load();

    // Appearance.
    let g = Group::new(Some(t("Appearance")));
    let themes = vec![("system".to_string(), t("Follow system").to_string()), ("light".into(), t("Light").into()), ("dark".into(), t("Dark").into()), ("black".into(), t("Pure black").into())];
    g.add(&widgets::choice_row(win, t("Theme"), Some("preferences-desktop-appearance-symbolic"), themes, s.theme.clone(), |v| {
        update(|p| p.theme = v.clone());
        crate::theme::apply(&v);
    }));
    g.add(&widgets::switch_row(t("Colour from wallpaper"), Some(t("Use your wallpaper's colour as the accent instead of this app's own")), Some("preferences-color-symbolic"), s.wallpaper_colour, |on| {
        let p = prefs::update(|p| p.wallpaper_colour = on);
        crate::theme::set_options(p.wallpaper_colour, p.reduce_transparency);
    }));
    g.add(&widgets::switch_row(t("Reduce transparency"), Some(t("Solid panels instead of glass, nothing blurred")), Some("view-reveal-symbolic"), s.reduce_transparency, |on| {
        let p = prefs::update(|p| p.reduce_transparency = on);
        crate::theme::set_options(p.wallpaper_colour, p.reduce_transparency);
    }));
    let layouts = vec![("card".to_string(), t("Cards with big pictures").to_string()), ("compact".into(), t("Compact, small pictures").into())];
    g.add(&widgets::choice_row(win, t("Post layout"), Some("view-list-symbolic"), layouts, s.layout.clone(), |v| {
        update(|p| p.layout = v);
        crate::ui::feed::reload_home();
    }));
    g.add(&widgets::switch_row(t("Dim posts you opened"), None, Some("mail-read-symbolic"), s.dim_read, |v| update(|p| p.dim_read = v)));
    body.append(&g.root);

    body.append(&privacy_group(win, &s).root);

    // Feeds.
    let g = Group::new(Some(t("Feeds")));
    let starts = vec![("home".to_string(), t("Home").to_string()), ("popular".into(), t("Popular").into()), ("all".into(), t("All").into())];
    g.add(&widgets::choice_row(win, t("Start with"), Some("go-home-symbolic"), starts, s.start_feed.clone(), |v| update(|p| p.start_feed = v)));
    let sorts: Vec<(String, String)> = crate::reddit::api::SORTS.iter().map(|x| (x.to_string(), crate::ui::feed::sort_name(x).to_string())).collect();
    g.add(&widgets::choice_row(win, t("Sort posts by"), Some("view-sort-descending-symbolic"), sorts, s.sort.clone(), |v| update(|p| p.sort = v)));
    let csorts: Vec<(String, String)> = crate::reddit::api::COMMENT_SORTS.iter().map(|x| (x.to_string(), crate::ui::feed::sort_name(x).to_string())).collect();
    g.add(&widgets::choice_row(win, t("Sort comments by"), Some("app-comment-symbolic"), csorts, s.comment_sort.clone(), |v| update(|p| p.comment_sort = v)));
    let w = win.clone();
    let n = s.filtered_subs.len() + s.filtered_words.len();
    g.add(&widgets::nav_row(t("Filters"), Some(&p("{n} filter", "{n} filters", n as i64, &[])), Some("funnel-symbolic"), move || open_filters(&w)));
    body.append(&g.root);

    // Content.
    let g = Group::new(Some(t("Content"))).with_footer(t("Reddit decides what an account sees too: to see NSFW posts in your feeds while signed in, \"Show mature content\" must also be on for your account (the switch below sets it)."));
    let w = win.clone();
    g.add(&widgets::switch_row(t("Show NSFW content"), Some(t("Posts and communities marked 18+")), Some("app-nsfw-symbolic"), s.show_nsfw, move |v| {
        update(|p| p.show_nsfw = v);
        crate::ui::feed::reload_home();
        if crate::reddit::auth::signed_in() {
            crate::ui::menus::act(&w, "", async move { crate::reddit::api::set_account_nsfw(v).await }, || {});
        }
    }));
    g.add(&widgets::switch_row(t("Blur NSFW pictures"), Some(t("Tap one to see it")), Some("view-conceal-symbolic"), s.blur_nsfw, |v| update(|p| p.blur_nsfw = v)));
    g.add(&widgets::switch_row(t("Cover spoilers"), Some(t("Pictures and text of posts marked as spoilers")), Some("view-conceal-symbolic"), s.blur_spoilers, |v| update(|p| p.blur_spoilers = v)));
    let w = win.clone();
    g.add(&widgets::nav_row(t("Blocked people"), None, Some("action-unavailable-symbolic"), move || open_blocked(&w)));
    body.append(&g.root);

    // Data saver and videos.
    let g = Group::new(Some(t("Data saver and videos"))).with_footer(t("Saving data: smaller pictures and videos at about 480p. Videos never start by themselves."));
    let modes = vec![("mobile".to_string(), t("On mobile data").to_string()), ("always".into(), t("Always").into()), ("off".into(), t("Off").into())];
    g.add(&widgets::choice_row(win, t("Data saver"), Some("network-cellular-symbolic"), modes, s.data_saver.clone(), |v| update(|p| p.data_saver = v)));
    g.add(&widgets::switch_row(t("Start videos muted"), None, Some("audio-volume-muted-symbolic"), s.mute_videos, |v| update(|p| p.mute_videos = v)));
    g.add(&widgets::switch_row(t("Loop videos"), None, Some("media-playlist-repeat-symbolic"), s.loop_videos, |v| update(|p| p.loop_videos = v)));
    body.append(&g.root);

    body.append(&notifications_group(win, &s).root);
    body.append(&links_group(win).root);
    body.append(&connection_group(win).root);
    body.append(&crate::ui::backup::group(win));
}

fn notifications_group(win: &Window, s: &prefs::Prefs) -> Group {
    let ntfy = crate::ntfyctrl::in_use();
    let foot = if ntfy {
        t("NtfyCtrl keeps the time: it wakes the app briefly for each check, nothing stays running.")
    } else {
        t("The app starts at login without a window and checks on a timer (one small request per check). With NtfyCtrl installed, NtfyCtrl does this instead.")
    };
    let g = Group::new(Some(t("Notifications"))).with_footer(foot);
    g.add(&widgets::switch_row(t("Run in the background"), Some(t("Checks your inbox while the app is closed. Off: no notifications until you open it again")), Some("preferences-system-time-symbolic"), s.run_in_background, |v| {
        update(|p| p.run_in_background = v);
        crate::data::notifier::apply();
    }));
    let signed = crate::reddit::auth::signed_in();
    let r = widgets::switch_row(t("Inbox notifications"), Some(if signed { t("New messages, replies and mentions") } else { t("Sign in first") }), Some("preferences-system-notifications-symbolic"), s.notify_inbox, |v| {
        update(|p| p.notify_inbox = v);
        crate::data::notifier::apply();
    });
    r.set_sensitive(signed);
    g.add(&r);
    let every: Vec<(u32, String)> = [15u32, 30, 60, 180].iter().map(|m| (*m, if *m < 60 { p("Every {n} minute", "Every {n} minutes", *m as i64, &[]) } else { p("Every {n} hour", "Every {n} hours", (*m / 60) as i64, &[]) })).collect();
    g.add(&widgets::choice_row(win, t("Check"), Some("preferences-system-time-symbolic"), every, s.check_minutes, |v| {
        update(|p| p.check_minutes = v);
        crate::data::notifier::apply();
    }));
    let w = win.clone();
    let cn = widgets::button_row(t("Check now"), None, Some("view-refresh-symbolic"), move || {
        let w2 = w.clone();
        crate::data::notifier::check(move || w2.toast(t("Checked")));
    });
    cn.set_sensitive(signed);
    g.add(&cn);
    g
}

/// Reddit links: the default app for reddit: links, and optionally all web links.
fn links_group(win: &Window) -> Group {
    let g = Group::new(Some(t("Links"))).with_footer(&f("Linux has one app for all web links, not one per site. With \"Web links too\", {app} gets every web link, opens reddit.com and redd.it ones itself and passes all others straight on to your browser.", &[("app", &crate::APP_NAME)]));
    let is = defaults::is_default();
    let w = win.clone();
    let r = widgets::button_row(
        if is { t("Opens Reddit links") } else { t("Use as default for Reddit links") },
        Some(t("reddit: links from other apps and web pages")),
        Some("insert-link-symbolic"),
        move || {
            if defaults::make_default() {
                w.toast(t("Reddit links open here now"));
            } else {
                w.toast(t("Couldn't change the default app"));
            }
        },
    );
    if is {
        r.add_suffix(&gtk::Image::from_icon_name("object-select-symbolic"));
    }
    g.add(&r);
    let w = win.clone();
    g.add(&widgets::switch_row(t("Web links too"), Some(t("reddit.com and redd.it links open here; every other link goes to your browser")), Some("web-browser-symbolic"), defaults::takes_web_links(), move |on| {
        if !defaults::set_web_links(on) {
            w.toast(t("Couldn't change the default app"));
        }
    }));
    let w = win.clone();
    g.add(&widgets::button_row(t("Open a link from the clipboard"), None, Some("edit-paste-symbolic"), move || crate::ui::open_target(&w, "clipboard")));
    g
}

fn connection_group(win: &Window) -> Group {
    let rate = match crate::reddit::rate_status() {
        Some((used, left, reset)) => f("{a0} requests used, {a1} left in this window (resets in {a2} s)", &[("a0", &used), ("a1", &left), ("a2", &reset)]),
        None => t("No requests yet").to_string(),
    };
    let g = Group::new(Some(t("Reddit connection"))).with_footer(&f("Reddit's limits for your app id: {a0}. The app waits when they run out instead of going over.", &[("a0", &rate)]));
    let w = win.clone();
    let cid = crate::reddit::auth::client_id();
    g.add(&widgets::nav_row(t("Your Reddit app"), Some(if cid.is_empty() { t("Not set up") } else { &cid }), Some("dialog-password-symbolic"), move || w.push(&crate::ui::setup::page(&w))));
    let w = win.clone();
    g.add(&widgets::button_row(t("Clear the picture cache"), None, Some("edit-clear-all-symbolic"), move || {
        crate::ui::images::clear_cache();
        w.toast(t("Done"));
    }));
    g.add(&widgets::switch_row(t("Save playback diagnostics"), Some(t("Keeps a small technical log of video playback on this phone, for bug reports")), Some("document-properties-symbolic"), prefs::load().playback_diagnostics, |on| {
        update(|p| p.playback_diagnostics = on);
        if !on {
            crate::player::diag::clear();
        }
    }));
    let w = win.clone();
    g.add(&widgets::button_row(t("Copy the playback log"), Some(t("Technical facts only (codecs, decoder, what the watchdog did), no titles or addresses")), Some("edit-copy-symbolic"), move || {
        let text = std::fs::read_to_string(crate::player::diag::path()).unwrap_or_default();
        if text.is_empty() {
            w.toast(t("The log is empty"));
        } else {
            widgets::copy(&w, &text);
        }
    }));
    g
}

/// Privacy and security: the shared Ctrl series app lock, and the history.
fn privacy_group(win: &Window, s: &prefs::Prefs) -> Group {
    let lock_on = lock::enabled();
    let g = Group::new(Some(t("Privacy and security")));
    let w = win.clone();
    g.add(&widgets::switch_row(
        t("App lock"),
        Some(t("Ask for an app PIN (and optionally your fingerprint) when opening the app. Nothing shows while it's locked.")),
        Some("system-lock-screen-symbolic"),
        lock_on,
        move |on| {
            if on == lock::enabled() {
                return;
            }
            let w2 = w.clone();
            crate::ui::lock::pin_request(&w, if on { Request::Enable } else { Request::Disable }, move || w2.toast(t("Saved")));
        },
    ));
    if lock_on {
        let w = win.clone();
        g.add(&widgets::nav_row(t("Change app PIN"), Some(&f("At least {a0} digits, separate from your phone's PIN", &[("a0", &lock::PIN_MIN)])), Some("dialog-password-symbolic"), move || {
            let w2 = w.clone();
            crate::ui::lock::pin_request(&w, Request::Change, move || w2.toast(t("Saved")));
        }));
        let fp = widgets::switch_row(
            t("Unlock with fingerprint"),
            Some(t("Only strong biometrics such as your fingerprint, checked by the phone's secure hardware. The PIN is still needed after a restart and every 72 hours.")),
            Some("auth-fingerprint-symbolic"),
            lock::biometric_enabled(),
            |_| {},
        );
        let w = win.clone();
        let fp2 = fp.clone();
        fp.connect_active_notify(move |r| {
            if r.is_active() == lock::biometric_enabled() {
                return;
            }
            if !r.is_active() {
                lock::disable_biometric();
                return;
            }
            let (w, fp2) = (w.clone(), fp2.clone());
            rt::spawn_local(async move {
                let fingers = crate::ui::lock::fingers().await;
                if fingers.as_deref().is_none_or(str::is_empty) {
                    w.toast(t("Set up a fingerprint on this phone first"));
                    fp2.set_active(false);
                    return;
                }
                w.toast(t("Confirm your fingerprint"));
                if crate::ui::lock::verify_fingerprint().await && lock::enable_biometric(&fingers.unwrap_or_default()) {
                    w.toast(t("Saved"));
                } else {
                    w.toast(t("Couldn't set up fingerprint unlock"));
                    fp2.set_active(false);
                }
            });
        });
        g.add(&fp);
        g.add(&widgets::choice_row(win, t("Lock again"), Some("preferences-system-time-symbolic"), lock_timeouts(), s.lock_timeout.clone(), |v| update(|p| p.lock_timeout = v)));
    }
    g.add(&widgets::switch_row(t("History"), Some(t("Remember the posts you open, on this phone only")), Some("document-open-recent-symbolic"), s.history_enabled, |v| update(|p| p.history_enabled = v)));
    g.add(&widgets::switch_row(t("Search history"), None, Some("system-search-symbolic"), s.search_history, |v| update(|p| p.search_history = v)));
    let w = win.clone();
    g.add(&widgets::button_row(t("Clear history"), None, Some("edit-clear-all-symbolic"), move || {
        let w2 = w.clone();
        widgets::confirm(&w, t("Clear history?"), Some(t("Removes every post from the history on this phone.")), t("Clear"), true, move || {
            history::clear_posts();
            w2.toast(t("Done"));
        });
    }));
    let w = win.clone();
    g.add(&widgets::button_row(t("Clear search history"), None, Some("edit-clear-symbolic"), move || {
        history::clear_searches();
        w.toast(t("Done"));
    }));
    g
}

/// Filters: communities left out of Popular and All, and words that hide a post by its title.
pub fn open_filters(win: &Window) {
    let body = widgets::column();
    let (page, _) = widgets::page(t("Filters"), &widgets::scroll(&body));
    // The list draws itself again after each change (through a weak handle to itself).
    let holder: std::rc::Rc<std::cell::RefCell<Option<std::rc::Rc<dyn Fn()>>>> = Default::default();
    let me = std::rc::Rc::downgrade(&holder);
    let fill: std::rc::Rc<dyn Fn()> = {
        let (w, body) = (win.clone(), body.clone());
        std::rc::Rc::new(move || {
            let again = {
                let me = me.clone();
                move || {
                    if let Some(f) = me.upgrade().and_then(|h| h.borrow().clone()) {
                        f();
                    }
                }
            };
            let again = std::rc::Rc::new(again);
            while let Some(c) = body.first_child() {
                body.remove(&c);
            }
            let s = prefs::load();
            for (title, footer, items, words) in [
                (t("Communities"), t("Not shown in Popular, All and search. Their own pages still open."), s.filtered_subs.clone(), false),
                (t("Words"), t("Posts with one of these in the title are hidden everywhere."), s.filtered_words.clone(), true),
            ] {
                let g = Group::new(Some(title)).with_footer(footer);
                for it in &items {
                    let r = widgets::row(&if words { it.clone() } else { format!("r/{it}") }, None, None);
                    let del = gtk::Button::builder().icon_name("user-trash-symbolic").css_classes(["flat", "circular"]).valign(gtk::Align::Center).tooltip_text(t("Remove")).build();
                    let (it2, again2) = (it.clone(), again.clone());
                    del.connect_clicked(move |_| {
                        prefs::update(|p| {
                            if words {
                                p.filtered_words.retain(|x| *x != it2);
                            } else {
                                p.filtered_subs.retain(|x| *x != it2);
                            }
                        });
                        again2();
                    });
                    r.add_suffix(&del);
                    g.add(&r);
                }
                let (w2, again2) = (w.clone(), again.clone());
                g.add(&widgets::button_row(if words { t("Add a word") } else { t("Add a community") }, None, Some("list-add-symbolic"), move || {
                    let again3 = again2.clone();
                    widgets::prompt(&w2, if words { t("Add a word") } else { t("Add a community") }, None, "", if words { t("Word") } else { t("Community name") }, t("Add"), gtk::InputPurpose::FreeForm, move |v| {
                        let v = v.trim().trim_start_matches("r/").to_lowercase();
                        if v.is_empty() {
                            return;
                        }
                        prefs::update(|p| {
                            let list = if words { &mut p.filtered_words } else { &mut p.filtered_subs };
                            if !list.contains(&v) {
                                list.push(v.clone());
                            }
                        });
                        again3();
                    });
                }));
                body.append(&g.root);
            }
        })
    };
    holder.replace(Some(fill.clone()));
    fill();
    page.connect_hidden(move |_| {
        let _ = &holder;
        crate::ui::feed::reload_home();
    });
    page.set_tag(Some("filters"));
    win.push(&page);
}

/// People you blocked, with Unblock.
pub fn open_blocked(win: &Window) {
    if crate::ui::postcard::need_account(win) {
        return;
    }
    let w = win.clone();
    let loader = widgets::Loader::new(crate::reddit::api::blocked, move |names: Vec<String>| {
        let body = widgets::column();
        let g = Group::new(None).with_footer(t("Blocked people can't message you, and you don't see their posts and comments."));
        if names.is_empty() {
            g.add(&widgets::row(t("You haven't blocked anyone"), None, None));
        }
        for n in names {
            let r = widgets::row(&format!("u/{n}"), None, Some("avatar-default-symbolic"));
            let b = gtk::Button::builder().label(t("Unblock")).css_classes(["flat"]).valign(gtk::Align::Center).build();
            let (w2, n2, rr) = (w.clone(), n.clone(), r.clone());
            b.connect_clicked(move |_| {
                let (n3, rr2) = (n2.clone(), rr.clone());
                crate::ui::menus::act(&w2, t("Unblocked"), async move { crate::reddit::api::unblock_user(&n3).await }, move || rr2.set_visible(false));
            });
            r.add_suffix(&b);
            g.add(&r);
        }
        body.append(&g.root);
        widgets::scroll(&body).upcast()
    });
    let (page, _) = widgets::page(t("Blocked people"), &loader.stack);
    page.set_tag(Some("blocked"));
    win.push(&page);
}
