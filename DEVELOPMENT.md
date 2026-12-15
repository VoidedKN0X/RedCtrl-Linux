# RedCtrl for Linux phones: development

Notes for building and testing RedCtrl. For what the app does and how to install it, see README.md.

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

Hooks exist only in builds with the `testhooks` feature (`scripts/build-phone.sh --release --features testhooks`, `cargo test --features testhooks -- --ignored mock_flow`); release builds never have them. `REDCTRL_TEST=1` runs a separate instance (app id `com.vknxworks.RedCtrl.Test`, its own
keyring items; point `HOME` and the `XDG_*` folders at a temporary folder),
`REDCTRL_API=http://127.0.0.1:<port>` sends every call to the mock, `REDCTRL_FAKE_KEYRING=1` keeps
secrets in memory, `REDCTRL_NO_BROWSER=1` lets the sign-in follow the mock's redirect by itself,
`REDCTRL_TAB=home|communities|inbox`, `REDCTRL_PAGE=` a target from `src/ui/mod.rs` (`post/<id>`,
`r/<name>`, `r/<name>/about`, `u/<name>`, `search/<q>`, `submit`, `compose`, `you`, `settings`,
`filters`, `blocked`, `saved`, `history`, `signin`, `setup`, `image/<url>`, `inbox/<filter>`,
`check-inbox`, …; steps joined with `;`), `REDCTRL_THEME`, `REDCTRL_AUTOPLAY=1`,
`REDCTRL_NOTIFY_ALWAYS=1`, `REDCTRL_HW_DECODE=0`, `REDCTRL_LOG=debug`. `redctrl --test-forget-keys`
(with `REDCTRL_TEST=1`) removes the test instance's keyring items.

Blur (blurbar.rs, shared by every Ctrl app) in test builds: `REDCTRL_TEST_FRAMES=<s>[,<s>]` scrolls the biggest list under the floating bar and prints frame times; `CTRL_BLUR=0` (no blur), `CTRL_BLUR_RADIUS=<dp>`, `CTRL_BLUR_DOWNSCALE=<n>`.

`REDCTRL_TEST_SOAK=<s>` steps through the screens every <s> seconds for long runs (memory, threads, file descriptors; `REDCTRL_TEST_SOAK_ONLY=a,b` for some of them) and `CTRL_TEST_RELEASE=1` reports whether each closed screen was freed (shared `src/ui/soak.rs` and `src/ui/release.rs`). `REDCTRL_TEST_FONT=1.25` (or `CTRL_FONT_SCALE=1.25`) makes the text as large as the phone's 1.25 text size and reports what sticks out of the window. `REDCTRL_TEST_AUTOSTART=1` lets a test instance write its autostart entry (temporary HOME only) and `REDCTRL_TEST_CLOSE=<s>` closes the window after <s> seconds, for checking "Run in the background" both ways.

## Releases

Releases are built by GitHub Actions, not on the PC (`.github/workflows/ci.yml`): bump `version` in
`Cargo.toml`, write the release note as the commit message's body, push to main. The tests run first;
then `scripts/make-release.sh` builds the tarball natively on aarch64 in Alpine edge, and the release is
published with the tarball, its SHA-256 and a build attestation.
