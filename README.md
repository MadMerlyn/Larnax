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

## Credits

Larnax is a ground-up rewrite inspired by [Pandora](https://github.com/Team-Resurgent/Pandora)
and [Pandora V2](https://github.com/Team-Resurgent/Pandora-V2) by Team Resurgent (EqUiNoX et al.).
The Xbins IRC handshake and the feature set are based on their work. No code was copied.

## License

[GPL-3.0](LICENSE)
