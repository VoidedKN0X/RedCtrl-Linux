// SPDX-License-Identifier: GPL-3.0-only
//! A Reddit video in a post: the poster picture with a play button until tapped, then the video
//! (HLS from v.redd.it, sound included) with play/pause, a seek bar, sound on/off and full screen.
//! One video plays at a time; it stops when its page goes away. A video stuck for 8 seconds is
//! started again where it was, decoding in software.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use adw::prelude::*;
use gtk::glib;

use super::engine::{Engine, LoadRequest};
use crate::i18n::t;
use crate::reddit::models::Video;
use crate::ui::window::Window;

thread_local! {
    static ACTIVE: RefCell<Option<Weak<Player>>> = const { RefCell::new(None) };
}

pub struct Player {
    /// The widget holds the player (its data), not the other way round, so both go together.
    root: glib::WeakRef<gtk::Overlay>,
    handed: RefCell<Option<gtk::Overlay>>,
    video: Video,
    engine: RefCell<Option<Rc<Engine>>>,
    picture: gtk::Picture,
    poster: gtk::Overlay,
    /// The play button on the poster.
    big: gtk::Button,
    /// The length on the poster (under the controls once it starts).
    badge: Option<gtk::Label>,
    controls: gtk::Box,
    play: gtk::Button,
    mute: gtk::Button,
    seek: gtk::Scale,
    time: gtk::Label,
    spinner: adw::Spinner,
    error: gtk::Label,
    seeking: Cell<bool>,
    software: Cell<bool>,
    start_ms: Cell<i64>,
    tick: RefCell<Option<glib::SourceId>>,
    hide_at: Cell<i64>,
}

fn url_for(v: &Video) -> String {
    if !v.hls.is_empty() {
        v.hls.clone()
    } else if !v.dash.is_empty() {
        v.dash.clone()
    } else {
        v.fallback.clone()
    }
}

