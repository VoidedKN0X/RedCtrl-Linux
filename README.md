# RedCtrl for Linux phones

An unofficial client for Reddit for Linux phones (postmarketOS / Phosh, aarch64 Alpine), native
Rust + GTK4/libadwaita, in the Ctrl Tonal look of the Ctrl series. It uses Reddit's official API
(oauth.reddit.com) with a free app id of your own: no ads, no promoted posts, no trackers, no
web views. **Not affiliated with Reddit Inc.; Reddit is a trademark of Reddit Inc.**

## First start: your own Reddit app id

Reddit only lets third-party apps in with an app id. Making one is free and takes a minute; the
app walks you through it on its first screen:

1. Open <https://www.reddit.com/prefs/apps> in your browser and sign in there.
2. At the bottom, tap **create another app…** (or **are you a developer? create an app…**). If
   Reddit asks, accept its Developer Terms.
3. Give it any name (e.g. "my phone") and choose the type **installed app**.
4. As **redirect uri** enter exactly `http://127.0.0.1:65010/authorize_callback`.
5. Tap **create app**. The **client id** is the line of letters and digits under "installed app",
   next to the name. Paste it into the app.

Then **Sign in with Reddit** (your browser opens Reddit's own page; after "Allow" the app picks up
the answer on 127.0.0.1:65010 on the phone itself; if your browser shows an error page instead, copy
its address into the app), or **Just read, without an account** (application-only tokens with the
same client id). The client id isn't secret and stays in the settings; the sign-in (a refresh
token) is kept only in the keyring.

## Features

