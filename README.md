# SongLight

DMX colour control for Windows, Raspberry Pi and Proxmox that follows the music playing in Spotify and other apps.

![SongLight's Home page, with five lights following a song](docs/images/home.webp)

**[Read the guide](docs/GUIDE.md)** · [Download](https://github.com/LifespanSoftware/songlight/releases/latest) · [What's new](CHANGELOG.md)

- **Automatic mode** takes colours from each song's cover and moves the lights to the beat. Smart picks from ten effects to suit each part of the song. No sign-in or key is needed.
- **Follows Spotify, any other player that Windows shows media controls for, or just the one you pick**, such as Apple Music, VLC or a browser.
- **Light shows** ready to play, such as Disco, Ocean, Candlelight and Fireworks, with or without music. Or make your own, with different colours for each light.
- **DJ** mixes your own music files, or your Jellyfin library, into one long set with the lights in step.
- **Colour mode** sets all the lights, or one at a time.
- **Android app** to control the lights over Wi-Fi, and to make them follow the music on your phone.
- **No PC needed**: a [SongLight Box](docs/BOX.md) runs the lights from a Raspberry Pi or a Proxmox container, worked from your phone or your PC over Wi-Fi.
- **Any mix of lights**, from 3 channels up, on one 512-channel DMX universe.
- **Works with** Open DMX USB, Enttec DMX USB Pro, Art-Net and sACN. It finds USB adapters and Art-Net boxes, and changes between them with one press.

## Install

Download `SongLight-Setup.exe` from the [newest release](https://github.com/LifespanSoftware/songlight/releases/latest) and open it. It needs 64-bit Windows 10 (version 1809 or later) or Windows 11, and no administrator password. The first time it opens, it helps you set up your lights in three steps.

The app isn't code-signed yet, so Chrome or Windows may warn about it or block the download. To check that a download is the real one, compare its SHA-256 with `SHA256SUMS.txt` on the release page.

SongLight is new. If your adapter or lights don't behave, please [open an issue](https://github.com/LifespanSoftware/songlight/issues).

## What it looks like

| Light shows | Make your own |
| --- | --- |
| ![The Disco light show](docs/images/light-shows.webp) | ![Making a light show](docs/images/make-your-own.webp) |

| DJ | Android app |
| --- | --- |
| ![A mix playing on DJ](docs/images/dj.webp) | <img src="docs/images/android-automatic.webp" alt="The Android app following a song" width="260"> |

## The guide

The [guide](docs/GUIDE.md) shows each part with pictures:

- [Getting started](docs/GUIDE.md#getting-started)
- [Lights that follow your music](docs/GUIDE.md#lights-that-follow-your-music)
- [Light shows and colours](docs/GUIDE.md#light-shows-and-colours)
- [DJ](docs/GUIDE.md#dj), with your own files, Jellyfin or a Spotify playlist
- [Your phone](docs/GUIDE.md#your-phone)
- [Settings](docs/GUIDE.md#settings), including a second screen and a lock
- [When something goes wrong](docs/GUIDE.md#when-something-goes-wrong), and how to send an error report
- [SongLight Box](docs/BOX.md), to run the lights without a PC

## Privacy and security

- Nothing SongLight hears is recorded or sent anywhere. It works out the beat from the sound on the PC and forgets it.
- Your music files are only read, and nothing about them leaves the PC.
- SongLight keeps a list of errors on your device, with passwords and addresses taken out. It's only sent to Lifespan Software if you read it and press Send. See the [privacy policy](https://songlight.tavvi.app/privacy).
- With Jellyfin, you approve a code, so SongLight never sees your password. Over the internet it only connects with https.
- With Spotify, you sign in through your browser. SongLight may only change playlists, and forgets the sign-in when it closes.
- Phones pair using SPAKE2, so nobody listening on the network can work out the code, and five wrong tries cancel it. Everything after that is encrypted with AES-256-GCM. The PC only answers devices on private networks, only while the switch is on, and you can remove a phone at any time.

## SongLight Box

A Raspberry Pi or Proxmox container that your DMX adapter plugs into, so the PC doesn't have to be nearby or even on. It runs all the effects and light shows itself, worked from the Android app. When you open SongLight on your PC and choose the box, the PC takes over. [How to set one up](docs/BOX.md).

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

The Android app is plain Java with no libraries. `android/build.sh` builds it with the Android SDK, `android/test.sh` tests its connection against the real connector, and `android/emulator-test.sh` tries the whole app on an emulator.

## Versions and releases

There is one version a day at most. Record each change with:

```
cargo run -p release -- add Fixed "What changed, in plain words"
```

The first change of a day starts a new version. Later ones join it. If that day's version is already out, they start the next day's instead, and it is released then. Every evening the [release workflow](.github/workflows/release.yml) publishes the newest version if it isn't out yet. See [setting up the runner](docs/RUNNER.md), the [changelog](CHANGELOG.md) and the [roadmap](ROADMAP.md).

## Licence

Copyright © 2026 [LifespanSoftware.com](https://lifespansoftware.com/). Free to use, change and share under the [MIT licence](LICENSE).

SongLight is not made or endorsed by Spotify. Spotify is a trademark of Spotify AB.
