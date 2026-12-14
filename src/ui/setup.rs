// SPDX-License-Identifier: GPL-3.0-only
//! First run and signing in. Reddit only lets apps in with an app id of their own, so you make a
//! free one (a few taps on reddit.com/prefs/apps) and paste its client id here; then sign in, or
//! just read without an account.

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;

use crate::i18n::{f, t};
use crate::reddit::auth;
use crate::ui::widgets::{self, Group};
use crate::ui::window::Window;

const APPS_URL: &str = "https://www.reddit.com/prefs/apps";

fn step(n: u32, text: &str) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    b.add_css_class("setup-step");
    b.append(&gtk::Label::builder().label(n.to_string()).css_classes(["step-number"]).valign(gtk::Align::Start).build());
    let l = gtk::Label::builder().label(text).wrap(true).xalign(0.0).hexpand(true).use_markup(true).build();
    b.append(&l);
    b
}

/// The setup page: what to do on reddit.com, the client id, then sign in or read without one.
pub fn page(win: &Window) -> adw::NavigationPage {
    let body = widgets::column();
    body.add_css_class("setup");
    let hero = gtk::Box::new(gtk::Orientation::Vertical, 8);
    hero.add_css_class("hero");
    hero.set_margin_start(20);
    hero.set_margin_end(20);
    hero.set_margin_top(12);
    hero.append(&gtk::Image::builder().icon_name("app-logo-symbolic").pixel_size(48).halign(gtk::Align::Start).css_classes(["wordmark-logo"]).build());
    hero.append(&gtk::Label::builder().label(f("Welcome to {app}", &[("app", &crate::APP_NAME)])).xalign(0.0).wrap(true).css_classes(["title-1"]).build());
    hero.append(&gtk::Label::builder().label(t("An unofficial client for Reddit. Reddit lets apps in only with an app id of your own: making one is free and takes a minute.")).xalign(0.0).wrap(true).css_classes(["hero-sub"]).build());
    body.append(&hero);
    let steps = gtk::Box::new(gtk::Orientation::Vertical, 12);
    steps.add_css_class("ctrl-card");
    steps.set_margin_start(20);
    steps.set_margin_end(20);
    steps.set_margin_top(14);
    let esc = |s: &str| gtk::glib::markup_escape_text(s).to_string();
    steps.append(&step(1, &esc(t("Open reddit.com/prefs/apps in your browser and sign in there."))));
    let w = win.clone();
    let open_b = gtk::Button::builder().css_classes(["pill-button"]).halign(gtk::Align::Start).margin_start(40).build();
    open_b.set_child(Some(&adw::ButtonContent::builder().icon_name("web-browser-symbolic").label(t("Open reddit.com/prefs/apps")).build()));
    open_b.connect_clicked(move |_| widgets::open_url(&w, APPS_URL));
    steps.append(&open_b);
    steps.append(&step(2, &esc(t("At the bottom, tap \"create another app…\" (or \"are you a developer? create an app…\"). If Reddit asks, accept its Developer Terms."))));
    steps.append(&step(3, &format!("{} <b>{}</b>.", esc(t("Give it any name (for example \"my phone\") and choose the type")), esc(t("installed app")))));
    steps.append(&step(4, &esc(t("As redirect uri, enter exactly:"))));
    let uri_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    uri_row.set_margin_start(40);
    uri_row.append(&gtk::Label::builder().label(auth::REDIRECT_URI).selectable(true).wrap(true).wrap_mode(gtk::pango::WrapMode::Char).xalign(0.0).hexpand(true).css_classes(["monospace", "uri"]).build());
    let w = win.clone();
    uri_row.append(&widgets::icon_button("edit-copy-symbolic", t("Copy"), move |_| widgets::copy(&w, auth::REDIRECT_URI)));
    steps.append(&uri_row);
    steps.append(&step(5, &esc(t("Tap \"create app\". The client id is the line of letters and digits under \"installed app\", next to the app's name. Copy it into the box below."))));
    body.append(&steps);
    let g = Group::new(Some(t("Your Reddit app")));
    let entry = adw::EntryRow::builder().title(t("Client id")).text(auth::client_id()).build();
    entry.set_input_purpose(gtk::InputPurpose::FreeForm);
    let w = win.clone();
    entry.add_suffix(&widgets::icon_button("edit-paste-symbolic", t("Paste"), {
        let e = entry.clone();
        move |_| {
            let e = e.clone();
            w.widget().clipboard().read_text_async(gtk::gio::Cancellable::NONE, move |r| {
                if let Ok(Some(s)) = r {
                    e.set_text(s.trim());
                }
            });
        }
    }));
    g.add(&entry);
    g.set_footer(Some(t("The client id isn't secret; it stays on this phone. Each Reddit app may make up to 100 requests a minute, which is plenty for one person.")));
    body.append(&g.root);
    let save_id = {
        let (e, w) = (entry.clone(), win.clone());
        move || -> bool {
            let id = e.text().trim().to_string();
            if !auth::valid_client_id(&id) {
                w.toast(t("That doesn't look like a client id (14 or more letters and digits)"));
                return false;
            }
            crate::data::prefs::update(|p| p.client_id = id.clone());
            auth::client_changed();
            true
        }
    };
    let save_id = Rc::new(save_id);
    let (w, s) = (win.clone(), save_id.clone());
    let signin = widgets::cta(t("Sign in with Reddit"), Some("avatar-default-symbolic"), move |_| {
        if s() {
            sign_in(&w);
        }
    });
    signin.set_margin_start(20);
    signin.set_margin_end(20);
    signin.set_margin_top(18);
    body.append(&signin);
    let (w, s) = (win.clone(), save_id);
    let browse = gtk::Button::builder().label(t("Just read, without an account")).css_classes(["flat", "accent"]).margin_top(8).halign(gtk::Align::Center).build();
    browse.connect_clicked(move |_| {
        if s() {
            w.show_main();
        }
    });
    body.append(&browse);
    body.append(&widgets::text(t("Not affiliated with Reddit Inc. Reddit is a trademark of Reddit Inc."), &["dim-label", "caption", "setup-note"]));
    let (page, _) = widgets::page(t("Set up"), &widgets::scroll(&body));
    page.set_tag(Some("setup"));
    page
}

