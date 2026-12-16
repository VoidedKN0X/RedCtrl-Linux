# RedCtrl for Linux phones

[![Tests](https://github.com/VoidedKN0X/RedCtrl-Linux/actions/workflows/ci.yml/badge.svg?branch=main&event=push)](https://github.com/VoidedKN0X/RedCtrl-Linux/actions/workflows/ci.yml)

An unofficial client for Reddit for Linux phones (postmarketOS / Phosh, aarch64 Alpine), native
Rust + GTK4/libadwaita, in the Ctrl Tonal look of the Ctrl series. It uses Reddit's official API
(oauth.reddit.com) with a free app id of your own: no ads, no promoted posts, no trackers, no
web views. **Not affiliated with Reddit Inc.; Reddit is a trademark of Reddit Inc.**

## Screenshots

<p><img src="data/screenshots/1-home.png" width="200" alt="Your home feed"> <img src="data/screenshots/2-post.png" width="200" alt="A post with its comments"> <img src="data/screenshots/3-community.png" width="200" alt="A community"></p>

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
- **History** of the posts you opened, on this phone only (Reddit isn't asked or told). It is
  encrypted on the phone together with your recent searches (AES-256-GCM, with a key in the keyring),
  as in the Android app; without a keyring it is a plain file only you can read.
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

**With apk (recommended).** Add the [Ctrl apk repository](https://github.com/VoidedKN0X/ctrl-apk) to the phone once (three commands, in its README), then:

```sh
sudo apk add redctrl
```

It installs in `/usr` with everything it needs, and updates with the rest of the system (`sudo apk upgrade`, or GNOME Software's updates).

**Or by hand, from a release:**

```
sudo apk add gtk4.0 libadwaita gnome-keyring gst-plugins-good gst-plugins-bad gst-libav gst-plugins-rs-gtk4
tar xzf RedCtrl-Linux-1.0.0-aarch64-alpine.tar.gz
cd RedCtrl-Linux-1.0.0-aarch64-alpine
sh install.sh
```

`install.sh` puts `redctrl`, its app-grid entry and icon into `~/.local` (no root).

## The Ctrl series

Native apps for self-hosted services and everyday tools, all with the same design. Most of them exist for Android and for Linux phones (postmarketOS / Phosh). The Android apps install from their Releases page or the [CtrlF-Droid](https://github.com/VoidedKN0X/CtrlF-Droid) F-Droid repo, the Linux apps with apk from the [Ctrl apk repository](https://github.com/VoidedKN0X/ctrl-apk).

| App | What it's for | Android | Linux |
| --- | --- | --- | --- |
| AdCtrl | Control your AdGuard Home DNS server | [AdCtrl](https://github.com/VoidedKN0X/AdCtrl) | [AdCtrl-Linux](https://github.com/VoidedKN0X/AdCtrl-Linux) |
| ArrCtrl | Radarr, Sonarr, Prowlarr, Bazarr, qBittorrent, autobrr and Cleanuparr in one app | [ArrCtrl](https://github.com/VoidedKN0X/ArrCtrl) | [ArrCtrl-Linux](https://github.com/VoidedKN0X/ArrCtrl-Linux) |
| AskCtrl | Chat with Claude, OpenAI and your own AI servers, with your own keys | [AskCtrl](https://github.com/VoidedKN0X/AskCtrl) | [AskCtrl-Linux](https://github.com/VoidedKN0X/AskCtrl-Linux) |
| AuthCtrl | Offline two-factor authenticator with an encrypted vault | [AuthCtrl](https://github.com/VoidedKN0X/AuthCtrl) | [AuthCtrl-Linux](https://github.com/VoidedKN0X/AuthCtrl-Linux) |
| BeamCtrl | TV remote for phones with an IR blaster | [BeamCtrl](https://github.com/VoidedKN0X/BeamCtrl) | – |
| BinCtrl | Waste collection calendar for Belgium, with reminders | [BinCtrl](https://github.com/VoidedKN0X/BinCtrl) | [BinCtrl-Linux](https://github.com/VoidedKN0X/BinCtrl-Linux) |
| CallCtrl | Phone app: dialer, call history and in-call screen | [CallCtrl](https://github.com/VoidedKN0X/CallCtrl) | – |
| CameraCtrl | Private camera with RAW (DNG) on every lens | [CameraCtrl](https://github.com/VoidedKN0X/CameraCtrl) | [CameraCtrl-Linux](https://github.com/VoidedKN0X/CameraCtrl-Linux) |
| ChatCtrl | Matrix chat client for matrix.org and self-hosted Synapse | [ChatCtrl](https://github.com/VoidedKN0X/ChatCtrl) | [ChatCtrl-Linux](https://github.com/VoidedKN0X/ChatCtrl-Linux) |
| ClockCtrl | Alarms, timers, stopwatch and world clock | [ClockCtrl](https://github.com/VoidedKN0X/ClockCtrl) | [ClockCtrl-Linux](https://github.com/VoidedKN0X/ClockCtrl-Linux) |
| ContactCtrl | Contacts: browse, edit, import and export | [ContactCtrl](https://github.com/VoidedKN0X/ContactCtrl) | – |
| CordCtrl | Unofficial, native Discord client | [CordCtrl](https://github.com/VoidedKN0X/CordCtrl) | [CordCtrl-Linux](https://github.com/VoidedKN0X/CordCtrl-Linux) |
| CraftyCtrl | Manage Minecraft servers on Crafty Controller | [CraftyCtrl](https://github.com/VoidedKN0X/CraftyCtrl) | [CraftyCtrl-Linux](https://github.com/VoidedKN0X/CraftyCtrl-Linux) |
| DateCtrl | Calendar for the calendars on your phone and your accounts | [DateCtrl](https://github.com/VoidedKN0X/DateCtrl) | [DateCtrl-Linux](https://github.com/VoidedKN0X/DateCtrl-Linux) |
| DiagCtrl | Offline phone tests and reports | [DiagCtrl](https://github.com/VoidedKN0X/DiagCtrl) | – |
| DocCtrl | Private, offline viewer for PDFs, e-books and comics | [DocCtrl](https://github.com/VoidedKN0X/DocCtrl) | [DocCtrl-Linux](https://github.com/VoidedKN0X/DocCtrl-Linux) |
| FilesCtrl | File manager with NFS, SMB, SFTP, FTP and WebDAV | [FilesCtrl](https://github.com/VoidedKN0X/FilesCtrl) | [FilesCtrl-Linux](https://github.com/VoidedKN0X/FilesCtrl-Linux) |
| FluxCtrl | Native Fluxer chat client with voice and video calls | [FluxCtrl](https://github.com/VoidedKN0X/FluxCtrl) | [FluxCtrl-Linux](https://github.com/VoidedKN0X/FluxCtrl-Linux) |
| FrigateCtrl | Watch and review your Frigate NVR cameras | [FrigateCtrl](https://github.com/VoidedKN0X/FrigateCtrl) | [FrigateCtrl-Linux](https://github.com/VoidedKN0X/FrigateCtrl-Linux) |
| GalleryCtrl | Private, offline gallery with an encrypted vault | [GalleryCtrl](https://github.com/VoidedKN0X/GalleryCtrl) | [GalleryCtrl-Linux](https://github.com/VoidedKN0X/GalleryCtrl-Linux) |
| HomeCtrl | Native app for your Home Assistant | [HomeCtrl](https://github.com/VoidedKN0X/HomeCtrl) | [HomeCtrl-Linux](https://github.com/VoidedKN0X/HomeCtrl-Linux) |
| ImmichCtrl | Photos and backup for your Immich server | [ImmichCtrl](https://github.com/VoidedKN0X/ImmichCtrl) | [ImmichCtrl-Linux](https://github.com/VoidedKN0X/ImmichCtrl-Linux) |
| JellyCtrl | Movies, shows, music and Live TV from Jellyfin | [JellyCtrl](https://github.com/VoidedKN0X/JellyCtrl) | [JellyCtrl-Linux](https://github.com/VoidedKN0X/JellyCtrl-Linux) |
| LijnCtrl | Live De Lijn bus and tram departures | [LijnCtrl](https://github.com/VoidedKN0X/LijnCtrl) | [LijnCtrl-Linux](https://github.com/VoidedKN0X/LijnCtrl-Linux) |
| LinkCtrl | Connect your phone and computer (KDE Connect) | [LinkCtrl](https://github.com/VoidedKN0X/LinkCtrl) | [LinkCtrl-Linux](https://github.com/VoidedKN0X/LinkCtrl-Linux) |
| LumenCtrl | Private, offline photo and video editor | [LumenCtrl](https://github.com/VoidedKN0X/LumenCtrl) | [LumenCtrl-Linux](https://github.com/VoidedKN0X/LumenCtrl-Linux) |
| MailCtrl | Email for Gmail and Proton Mail | [MailCtrl](https://github.com/VoidedKN0X/MailCtrl) | [MailCtrl-Linux](https://github.com/VoidedKN0X/MailCtrl-Linux) |
| MapsCtrl | Private, offline maps and navigation | [MapsCtrl](https://github.com/VoidedKN0X/MapsCtrl) | [MapsCtrl-Linux](https://github.com/VoidedKN0X/MapsCtrl-Linux) |
| MemoCtrl | Notes on your Memos server | [MemoCtrl](https://github.com/VoidedKN0X/MemoCtrl) | [MemoCtrl-Linux](https://github.com/VoidedKN0X/MemoCtrl-Linux) |
| NaviCtrl | Music player for Navidrome servers | [NaviCtrl](https://github.com/VoidedKN0X/NaviCtrl) | [NaviCtrl-Linux](https://github.com/VoidedKN0X/NaviCtrl-Linux) |
| NtfyCtrl | Shared ntfy push service for the Ctrl apps, with topics and history | – | [NtfyCtrl-Linux](https://github.com/VoidedKN0X/NtfyCtrl-Linux) |
| PaperCtrl | Scan and browse documents on Paperless-ngx | [PaperCtrl](https://github.com/VoidedKN0X/PaperCtrl) | [PaperCtrl-Linux](https://github.com/VoidedKN0X/PaperCtrl-Linux) |
| PrintCtrl | Bambu Lab printers through Bambuddy, and Spoolman spools | [PrintCtrl](https://github.com/VoidedKN0X/PrintCtrl) | [PrintCtrl-Linux](https://github.com/VoidedKN0X/PrintCtrl-Linux) |
| ProxCtrl | Manage your Proxmox VE server | [ProxCtrl](https://github.com/VoidedKN0X/ProxCtrl) | [ProxCtrl-Linux](https://github.com/VoidedKN0X/ProxCtrl-Linux) |
| RecorderCtrl | Private, offline voice recorder | [RecorderCtrl](https://github.com/VoidedKN0X/RecorderCtrl) | [RecorderCtrl-Linux](https://github.com/VoidedKN0X/RecorderCtrl-Linux) |
| **RedCtrl** (this app) | Unofficial Reddit client with your own app id: no ads, no trackers | [RedCtrl](https://github.com/VoidedKN0X/RedCtrl) | [RedCtrl-Linux](https://github.com/VoidedKN0X/RedCtrl-Linux) |
| ReelCtrl | Video and music player for the files on your phone and network streams | [ReelCtrl](https://github.com/VoidedKN0X/ReelCtrl) | [ReelCtrl-Linux](https://github.com/VoidedKN0X/ReelCtrl-Linux) |
| RideCtrl | Offline maintenance, fuel and mod log for your vehicles | [RideCtrl](https://github.com/VoidedKN0X/RideCtrl) | [RideCtrl-Linux](https://github.com/VoidedKN0X/RideCtrl-Linux) |
| SeerrCtrl | Request movies and shows on Seerr / Jellyseerr | [SeerrCtrl](https://github.com/VoidedKN0X/SeerrCtrl) | [SeerrCtrl-Linux](https://github.com/VoidedKN0X/SeerrCtrl-Linux) |
| SendCtrl | Send files and text to nearby devices with LocalSend | [SendCtrl](https://github.com/VoidedKN0X/SendCtrl) | [SendCtrl-Linux](https://github.com/VoidedKN0X/SendCtrl-Linux) |
| ShutterCtrl | Remote control and photo transfer for Canon cameras | [ShutterCtrl](https://github.com/VoidedKN0X/ShutterCtrl) | – |
| SkyCtrl | Weather, air quality, pollen and warnings for your places | [SkyCtrl](https://github.com/VoidedKN0X/SkyCtrl) | [SkyCtrl-Linux](https://github.com/VoidedKN0X/SkyCtrl-Linux) |
| SoundCtrl | JBL headphones and speakers, without the account | [SoundCtrl](https://github.com/VoidedKN0X/SoundCtrl) | – |
| SumCtrl | Offline calculator, unit converter and work tools | [SumCtrl](https://github.com/VoidedKN0X/SumCtrl) | [SumCtrl-Linux](https://github.com/VoidedKN0X/SumCtrl-Linux) |
| SynapseCtrl | Administer your Matrix Synapse server | [SynapseCtrl](https://github.com/VoidedKN0X/SynapseCtrl) | [SynapseCtrl-Linux](https://github.com/VoidedKN0X/SynapseCtrl-Linux) |
| TalkCtrl | Cardo intercom settings, radio and updates | [TalkCtrl](https://github.com/VoidedKN0X/TalkCtrl) | – |
| TapoCtrl | Tapo plugs, bulbs and cameras on your home network | [TapoCtrl](https://github.com/VoidedKN0X/TapoCtrl) | [TapoCtrl-Linux](https://github.com/VoidedKN0X/TapoCtrl-Linux) |
| TextCtrl | Private SMS and MMS messaging | [TextCtrl](https://github.com/VoidedKN0X/TextCtrl) | – |
| TrueCtrl | Monitor and manage your TrueNAS server | [TrueCtrl](https://github.com/VoidedKN0X/TrueCtrl) | [TrueCtrl-Linux](https://github.com/VoidedKN0X/TrueCtrl-Linux) |
| TubeCtrl | YouTube without ads, with SponsorBlock, Return YouTube Dislike and DeArrow | [TubeCtrl](https://github.com/VoidedKN0X/TubeCtrl) | [TubeCtrl-Linux](https://github.com/VoidedKN0X/TubeCtrl-Linux) |
| VaultCtrl | Bitwarden and Vaultwarden password manager | [VaultCtrl](https://github.com/VoidedKN0X/VaultCtrl) | [VaultCtrl-Linux](https://github.com/VoidedKN0X/VaultCtrl-Linux) |
| WakeCtrl | Keep the screen awake, per app or while charging | [WakeCtrl](https://github.com/VoidedKN0X/WakeCtrl) | – |
| WrtCtrl | Manage your OpenWrt router | [WrtCtrl](https://github.com/VoidedKN0X/WrtCtrl) | [WrtCtrl-Linux](https://github.com/VoidedKN0X/WrtCtrl-Linux) |

## Built by GitHub

**Built by GitHub, not on a personal computer.** Releases are built by [GitHub Actions](.github/workflows/ci.yml)
from the code in this repository, natively on aarch64 in Alpine edge, after the tests pass; the job that
builds has no secrets and the job that publishes runs none of the app's code.

**Check a download.** Compare `sha256sum RedCtrl-Linux-<version>-aarch64-alpine.tar.gz` with the SHA-256 in
the release notes, and check where it was built with the [GitHub CLI](https://cli.github.com/):
`gh attestation verify RedCtrl-Linux-<version>-aarch64-alpine.tar.gz -R VoidedKN0X/RedCtrl-Linux --signer-workflow VoidedKN0X/ctrl-apk/.github/workflows/app-release.yml`
(the release workflow is shared by all Ctrl apps and lives in the Ctrl apk repository).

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

Building from source and testing: see [DEVELOPMENT.md](DEVELOPMENT.md).
