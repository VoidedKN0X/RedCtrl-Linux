// SPDX-License-Identifier: GPL-3.0-only
//! RedCtrl for Linux phones: an unofficial client for Reddit on GTK4/libadwaita, through Reddit's
//! official API with your own app id. No ads, no tracking. Not affiliated with Reddit Inc.

/// A test or debug hook from the environment (`<APP>_TAB`, …): only in builds with the
/// `testhooks` feature; release builds don't read (or contain) them.
#[macro_export]
macro_rules! hook {
    ($name:literal) => {{
        #[cfg(feature = "testhooks")]
        let v = std::env::var($name);
        #[cfg(not(feature = "testhooks"))]
        let v: Result<String, std::env::VarError> = Err(std::env::VarError::NotPresent);
        v
    }};
}

mod data;
mod i18n;
mod ntfyctrl;
mod player;
mod reddit;
mod rt;
mod theme;
mod ui;

use std::sync::atomic::{AtomicBool, Ordering};

use adw::prelude::*;
use gtk::gio;

// Every name of the app is here (and in Cargo.toml's package name, data/ file names and
// scripts/): scripts/rename.sh changes them all at once.
/// The name people see.
pub const APP_NAME: &str = "RedCtrl";
pub const APP_ID: &str = "com.vknxworks.RedCtrl";
/// The program's file name.
pub const BINARY: &str = "redctrl";
/// Where the bundled CSS and icons are (GResource).
pub const RESOURCE_BASE: &str = "/com/vknxworks/RedCtrl";
/// Prefix of the test hooks (REDCTRL_TEST, REDCTRL_TAB, REDCTRL_PAGE, …).
pub const ENV: &str = "REDCTRL";

/// A test hook from the environment, REDCTRL_<name>: only in builds with the `testhooks` feature.
pub fn env(name: &str) -> Option<String> {
    if !cfg!(feature = "testhooks") {
        return None;
    }
    std::env::var(format!("{ENV}_{name}")).ok()
}

/// Started with --background (at login, for inbox notifications): no window.
static BACKGROUND: AtomicBool = AtomicBool::new(false);
static FOREGROUND: AtomicBool = AtomicBool::new(false);

/// REDCTRL_TEST=1: a separate instance for testing (its own app id and keyring items; point HOME
/// and the XDG folders at a temporary folder too). REDCTRL_API=http://127.0.0.1:<port> then sends
/// every API call to a local mock.
pub fn test_mode() -> bool {
    if !cfg!(feature = "testhooks") {
        return false;
    }
    static T: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *T.get_or_init(|| env("TEST").is_some())
}

/// The application id (also the keyring items' "application" attribute).
pub fn app_id() -> &'static str {
    static ID: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    ID.get_or_init(|| if test_mode() { format!("{APP_ID}.Test") } else { APP_ID.to_string() })
}

pub fn set_foreground(on: bool) {
    FOREGROUND.store(on, Ordering::SeqCst);
}

#[allow(dead_code)]
pub fn is_foreground() -> bool {
    FOREGROUND.load(Ordering::SeqCst)
}

/// Inbox checks on the app's own timer keep it running with the window closed.
pub fn background_busy() -> bool {
    data::notifier::keeps_running()
}

/// This program's path for desktop entries (autostart, web links): never the " (deleted)" that
/// /proc/self/exe shows while an update replaces the running file.
pub fn exe_path() -> String {
    let p = std::env::current_exe().map(|p| p.to_string_lossy().to_string()).unwrap_or_default();
    let p = p.strip_suffix(" (deleted)").unwrap_or(&p).to_string();
    if p.is_empty() { BINARY.to_string() } else { p }
}

