<img src="packaging/icon/larnax-256.png" alt="" width="96" align="right">

# Larnax

**An Xbins client by Team Madmen.**

> In the myth, Eurypylus opened a chest (*larnax*) taken from the spoils of Troy.
> Inside was an image of Dionysus, and the sight of it drove him mad.
> *Open the chest. Embrace the madness.*

Larnax is a desktop client for [Xbins](https://xbins.org): it gets the FTP login from
the `#xbins` channel on EFnet for you, then lets you browse and download from the
archive. It is a small native app with no runtime to install.

![Larnax copying XBMC4Xbox from Xbins straight to an Xbox, whose apps show their titles and icons](docs/main-window.png)

Connecting fetches the FTP login from the Xbins bot on IRC, which takes 20–40 seconds; the
connect screen shows the handshake as it happens:

![The connect screen: code rain, the IRC handshake (sped up), then the panes](docs/connect.gif)

**Status:** early testing (0.4). It works with Xbins, plain FTP servers and softmodded Xboxes;
expect rough edges, and please report what you find. Testers: the [test checklist](docs/TESTING.md)
lists what to try and how to report problems.

## Features

- Automatic Xbins login through EFnet `#xbins` (no IRC client needed)
- Two-pane transfers: Xbins ↔ local folder ↔ any FTP server (e.g. a softmodded Xbox)
- Finds Xboxes on your network, and shows programs' real titles and icons from their XBE files
- Checks downloads against .sfv, .md5 and .sha files
- Sends a game disc image (.iso, .xiso) to an Xbox as its game folder, straight from the image, without unpacking it first
- Searches Xbins instantly (Alt+F7) from an index built in the background while the connection is idle, and shows what's new
- A saved-games manager (Ctrl+S): an Xbox's saves and a library of copies on your PC side by side, with each game's name and picture, copied either way through the queue
- Browse and install homebrew from the Xbox Homebrew Store (Ctrl+B), a service by Team Resurgent: search, pick a version, and it goes into the Xbox's Apps or Games folder through the queue
- A download queue that resumes interrupted transfers and retries with backoff
- Tells you when a newer Larnax is out and, on Windows, installs it after checking its SHA-256
- Windows, Linux and macOS builds
- Stretch goal: an Android app (straight from a phone to an Xbox over Wi-Fi)

## Download

Builds for Windows, Linux and macOS are on the [Releases](https://github.com/MadMerlyn/Larnax/releases)
page. They aren't signed yet: on Windows, SmartScreen may warn about an unknown publisher (choose
**More info**, then **Run anyway**); on macOS, right-click Larnax.app and choose **Open** the first time.
On Linux, run `./install.sh` in the unpacked folder to add Larnax to your app menu
(`./install.sh --remove` takes it out again).

### Updates

At start (at most once every 20 hours) Larnax asks GitHub for the newest release; the request
carries nothing but Larnax's version. When there is a newer one, the header shows **UPDATE x.y.z**:
click it for the release notes. On Windows, **INSTALL AND RESTART** downloads the release, checks
it against the SHA-256 the release lists, swaps the program (the old one is kept as
`larnax.exe.old` until the next start) and starts the new version; transfers in the queue carry on
after the restart. Releases are not code-signed, so the checksum guards against a damaged or
altered download, not against someone in control of the release itself. On Linux and macOS,
download the new version from the release page. Setup (F9) → Updates turns the check off, or
checks now. `larnax-cli update` checks from the command line (it doesn't install).

## Building

Requires [Rust](https://rustup.rs) (stable).

```
cargo build --release
```

This builds the app (`larnax-gui`) and a command-line test bench (`larnax-cli`).
Run the app with `cargo run -p larnax-gui --release`.

Set `LARNAX_CONFIG_DIR` to keep settings, saved servers and the queue in another folder (for
testing, or a portable setup).

Set `LARNAX_OFFLINE=1` to work on the interface without connecting: no requests go to the
Xbins bot, the queue stays in memory, and settings, servers and passwords are not saved.

FTP servers are added from a pane's `[ … ▾ ]` menu. Their passwords are kept in the system
keychain (Windows Credential Manager, macOS Keychain or the Secret Service on Linux), never in
Larnax's own files. A copy from Xbins straight to an Xbox goes through a staging file on this
computer, which is removed once the upload finishes.

Servers marked **Xbox (FATX)** get names the Xbox file system can store: at most 42 characters,
without `" * + , / : ; < > ? \ |` or non-ASCII letters. Long names are cut down keeping their
extension, and names that would then clash get `~1`, `~2`. While an Xbox is open in the other
pane, files that will be renamed show in amber with a ⚠; hover one to see its new name. The
queue shows what each one is saved as.

To find an Xbox, press **SCAN LAN** in the add-server form. It knocks on the FTP port of every
address on this computer's local networks, reads each server's greeting and logs in to none of
them. Servers whose greeting names an Xbox dashboard are marked XBOX. Picking one fills in the
form (with the usual `xbox`/`xbox` login), and nothing is saved until you press SAVE.

On an Xbox, and in local folders, programs show their real titles next to their names: a
folder's `default.xbe`, or any `.xbe` file, is read for the title stored inside it (hover for
the title ID). Programs with a title image show it as a small icon, and hovering shows it large.
Only the first 16 KB of each file is read, plus the image itself where there is one (usually
under 10 KB), one at a time in the background, and never from Xbins. The filter matches titles
as well as names.

Three looks, chosen in Setup: **Dark** (phosphor green on black), **Paper** (green ink on
off-white) and **LCD** (dark ink on a handheld-style grey-green screen), or **System**, which
follows Windows' light/dark setting using the light theme you last picked.

Downloads are checked against checksum files next to them (Setup → Checksums; on by default):
`.sfv` (CRC32), `.md5`, `.sha1`, `.sha256` and lists such as `MD5SUMS`, in the file's folder or
the one above. When a folder is copied, its checksum files come first. A file that doesn't match
is downloaded once more; if it still doesn't match, it's kept but marked FAILED. A checksum file
fetched later checks the files it lists that are already here. Checked files show ✓ in the queue
(hover for which list was used). Nothing is checked when a server-to-server copy only passes
through this computer.

Downloaded zip, 7z and rar files are unpacked (Setup → Archives; on by default). An archive
unpacks next to itself into a folder named after it, or, if everything in it sits in one
top-level folder, into that folder. The archive is kept unless you choose to delete it. An
archive copied from a server to an Xbox is unpacked on the way and its folder is sent instead.
Zip and 7z are built in; RAR files are opened with 7-Zip or WinRAR if one is installed (the
UnRAR source can't be included in a GPL program).

`cargo test` skips the tests that need an FTP server. To run them, point
`LARNAX_TEST_FTP=host:port` at a server that accepts user `xbox`, password `xbox` and allows
writes (for example `python -m pyftpdlib -w -u xbox -P xbox`).

### Keys

| Key | Does |
|---|---|
| TAB | Switch pane |
| Enter / Backspace | Open folder / go up |
| Space or Insert | Mark |
| F5 | Copy to the other pane (Xbins, FTP servers and local folders, any direction except into Xbins). A disc image (.iso, .xiso) copied to an Xbox goes in as a game folder |
| F2 / F7 / F8 | Rename / make folder / delete (local folders and FTP servers); Del also deletes |
| Alt+F7 | Search Xbins (Enter goes to the result, F5 copies it to the other pane) |
| Ctrl+F / Ctrl+L / Ctrl+R | Filter / log / refresh |
| Ctrl+G | Go to a game or app folder on an Xbox, with each drive's free space (NEW folders are made when opened) |
| Ctrl+S | Saved games: the Xbox's saves and your PC library side by side; copy either way, delete, or add saves from a folder (Ctrl+R reads both again) |
| Ctrl+B | Homebrew store (a service by Team Resurgent): search and browse by category, pick a version, INSTALL TO XBOX into its Apps or Games folder through the queue (Ctrl+R reads the store again). Dashboards and BIOS files are listed but not installed |
| F9 | Setup (theme, motion, sound, archives, Xbins index, updates) |
| F10 | Quit |

## Languages

The interface is in English, German, Spanish, French, Italian, Polish, Brazilian Portuguese
and Russian. Larnax follows your system's language; Setup (F9) → Language picks another.
The log stays in English, since that's what goes into bug reports.

The translations are drafts, so corrections from native speakers are very welcome. Each language
is one file, `crates/larnax-gui/i18n/<language>/larnax.ftl`, in
[Fluent](https://projectfluent.org) format, and English (`i18n/en-US/larnax.ftl`) is the
reference. To fix a translation, edit its file; to add a language, copy the English file into a
new folder named after the language's code (for example `nl` or `pt-PT`), translate the text
after each `=`, and add the language to `LANGUAGES` in `crates/larnax-gui/src/i18n.rs`.
`cargo test` checks that every file has every message with the same `{ $placeholders }`.
Japanese, Chinese and Korean need an extra font and are planned for a later release.

## Credits

Larnax is a ground-up rewrite inspired by [Pandora](https://github.com/Team-Resurgent/Pandora)
and [Pandora V2](https://github.com/Team-Resurgent/Pandora-V2) by Team Resurgent (EqUiNoX et al.).
The Xbins IRC handshake and the feature set are based on their work. No code was copied.

Several features were designed after reading [XTP](https://github.com/husky3g/XTP) (GPL-3.0),
an open-source FTP client for the original Xbox by husky3g: sending game disc images straight
from the image, the saved games manager, the folder shortcuts, the homebrew store, updating
from GitHub with a checksum, and a number of FTP and FATX fixes. They are written afresh in
Rust; no XTP code was copied.

The homebrew store (Ctrl+B) browses the Xbox Homebrew Store, the service that Team
Resurgent's own console app uses (api.xboxhomebrew.store). Its programs belong to their
authors, and Larnax is not affiliated with the store.

The interface uses [JetBrains Mono](https://github.com/JetBrains/JetBrainsMono), and the code
rain a subset of [M PLUS 1 Code](https://github.com/coz-m/MPLUS_FONTS), both under the
SIL Open Font License 1.1 (see `crates/larnax-gui/assets/fonts/`). The connect screen's sounds
are synthesised in code.

## License

[GPL-3.0](LICENSE)