/// Signing in: opens Reddit's page in the browser and waits for it to come back to this phone;
/// the address can also be pasted.
pub fn sign_in(win: &Window) {
    let client_id = auth::client_id();
    if client_id.is_empty() {
        win.push(&page(win));
        return;
    }
    let state = auth::new_state();
    let url = auth::authorize_url(&client_id, &state);
    let body = widgets::column();
    let hero = gtk::Box::new(gtk::Orientation::Vertical, 10);
    hero.add_css_class("hero");
    hero.set_margin_start(20);
    hero.set_margin_end(20);
    hero.set_margin_top(12);
    let spinner = adw::Spinner::builder().width_request(32).height_request(32).halign(gtk::Align::Start).build();
    hero.append(&spinner);
    hero.append(&gtk::Label::builder().label(t("Sign in on Reddit's page")).xalign(0.0).wrap(true).css_classes(["title-2"]).build());
    let status = gtk::Label::builder().label(t("Your browser opens Reddit's page. Sign in there and tap \"Allow\"; you come back here by yourself.")).xalign(0.0).wrap(true).css_classes(["hero-sub"]).build();
    hero.append(&status);
    body.append(&hero);
    let w = win.clone();
    let u2 = url.clone();
    let again = gtk::Button::builder().css_classes(["pill-button"]).halign(gtk::Align::Start).margin_start(20).margin_top(12).build();
    again.set_child(Some(&adw::ButtonContent::builder().icon_name("web-browser-symbolic").label(t("Open the page again")).build()));
    again.connect_clicked(move |_| open_in_browser(&w, &u2));
    body.append(&again);
    let g = Group::new(Some(t("Didn't come back?"))).with_footer(t("If your browser shows an error page after \"Allow\", copy its whole address and paste it here."));
    let paste = adw::EntryRow::builder().title(t("Address you were sent to")).show_apply_button(true).build();
    g.add(&paste);
    body.append(&g.root);
    let (page, _) = widgets::page(t("Sign in"), &widgets::scroll(&body));
    page.set_tag(Some("signin"));
    let (cancel_tx, cancel_rx) = tokio::sync::oneshot::channel::<()>();
    let cancel = Rc::new(RefCell::new(Some(cancel_tx)));
    let c2 = cancel.clone();
    page.connect_hidden(move |_| {
        if let Some(tx) = c2.borrow_mut().take() {
            let _ = tx.send(());
        }
    });
    let finished = Rc::new(std::cell::Cell::new(false));
    let finish: Rc<dyn Fn(String)> = {
        let (w, state, client_id, status, finished, cancel) = (win.clone(), state.clone(), client_id.clone(), status.clone(), finished.clone(), cancel.clone());
        Rc::new(move |addr: String| {
            if finished.get() {
                return;
            }
            let code = match auth::parse_redirect(&addr, &state) {
                Ok(c) => c,
                Err(e) => {
                    status.set_label(&crate::ui::util::humanize(&e));
                    return;
                }
            };
            finished.set(true);
            if let Some(tx) = cancel.borrow_mut().take() {
                let _ = tx.send(());
            }
            status.set_label(t("Signing in…"));
            let (w, cid, status, finished) = (w.clone(), client_id.clone(), status.clone(), finished.clone());
            crate::rt::spawn_local(async move {
                match crate::rt::run(auth::finish(cid, code)).await {
                    Ok(a) => {
                        crate::data::prefs::update(|p| p.client_id = a.client_id.clone());
                        w.present();
                        w.toast(&f("Signed in as u/{a0}", &[("a0", &a.username)]));
                        crate::data::notifier::apply();
                        w.show_main();
                    }
                    Err(e) => {
                        finished.set(false);
                        status.set_label(&crate::ui::util::humanize(&e));
                    }
                }
            });
        })
    };
    let f2 = finish.clone();
    paste.connect_apply(move |e| f2(e.text().trim().to_string()));
    let (f3, status2, spinner2) = (finish.clone(), status.clone(), spinner.clone());
    crate::rt::spawn_local(async move {
        match crate::rt::run(auth::wait_for_redirect(cancel_rx)).await {
            Ok(addr) => f3(addr),
            Err(e) => {
                spinner2.set_visible(false);
                if e.to_string() != "cancelled" {
                    status2.set_label(&crate::ui::util::humanize(&e));
                }
            }
        }
    });
    win.push(&page);
    open_in_browser(win, &url);
}

/// Reddit's page goes to the browser even when this app takes web links.
fn open_in_browser(win: &Window, url: &str) {
    crate::ui::lock::expect_return();
    // Testing against the local mock: "the browser" is a request that follows the mock's redirect
    // back to the listener, as a browser would after "Allow".
    if crate::test_mode() && crate::env("NO_BROWSER").is_some() {
        let u = url.to_string();
        crate::rt::rt().spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(800)).await;
            let _ = crate::reddit::http().get(&u).send().await;
        });
        return;
    }
    if !crate::data::defaults::forward_to_browser(url) {
        widgets::open_url(win, url);
    }
}