fn main() -> gtk::glib::ExitCode {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::try_from_env(format!("{ENV}_LOG")).unwrap_or_else(|_| "warn".into()))
        .init();
    data::guard::harden_process();
    let _ = rt::rt();
    // The app lock's state in the keyring and in the app's files are brought in line, off the start
    // path (it asks the keyring). A lock that was taken off by deleting a file comes back on.
    std::thread::spawn(|| {
        if data::lock::reconcile() {
            gtk::glib::MainContext::default().invoke(|| {
                ui::lock::on_foreground();
            });
        }
    });
    let _ = gst::init();
    gio::resources_register_include!("app.gresource").expect("bundled resources");
    let app = adw::Application::builder().application_id(app_id()).flags(gio::ApplicationFlags::HANDLES_OPEN | gio::ApplicationFlags::HANDLES_COMMAND_LINE).build();
    app.connect_startup(|app| {
        // The phone locks its screen or goes to sleep: RedCtrl locks with it.
        data::guard::on_screen_lock(|| {
            if data::lock::enabled() && data::lock::is_open() {
                ui::lock::lock_now();
            }
        });
        // Made once, before anything reads the settings.
        let _ = data::prefs::device_id();
        let p = data::prefs::read_fresh();
        data::prefs::save(&p);
        let theme = env("THEME").unwrap_or(p.theme.clone());
        if let Some(display) = gtk::gdk::Display::default() {
            gtk::IconTheme::for_display(&display).add_resource_path(&format!("{RESOURCE_BASE}/icons"));
        }
        theme::init(RESOURCE_BASE, &theme, p.wallpaper_colour, p.reduce_transparency);
        #[cfg(feature = "testhooks")]
        ui::soak::font("REDCTRL_TEST_FONT");
        let quit = gio::SimpleAction::new("quit", None);
        let a = app.clone();
        quit.connect_activate(move |_, _| a.quit());
        app.add_action(&quit);
        // A tapped notification or desktop action: "inbox", "search", "link/<address>", …
        let open = gio::SimpleAction::new("open", Some(gtk::glib::VariantTy::STRING));
        let a = app.clone();
        open.connect_activate(move |_, v| {
            if let Some(target) = v.and_then(|v| v.str().map(str::to_owned)) {
                activate(&a, true);
                if let Some(w) = ui::window::Window::current() {
                    ui::open_target(&w, &target);
                }
            }
        });
        app.add_action(&open);
        // "Mark as read" on a notification.
        let mark = gio::SimpleAction::new("mark-read", Some(gtk::glib::VariantTy::STRING));
        mark.connect_activate(move |_, v| {
            if let Some(name) = v.and_then(|v| v.str().map(str::to_owned)) {
                data::notifier::withdraw(&name);
                let app = gio::Application::default();
                let hold = app.as_ref().map(|a| a.hold());
                rt::spawn_local(async move {
                    let _ = rt::run(async move { reddit::api::mark_read(&[name], true).await }).await;
                    drop(hold);
                });
            }
        });
        app.add_action(&mark);
        // NtfyCtrl wakes the app for its inbox check (see ntfyctrl.rs).
        ntfyctrl::install_action(app, data::notifier::on_wake);
        // The account (from the keyring) before the first request.
        let _ = reddit::auth::account();
        data::notifier::apply();
    });
    app.connect_command_line(|app, cl| {
        let args: Vec<String> = cl.arguments().iter().map(|a| a.to_string_lossy().to_string()).collect();
        let background = args.iter().any(|a| a == "--background");
        activate(app, !background && !BACKGROUND.swap(false, Ordering::SeqCst));
        for a in args.iter().skip(1) {
            if let Some(target) = a.strip_prefix("--page=") {
                if let Some(w) = ui::window::Window::current() {
                    ui::open_target(&w, target);
                }
            } else if !a.starts_with("--") {
                if let Some(w) = ui::window::Window::current() {
                    ui::open_link(&w, a);
                }
            }
        }
        0.into()
    });
    app.connect_activate(|app| activate(app, !BACKGROUND.swap(false, Ordering::SeqCst)));
    app.connect_open(|app, files, _| {
        // Web links that aren't Reddit's (when the app takes web links) go straight to the browser.
        let mut ours = vec![];
        for f in files {
            let uri = f.uri().to_string();
            if reddit::links::parse(&uri).is_none() && (uri.starts_with("http://") || uri.starts_with("https://")) {
                data::defaults::forward_to_browser(&uri);
            } else {
                ours.push(uri);
            }
        }
        if ours.is_empty() {
            return;
        }
        activate(app, true);
        let Some(w) = ui::window::Window::current() else { return };
        for u in ours {
            ui::open_link(&w, &u);
        }
    });
    let mut args: Vec<String> = std::env::args().collect();
    // A test instance's keyring items, removed after testing.
    if cfg!(feature = "testhooks") && args.iter().any(|a| a == "--test-forget-keys") {
        let ok = data::keys::forget_test_items();
        println!("{}", if ok { "removed the test instance's keyring items" } else { "only with REDCTRL_TEST=1" });
        return if ok { 0.into() } else { 1.into() };
    }
    if let Some(i) = args.iter().position(|a| a == "--background") {
        args.remove(i);
        BACKGROUND.store(true, Ordering::SeqCst);
    }
    app.run_with_args(&args)
}

fn activate(app: &adw::Application, show: bool) {
    // Started at login while NtfyCtrl does the checks (or with nothing to check): nothing to do.
    if !show && ui::window::Window::current().is_none() && (ntfyctrl::in_use() || !data::notifier::wanted()) {
        return;
    }
    if let Some(w) = ui::window::Window::current() {
        if show {
            if !w.started() {
                w.start();
            }
            w.present();
        }
        return;
    }
    let win = ui::window::Window::new(app);
    // Stay alive while the window is hidden (inbox checks); quits when nothing keeps it.
    std::mem::forget(app.hold());
    if show {
        win.start();
        win.present();
    }
    // REDCTRL_TEST_CLOSE=<s>: closes the window after <s> seconds, as the close button would.
    if let Some(secs) = env("TEST_CLOSE").and_then(|v| v.parse::<u32>().ok()) {
        let w = win.widget().clone();
        gtk::glib::timeout_add_seconds_local_once(secs, move || {
            w.close();
        });
    }
    data::defaults::migrate();
    let a = app.clone();
    gtk::glib::timeout_add_seconds_local(20, move || {
        let visible = ui::window::Window::current().is_some_and(|w| w.widget().is_visible());
        if !visible && !background_busy() {
            a.quit();
            return gtk::glib::ControlFlow::Break;
        }
        gtk::glib::ControlFlow::Continue
    });
}
