# SongLight

DMX colour control for Windows that follows the music playing in Spotify and other apps.

![SongLight in automatic mode](docs/screenshot.png)

- **Automatic mode** takes colours from each song's cover and moves the lights to the beat. No sign-in or key is needed.
- **Follows Spotify, any other player that Windows shows media controls for, or just the one you pick**, such as Apple Music, VLC or a browser.
- **Colour mode** sets all the lights, or one at a time.
- **Any mix of lights**, from 3 channels up, on one 512-channel DMX universe.
- **Works with** Open DMX USB, Enttec DMX USB Pro, Art-Net and sACN.

## Install

Download `SongLight-Setup.exe` from the [newest release](https://github.com/LifespanSoftware/songlight/releases/latest) and open it. It needs 64-bit Windows 10 (version 1809 or later) or Windows 11, and no administrator password. The app isn't code-signed yet, so Windows may show a warning.

SongLight is new. If your adapter or lights don't behave, please [open an issue](https://github.com/LifespanSoftware/songlight/issues).

## How it hears the music

The song's title and cover come from Windows' own media controls. The beat comes from the sound the PC is playing, so the music has to play through that PC. Nothing is recorded or sent anywhere.

## Updates

SongLight asks GitHub for the newest version when it opens and once a day after that. By default it downloads a new version in the background, checks it against the SHA-256 GitHub holds for that release, and installs it when you close the app, never during a show. Choose otherwise on the About page. The portable copy only tells you.

## Build it

On Windows, `powershell -ExecutionPolicy Bypass -File build.ps1` does everything. It downloads pinned, checked copies of Rust, a C toolchain and NSIS into one folder (`songlight-tools`), installs nothing on the PC, and puts the finished files in `dist`.

With your own [Rust](https://rustup.rs):

```
cargo test --workspace
cargo run
```

## Versions and releases

There is one version a day at most. Record each change with:

```
cargo run -p release -- add Fixed "What changed, in plain words"
```

The first change of a day starts a new version. Later ones join it. Every evening the [release workflow](.github/workflows/release.yml) publishes the newest version if it isn't out yet. See [setting up the runner](docs/RUNNER.md), the [changelog](CHANGELOG.md) and the [roadmap](ROADMAP.md).

## Licence

Copyright © 2026 [LifespanSoftware.com](https://lifespansoftware.com/). Free to use, change and share under the [MIT licence](LICENSE).

SongLight is not made or endorsed by Spotify. Spotify is a trademark of Spotify AB.