impl Player {
    /// The widget for `video`, showing `poster` (a picture address) until it plays.
    pub fn new(win: &Window, video: &Video, poster: Option<&str>, aspect: f64) -> Rc<Player> {
        let root = gtk::Overlay::builder().css_classes(["video"]).overflow(gtk::Overflow::Hidden).build();
        let picture = gtk::Picture::builder().content_fit(gtk::ContentFit::Contain).hexpand(true).vexpand(true).build();
        let frame = crate::ui::media::sized(&picture, aspect.clamp(0.56, 2.4));
        frame.add_css_class("video-frame");
        root.set_child(Some(&frame));
        // The poster with the play button.
        let poster_o = gtk::Overlay::new();
        let ph = gtk::Box::builder().css_classes(["video-poster"]).hexpand(true).vexpand(true).build();
        poster_o.set_child(Some(&ph));
        if let Some(u) = poster {
            let pp = gtk::Picture::builder().content_fit(gtk::ContentFit::Contain).hexpand(true).vexpand(true).build();
            crate::ui::images::load(&pp, u, crate::ui::images::Fit::content(aspect.clamp(0.56, 2.4), false));
            poster_o.add_overlay(&pp);
        }
        let big = gtk::Button::builder().icon_name("media-playback-start-symbolic").css_classes(["circular", "video-big-play"]).halign(gtk::Align::Center).valign(gtk::Align::Center).tooltip_text(t("Play")).build();
        poster_o.add_overlay(&big);
        let badge = (video.duration > 0).then(|| {
            let d = gtk::Label::builder().label(crate::ui::fmt::clock(video.duration * 1000)).css_classes(["video-badge"]).halign(gtk::Align::End).valign(gtk::Align::End).margin_end(10).margin_bottom(10).build();
            poster_o.add_overlay(&d);
            d
        });
        root.add_overlay(&poster_o);
        let spinner = adw::Spinner::builder().width_request(36).height_request(36).halign(gtk::Align::Center).valign(gtk::Align::Center).visible(false).build();
        root.add_overlay(&spinner);
        let error = gtk::Label::builder().wrap(true).justify(gtk::Justification::Center).css_classes(["video-error"]).halign(gtk::Align::Center).valign(gtk::Align::Center).visible(false).build();
        root.add_overlay(&error);
        // Controls along the bottom.
        let controls = gtk::Box::builder().orientation(gtk::Orientation::Horizontal).spacing(4).css_classes(["video-controls"]).valign(gtk::Align::End).visible(false).build();
        let play = gtk::Button::builder().icon_name("media-playback-pause-symbolic").css_classes(["flat", "circular"]).tooltip_text(t("Pause")).build();
        let time = gtk::Label::builder().label("0:00").css_classes(["numeric", "caption"]).build();
        let seek = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.0, 1.0, 0.001);
        seek.set_hexpand(true);
        seek.set_draw_value(false);
        let mute = gtk::Button::builder().icon_name("audio-volume-high-symbolic").css_classes(["flat", "circular"]).tooltip_text(t("Sound")).build();
        let full = gtk::Button::builder().icon_name("view-fullscreen-symbolic").css_classes(["flat", "circular"]).tooltip_text(t("Full screen")).build();
        controls.append(&play);
        controls.append(&time);
        controls.append(&seek);
        controls.append(&mute);
        controls.append(&full);
        root.add_overlay(&controls);
        let p = Rc::new(Player {
            root: root.downgrade(),
            handed: RefCell::new(Some(root.clone())),
            video: video.clone(),
            engine: RefCell::new(None),
            picture,
            poster: poster_o,
            big: big.clone(),
            badge,
            controls,
            play,
            mute,
            seek,
            time,
            spinner,
            error,
            seeking: Cell::new(false),
            software: Cell::new(crate::env("HW_DECODE").as_deref() == Some("0")),
            start_ms: Cell::new(0),
            tick: RefCell::new(None),
            hide_at: Cell::new(0),
        });
        unsafe { root.set_data("player", p.clone()) };
        root.connect_destroy(|r| unsafe {
            let _ = r.steal_data::<Rc<Player>>("player");
        });
        let w = Rc::downgrade(&p);
        big.connect_clicked(move |_| {
            if let Some(p) = w.upgrade() {
                p.start();
            }
        });
        let w = Rc::downgrade(&p);
        p.play.connect_clicked(move |_| {
            if let Some(p) = w.upgrade() {
                p.toggle();
            }
        });
        let w = Rc::downgrade(&p);
        p.mute.connect_clicked(move |_| {
            if let Some(p) = w.upgrade() {
                if let Some(e) = p.engine.borrow().as_ref() {
                    e.set_muted(!e.muted());
                }
                p.update();
            }
        });
        let (w, win2) = (Rc::downgrade(&p), win.clone());
        full.connect_clicked(move |_| {
            if let Some(p) = w.upgrade() {
                let pos = p.engine.borrow().as_ref().map(|e| e.state().position_ms).unwrap_or(0);
                p.stop();
                fullscreen(&win2, &p.video, pos);
            }
        });
        // Seek bar: dragging seeks on release.
        let w = Rc::downgrade(&p);
        p.seek.connect_change_value(move |_, _, v| {
            if let Some(p) = w.upgrade() {
                p.seeking.set(true);
                let dur = p.engine.borrow().as_ref().map(|e| e.state().duration_ms).unwrap_or(0);
                if dur > 0 {
                    if let Some(e) = p.engine.borrow().as_ref() {
                        e.seek_to((v.clamp(0.0, 1.0) * dur as f64) as i64);
                    }
                }
                p.seeking.set(false);
            }
            glib::Propagation::Proceed
        });
        // A tap on the video shows the controls for a few seconds.
        let tap = gtk::GestureClick::new();
        let w = Rc::downgrade(&p);
        tap.connect_released(move |_, _, _, _| {
            if let Some(p) = w.upgrade() {
                if p.engine.borrow().is_some() {
                    p.controls.set_visible(true);
                    p.hide_at.set(glib::monotonic_time() + 3_000_000);
                }
            }
        });
        frame.add_controller(tap);
        // Testing on a device: REDCTRL_AUTOPLAY=1 starts the first video by itself.
        if crate::test_mode() && crate::env("AUTOPLAY").is_some() && ACTIVE.with(|a| a.borrow().is_none()) {
            let w = Rc::downgrade(&p);
            glib::timeout_add_local_once(std::time::Duration::from_millis(1500), move || {
                if let Some(p) = w.upgrade() {
                    p.start();
                }
            });
        }
        p
    }

    /// The widget (once: whoever puts it on screen keeps it, and with it the player).
    pub fn widget(&self) -> gtk::Widget {
        self.handed.take().or_else(|| self.root.upgrade()).map(|r| r.upcast()).unwrap_or_else(|| gtk::Box::new(gtk::Orientation::Vertical, 0).upcast())
    }

    fn make_engine(self: &Rc<Self>) -> Option<Rc<Engine>> {
        match Engine::new(!self.software.get()) {
            Ok(e) => {
                let w = Rc::downgrade(self);
                e.set_on_change(move || {
                    if let Some(p) = w.upgrade() {
                        p.update();
                    }
                });
                Some(e)
            }
            Err(err) => {
                self.show_error(&format!("{} ({err})", t("Videos need GStreamer's GTK 4 sink (gst-plugins-rs-gtk4)")));
                None
            }
        }
    }

    /// Starts playing (stops any other video).
    pub fn start(self: &Rc<Self>) {
        if let Some(other) = ACTIVE.with(|a| a.borrow().as_ref().and_then(|w| w.upgrade())) {
            if !Rc::ptr_eq(&other, self) {
                other.stop();
            }
        }
        ACTIVE.with(|a| a.replace(Some(Rc::downgrade(self))));
        let Some(e) = self.make_engine() else { return };
        let prefs = crate::data::prefs::load();
        e.set_muted(prefs.mute_videos);
        if prefs.saving_data() {
            // Around 480p on Reddit's ladder.
            e.limit_bitrate(1200);
        }
        self.picture.set_paintable(Some(&e.paintable()));
        e.load(LoadRequest { url: url_for(&self.video), start_ms: self.start_ms.get(), paused: false, speed: 1.0, video: true });
        self.engine.replace(Some(e));
        // The poster stays until the first picture is there (it was black in between).
        self.show_start(false);
        self.error.set_visible(false);
        self.controls.set_visible(true);
        self.hide_at.set(glib::monotonic_time() + 3_000_000);
        let w = Rc::downgrade(self);
        let id = glib::timeout_add_local(std::time::Duration::from_millis(400), move || {
            let Some(p) = w.upgrade() else { return glib::ControlFlow::Break };
            p.on_tick();
            glib::ControlFlow::Continue
        });
        if let Some(old) = self.tick.replace(Some(id)) {
            old.remove();
        }
    }

    pub fn start_at(self: &Rc<Self>, ms: i64) {
        self.start_ms.set(ms);
        self.start();
    }

    fn toggle(&self) {
        if let Some(e) = self.engine.borrow().as_ref() {
            let s = e.state();
            if s.play_when_ready && !s.ended {
                e.pause();
            } else {
                if s.ended {
                    e.seek_to(0);
                }
                e.play();
            }
        }
        self.update();
    }

    fn on_tick(self: &Rc<Self>) {
        let Some(e) = self.engine.borrow().clone() else { return };
        e.check_seek();
        let s = e.state();
        // Stuck (a decoder that hangs): again, in software, where it was.
        if (e.stuck_ms() > 8000 || (s.buffering && s.play_when_ready && e.paused_but_ready())) && !self.software.get() && e.uses_hw_decoder() {
            super::diag::log("watchdog", "decoder=software from now on");
            self.software.set(true);
            let pos = s.position_ms;
            e.release();
            self.engine.replace(None);
            self.start_at(pos);
            return;
        }
        if s.ended && crate::data::prefs::load().loop_videos {
            e.seek_to(0);
            e.play();
        }
        if glib::monotonic_time() > self.hide_at.get() && s.play_when_ready && !s.ended {
            self.controls.set_visible(false);
        }
        self.update();
    }

    fn update(&self) {
        let Some(e) = self.engine.borrow().clone() else { return };
        let s = e.state();
        if let Some(err) = &s.error {
            self.show_error(err);
            return;
        }
        if e.has_picture() && self.poster.is_visible() {
            self.poster.set_visible(false);
        }
        let playing = s.play_when_ready && !s.ended;
        self.play.set_icon_name(if playing { "media-playback-pause-symbolic" } else { "media-playback-start-symbolic" });
        self.play.set_tooltip_text(Some(if playing { t("Pause") } else { t("Play") }));
        self.mute.set_icon_name(if e.muted() { "audio-volume-muted-symbolic" } else { "audio-volume-high-symbolic" });
        self.spinner.set_visible(s.buffering && s.play_when_ready);
        if !self.seeking.get() && s.duration_ms > 0 {
            self.seek.set_value(s.position_ms as f64 / s.duration_ms as f64);
        }
        self.time.set_label(&crate::ui::fmt::clock(s.position_ms));
        if !playing {
            self.controls.set_visible(true);
        }
    }

    /// The play button and the length on the poster.
    fn show_start(&self, on: bool) {
        self.big.set_visible(on);
        if let Some(b) = &self.badge {
            b.set_visible(on);
        }
    }

    fn show_error(&self, text: &str) {
        self.error.set_label(text);
        self.error.set_visible(true);
        self.spinner.set_visible(false);
        self.poster.set_visible(true);
        self.show_start(true);
    }

    /// Stops and frees the engine (the poster again).
    pub fn stop(&self) {
        if let Some(id) = self.tick.take() {
            id.remove();
        }
        if let Some(e) = self.engine.take() {
            e.release();
        }
        self.picture.set_paintable(None::<&gtk::gdk::Paintable>);
        self.poster.set_visible(true);
        self.show_start(true);
        self.controls.set_visible(false);
        self.spinner.set_visible(false);
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        if let Some(e) = self.engine.take() {
            e.release();
        }
        if let Some(id) = self.tick.take() {
            id.remove();
        }
    }
}

