# SongLight

DMX colour control for Windows, Raspberry Pi and Proxmox that follows the music playing in Spotify and other apps.

![SongLight in automatic mode](docs/screenshot.png)

- **Automatic mode** takes colours from each song's cover and moves the lights to the beat. Smart picks from ten effects to suit each part of the song. No sign-in or key is needed.
- **Follows Spotify, any other player that Windows shows media controls for, or just the one you pick**, such as Apple Music, VLC or a browser.
- **Light shows** ready to play, such as Disco, Ocean, Candlelight and Fireworks, with or without music. Or make your own, with different colours for each light.
- **Colour mode** sets all the lights, or one at a time.
- **Android app** to control the lights over Wi-Fi, and to make them follow the music on your phone.
- **No PC needed**: a [SongLight Box](docs/BOX.md) runs the lights from a Raspberry Pi or a Proxmox container, worked from your phone or your PC over Wi-Fi.
- **Any mix of lights**, from 3 channels up, on one 512-channel DMX universe.
- **Works with** Open DMX USB, Enttec DMX USB Pro, Art-Net and sACN. It finds USB adapters and Art-Net boxes, and changes between them with one press.

## Install

Download `SongLight-Setup.exe` from the [newest release](https://github.com/LifespanSoftware/songlight/releases/latest) and open it. It needs 64-bit Windows 10 (version 1809 or later) or Windows 11, and no administrator password. The first time it opens, it helps you set up your lights in three steps.

The app isn't code-signed yet, so Chrome or Windows may warn about it or block the download. To check that a download is the real one, compare its SHA-256 with `SHA256SUMS.txt` on the release page.

SongLight is new. If your adapter or lights don't behave, please [open an issue](https://github.com/LifespanSoftware/songlight/issues).

## Home and Settings

SongLight opens on **Home**. Press **Customise** to choose what it shows and in what order. Your lights and how they connect are in **Settings**, which you can lock with a PIN or Windows Hello. The lock is there to prevent accidents: anyone signed in to the PC could still delete SongLight's settings file.

## Jellyfin

On **Jellyfin**, connect to your own server with a short code, then control any Jellyfin player signed in as you: a browser, a TV or a phone. To play the music in SongLight itself, use **DJ** instead. Find music and play it, pause, skip, move through the song and change the volume. You can add the controls to **Home** too. The lights follow music that plays through this PC, so they won't hear a TV or phone elsewhere.

## Second screen

Plug a TV or projector into the PC and SongLight can loop a GIF, video or picture on it. Each DJ tag can show its own while it plays. Set it up in **Settings**, under **Second screen**. A video's own sound isn't played.

## DJ

On **DJ**, choose a folder of music files (MP3, FLAC, WAV, M4A, AAC or OGG) and press **Start the mix**. SongLight listens to each song once to learn its speed, key and shape, then plays them as one long set with the beats matched and the lights in step. Your files are only read, and nothing about them leaves the PC.

Music on your own [Jellyfin](https://jellyfin.org) server works too. Type its address, approve the code in Jellyfin's Quick Connect, then look through your albums, playlists, artists, genres and favourites, or search, without leaving SongLight. Mix a whole one, add it to what's in the mix already, or play a single song now or next. The music keeps playing while you change it. SongLight takes up to 200 songs at a time from your whole library, a genre or your favourites. SongLight never sees your password. Over the internet it only connects with https.

In **Settings**, under **DJ tags**, add sentences and sound files. Each gets its own button on Show, on DJ and in the Android app, and plays over music from any player except Spotify, whose rules don't allow it. Sentences use one of Windows' voices, which work without the internet. Tags can also play by themselves as songs change.

DJ can also fill a private Spotify playlist. Spotify plays it, because its rules don't let other apps mix its music. You need Premium and your own free client ID from [Spotify's developer page](https://developer.spotify.com/dashboard); the page walks you through it. You sign in through your browser, SongLight may only change playlists, and it forgets the sign-in when it closes.

## Phone app

1. In SongLight on the PC, open **Phone** and turn on **Let paired phones control the lights**. If Windows asks about network access, allow private networks.
2. On an Android phone (8 or later), point the camera at the code on the PC's Phone page, or download `SongLight-Android.apk` from the [newest release](https://github.com/LifespanSoftware/songlight/releases/latest). Open the file. Android asks you to allow installs from your browser first.
3. With the phone on the same Wi-Fi, choose the PC and type the six-digit code it shows.

The app also starts, skips and stops the DJ, and works Spotify and other players on the PC. If your speakers play late, as Bluetooth ones do, move **Lights wait** until the lights match the beat.

To follow the phone's music, turn on **Lights follow what this phone plays**. Android needs notification access for that, because it is the only way an app can see the current song. SongLight never reads notifications. The beat comes from the phone's microphone: the phone works out how loud the sound is and sends only that.

Pairing uses SPAKE2, so nobody listening on the network can work out the code, and five wrong tries cancel it. Everything after that is encrypted with AES-256-GCM. The PC only answers devices on private networks, only while the switch is on, and you can remove a phone at any time.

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