- **Feeds**: Home (your subscriptions; Reddit's front page without an account), Popular and All,
  sorted by Best, Hot, New, Top, Rising or Controversial (Top and Controversial with hour, day,
  week, month, year or all time). Endless scrolling. Card layout with big pictures or a compact one.
  Posts you opened are dimmed.
- **Communities**: banner, picture, members and online count, Join/Leave, posts with sort, search
  within, About with the description, sidebar (Reddit markdown), rules and post flairs; message the
  moderators; add to a custom feed.
- **Posts**: Reddit markdown with bold, italics, strike-through, superscript, inline code, code
  blocks, quotes, lists, tables, headings, links (Reddit links open in the app) and spoilers you tap
  to reveal; pictures with a full-screen viewer (pinch to zoom up to 8×, double-tap, swipe through
  galleries, captions, save a copy, copy the link); galleries; Reddit videos with sound (v.redd.it
  HLS through GStreamer, JellyCtrl's engine with hardware decoding and a software fallback; play,
  pause, seek, sound on/off, full screen, looping); link posts with their preview picture; polls
  with results; crossposts with the original post inside. NSFW and spoiler pictures are covered
  until tapped.
- **Comments**: the full tree with coloured thread rails, OP and moderator badges and flairs; tap a
  header to fold a comment with its replies; sort (Best, Top, New, Controversial, Old, Q&A,
  Random); "load more replies" and "continue this thread"; a link to one comment shows that thread
  with "View all comments". Pictures in comments are shown.
- **Acting**: upvote/downvote, reply, edit and delete your own posts and comments, save/unsave,
  hide, share (copy the link, title and link, or the post's own link; open in the browser), report
  with the community's rules or Reddit's, block people, mark your posts NSFW or spoiler.
- **Posting**: text (Markdown with a toolbar for bold, italics, strike-through, code, spoiler,
  link, quote and list), link or picture posts (JPEG/PNG/GIF/WebP uploaded through Reddit's own
  media upload), flair, NSFW, spoiler, inbox replies on/off; the community's posting rules on top.
- **Inbox**: all, unread, messages, comment replies, post replies, mentions and sent; reply, mark
  read/unread, open the context, new message, mark all read; the unread count on the Inbox tab.
- **Notifications** for new messages, replies and mentions while the app is closed, every 15, 30,
  60 or 180 minutes: through NtfyCtrl's scheduled checks when NtfyCtrl is installed and switched on
  (the app only wakes briefly for each check), otherwise the app starts at login without a window
  and checks on its own timer. "Mark as read" right on the notification.
- **Profiles**: picture, karma, Reddit birthday, description; Overview, Posts and Comments with
  sort; message or block them. Your own profile adds Saved and Upvoted.
- **Your communities and custom feeds** (multireddits): filter, open, create, delete, add a
  community to one. Saved, upvoted and hidden posts.
- **Search**: posts (sort and time), communities and people; within one community; recent
  searches on this phone; typing r/name or u/name goes straight there.
- **History** of the posts you opened, on this phone only (Reddit isn't asked or told).
- **Content settings**: show NSFW (also sets your account's "show mature content"), blur NSFW,
  cover spoilers, filters for communities in Popular/All and for words in titles, blocked people
  with Unblock.
- **Data saver** (on mobile data, always or off): smaller pictures and videos capped at about 480p;
  videos never start by themselves anyway. Start videos muted, loop videos.
- **Links**: "Use as default for Reddit links" (`reddit:` links), and optionally "Web links too":
  Linux has one app for all web links, so the app then takes every web link, opens reddit.com and
  redd.it ones itself and passes the rest straight to your browser (turn it off to give them back).
  Share links (`/r/x/s/…`) are followed to the post. "Open a link from the clipboard".
- **Reddit's rules**: the User-Agent is `linux:com.vknxworks.RedCtrl:<version> (by /u/<you>)`;
  access tokens are renewed with the refresh token by themselves; Reddit's rate-limit headers are
  respected (requests wait for the window to reset instead of going over; Settings shows the
  current state).
- The series' usual: Ctrl Tonal look with orchid (#F06CD8) as its own colour, "Colour from
  wallpaper" (the phone's accent, on by default), Reduce transparency, System/Light/Dark/Black, app
  lock with PIN (PBKDF2) and fingerprint (fprintd), settings backup and restore (never the sign-in
  or the lock), You page, English, Dutch, French and German, an easter egg.

## Install (on the phone)

```
sudo apk add gtk4.0 libadwaita gnome-keyring gst-plugins-good gst-plugins-bad gst-libav gst-plugins-rs-gtk4
tar xzf RedCtrl-Linux-1.0.0-aarch64-alpine.tar.gz
cd RedCtrl-Linux-1.0.0-aarch64-alpine
sh install.sh
```

`install.sh` puts `redctrl`, its app-grid entry and icon into `~/.local` (no root).

## Build

Cross-compiled on a PC for aarch64 musl against a sysroot of the phone's libraries
(`scripts/make-sysroot.sh`): `sh scripts/build-phone.sh --release`, `sh scripts/make-release.sh` for
the tarball, `scripts/install-phone.sh` to install over SSH. Translations:
`python3 -I scripts/i18n.py` (tables from `data/i18n/manual-*.json`, 0 missing). The icon:
`python3 -I scripts/make-icon.py data/icons/com.vknxworks.RedCtrl.png`. `sh scripts/gresource.sh`
lists the bundled icons. Every name of the app is in `src/main.rs` (APP_NAME, APP_ID, BINARY,
RESOURCE_BASE, ENV) and Cargo.toml; `sh scripts/rename.sh NewName` renames it everywhere.

## Testing

`cargo test` runs the parsers (Reddit's JSON, its rendered markdown, links, sign-in answers,
backups). `cargo test -- --ignored mock_flow` runs the whole API (application-only and signed-in
tokens, token renewal, rate-limit headers, every read and write call, the picture upload, sign-out)
against `tests/mock/mock_reddit.py`, a local stand-in for Reddit with made-up communities, people and
posts (`sh tests/mock/make_media.sh` makes its synthetic pictures and HLS video). No Reddit account
is ever used.

Hooks: `REDCTRL_TEST=1` runs a separate instance (app id `com.vknxworks.RedCtrl.Test`, its own
keyring items; point `HOME` and the `XDG_*` folders at a temporary folder),
`REDCTRL_API=http://127.0.0.1:<port>` sends every call to the mock, `REDCTRL_FAKE_KEYRING=1` keeps
secrets in memory, `REDCTRL_NO_BROWSER=1` lets the sign-in follow the mock's redirect by itself,
`REDCTRL_TAB=home|communities|inbox`, `REDCTRL_PAGE=` a target from `src/ui/mod.rs` (`post/<id>`,
`r/<name>`, `r/<name>/about`, `u/<name>`, `search/<q>`, `submit`, `compose`, `you`, `settings`,
`filters`, `blocked`, `saved`, `history`, `signin`, `setup`, `image/<url>`, `inbox/<filter>`,
`check-inbox`, …; steps joined with `;`), `REDCTRL_THEME`, `REDCTRL_AUTOPLAY=1`,
`REDCTRL_NOTIFY_ALWAYS=1`, `REDCTRL_HW_DECODE=0`, `REDCTRL_LOG=debug`. `redctrl --test-forget-keys`
(with `REDCTRL_TEST=1`) removes the test instance's keyring items.

## Licence

GPL-3.0-only, like the other Ctrl apps.

## Not possible on Phosh (and other limits)

Reddit requires an app id per user for third-party apps since its 2023 API changes, so the first
start needs the five steps above on reddit.com (Reddit may also ask you to accept its Developer
Terms or, for new apps, to register for API access); the app can't do that for you. Reddit has no
push for third-party apps: notifications come from checks every 15 minutes or more, not instantly.
Voting in polls, chat (Reddit Chat), awards, live streams, Reddit's own recommendation mixing and
moderation tools aren't in Reddit's public API (polls show their results). Embedded videos of other
sites (YouTube and the like) open as links. Phosh has no share sheet: Share copies the link. Linux
picks one app for all https:// links, not one per site, so "Web links too" makes this app the
handler of every web link (others go straight on to your previous browser). The sign-in page is
Reddit's own in your browser; it comes back to 127.0.0.1:65010 on the phone, so that port must be
free while signing in. Everything was tested against a local mock of the API with made-up data (no
Reddit account was used): the first real sign-in, a real picture upload to Reddit's storage and
Reddit's live rate limits are for you to check.