/// Stops whatever plays.
pub fn stop_all() {
    if let Some(p) = ACTIVE.with(|a| a.borrow().as_ref().and_then(|w| w.upgrade())) {
        p.stop();
    }
}

/// Stops a video inside `w` (its page was closed).
pub fn stop_in(w: &gtk::Widget) {
    if let Some(p) = ACTIVE.with(|a| a.borrow().as_ref().and_then(|w| w.upgrade())) {
        if p.root.upgrade().is_some_and(|r| r.is_ancestor(w)) {
            p.stop();
        }
    }
}

/// The video on a black page of its own, as big as it fits.
pub fn fullscreen(win: &Window, video: &Video, at_ms: i64) {
    let p = Player::new(win, video, None, if video.height > 0 { video.width as f64 / video.height as f64 } else { 16.0 / 9.0 });
    let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
    b.add_css_class("viewer");
    let close = gtk::Button::builder().icon_name("window-close-symbolic").css_classes(["circular", "viewer-button"]).halign(gtk::Align::Start).margin_start(12).margin_top(12).tooltip_text(t("Close")).build();
    b.append(&close);
    let w = p.widget();
    w.set_vexpand(true);
    w.set_valign(gtk::Align::Center);
    b.append(&w);
    let page = adw::NavigationPage::builder().title(t("Video")).child(&b).build();
    let keep = p.clone();
    page.connect_hidden(move |_| keep.stop());
    let win2 = win.clone();
    close.connect_clicked(move |_| win2.pop());
    win.push(&page);
    p.start_at(at_ms);
}
