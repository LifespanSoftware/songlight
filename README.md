# SongLight

DMX colour control for Windows that follows the song playing in Spotify.

![SongLight in automatic mode](docs/screenshot.png)

- **Automatic mode** takes colours from each song's cover and moves the lights to the beat. No Spotify sign-in or key is needed.
- **Colour mode** sets all the lights, or one at a time.
- **Any mix of lights**, from 3 channels up, on one 512-channel DMX universe.
- **Works with** Open DMX USB, Enttec DMX USB Pro, Art-Net and sACN.

## Install

Download `SongLight-Setup.exe` from the [newest release](https://github.com/LifespanSoftware/songlight/releases/latest) and open it. It needs 64-bit Windows 10 (version 1809 or later) or Windows 11, and no administrator password. The app isn't code-signed yet, so Windows may show a warning.

SongLight is new. If your adapter or lights don't behave, please [open an issue](https://github.com/LifespanSoftware/songlight/issues).

## How it hears the music

The song's title and cover come from Windows' own media controls. The beat comes from the sound the PC is playing, so Spotify has to play through that PC. Nothing is recorded or sent anywhere.

## Build it

Install [Rust](https://rustup.rs), then:

```
cargo test --workspace
cargo run
```

To make the installer on Windows, install [NSIS](https://nsis.sourceforge.io) and run `powershell -ExecutionPolicy Bypass -File build.ps1`. The files appear in `dist`.

## Versions and releases

There is one version a day at most. Record each change with:

```
cargo run -p release -- add Fixed "What changed, in plain words"
```

The first change of a day starts a new version. Later ones join it. Every evening the [release workflow](.github/workflows/release.yml) publishes the newest version if it isn't out yet. See [setting up the runner](docs/RUNNER.md), the [changelog](CHANGELOG.md) and the [roadmap](ROADMAP.md).

## Licence

Copyright © 2026 [LifespanSoftware.com](https://lifespansoftware.com/). Free to use, change and share under the [MIT licence](LICENSE).

SongLight is not made or endorsed by Spotify. Spotify is a trademark of Spotify AB.
