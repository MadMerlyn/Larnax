# Larnax

**An Xbins client by Team Madmen.**

> In the myth, Eurypylus opened a chest (*larnax*) taken from the spoils of Troy.
> Inside was an image of Dionysus, and the sight of it drove him mad.
> *Open the chest. Embrace the madness.*

Larnax is a desktop client for [Xbins](https://xbins.org): it gets the FTP login from
the `#xbins` channel on EFnet for you, then lets you browse and download from the
archive. It is a small native app with no runtime to install.

**Status:** early development; it does not work yet.

## Planned features

- Automatic Xbins login through EFnet `#xbins` (no IRC client needed)
- Two-pane transfers: Xbins ↔ local folder ↔ any FTP server (e.g. a softmodded Xbox)
- A download queue that resumes interrupted transfers, runs several at once and retries with backoff
- Windows, Linux and macOS builds

## Building

Requires [Rust](https://rustup.rs) (stable).

```
cargo build --release
```

This builds the app (`larnax-gui`) and a command-line test bench (`larnax-cli`).
Run the app with `cargo run -p larnax-gui --release`.

Set `LARNAX_OFFLINE=1` to work on the interface without connecting: no requests go to the
Xbins bot, the queue stays in memory and settings are not saved.

### Keys

| Key | Does |
|---|---|
| TAB | Switch pane |
| Enter / Backspace | Open folder / go up |
| Space or Insert | Mark |
| F5 | Copy to the other pane (Xbins → local folder) |
| F2 / F7 / F8 | Rename / make folder / delete (local folders) |
| Ctrl+F / Ctrl+L / Ctrl+R | Filter / log / refresh |
| F9 | Setup (motion, Xbins connections) |
| F10 | Quit |

## Credits

Larnax is a ground-up rewrite inspired by [Pandora](https://github.com/Team-Resurgent/Pandora)
and [Pandora V2](https://github.com/Team-Resurgent/Pandora-V2) by Team Resurgent (EqUiNoX et al.).
The Xbins IRC handshake and the feature set are based on their work. No code was copied.

The interface uses [JetBrains Mono](https://github.com/JetBrains/JetBrainsMono), under the
SIL Open Font License 1.1 (`crates/larnax-gui/assets/fonts/OFL.txt`).

## License

[GPL-3.0](LICENSE)
