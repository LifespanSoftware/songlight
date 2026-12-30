# Roadmap

Ideas for where SongLight could go next, most useful first. Nothing here has a
date. Have an idea? [Open an issue](https://github.com/LifespanSoftware/songlight/issues).

## Next

- **Sign the installer and app**, so Windows stops showing a SmartScreen warning and updates prove who made them. Needs a code-signing certificate, kept outside this repository. The options are Azure Artifact Signing, for a registered company, or SignPath's free signing for open source, which needs the Windows build moved to GitHub's machines.
- **Try it on more hardware** and list the adapters and lights known to work.

## Lights and hardware

- Library of lights by make and model, so nobody has to type in channel layouts.
- uDMX adapters.
- More than one DMX universe.
- Moving heads: pan and tilt that follow the music, with limits.
- LED bars and pixel lights, with each section as its own light.
- Philips Hue, Nanoleaf and WLED alongside DMX.
- Find sACN boxes on the network automatically, as Art-Net ones are now.

## Music

- Listen only to Spotify, so notification sounds don't affect the beat.
- Spot build-ups before a drop in Spotify and other players, as the DJ does with your own files.
- Tap tempo, for when the beat is hard to hear.
- Use a microphone or line input, for DJ mixers and live bands.
- Take the lights' colours from what's playing on a Jellyfin TV or phone.
- Follow Spotify playing on another device. Spotify's own service needs a sign-in and a Premium account for this.

## DJ

- Song requests: choose what plays next, on the PC or in the Android app.
- Requests from guests, who scan a QR code and ask for a song from their own phones.
- A party timer: set a finish time, and the mix builds, peaks, then winds down with calmer songs and warmer lights.
- Build the mix from a playlist file or chosen songs instead of a whole folder.
- Set how lively the mix is, and how long it lasts.
- Mix music from Plex, and from Navidrome and other Subsonic servers, as Jellyfin does now.
- Choose which speakers or headphones it plays through.

## SongLight Box

- Send the lights and your own shows from the PC to a box, and back.
- The DJ on a box, playing through its own speakers.
- Choose the password of the Wi-Fi it makes for itself.
- Hear the beat with a USB microphone on the box.

## Shows

- Groups, such as front and back, with different effects.
- Share a show you've made as a file.
- Saved scenes on number keys.
- A look for each playlist.
- Schedules, such as a calm show at sunset or a gentle wake-up. The PC or a SongLight Box has to be on.
- Strobe, off by default, with a photosensitivity warning.
- Run from the notification area and start with Windows.
- MIDI controllers and Stream Deck.

## Everyday use

- Export and import settings.
- Undo.
- A live view of the DMX channel values, to help with setting up.
- More languages.

## Android app

- **Run the lights from the phone alone, with no PC.** The phone would find the colours and beat, run the effects and send DMX itself. The Windows app would keep the fuller setup and extras.
  - Over Wi-Fi, to an Art-Net or sACN box.
  - Over USB, to a DMX adapter on the phone's USB-C socket.
- Let the PC's own microphone find the beat for music played on the phone.
- Scan a QR code instead of typing the pairing code.
- Tell people when a new version of the app is out.
- Edit a song's colours from the phone.
- Quick Settings tile for Blackout.
- An iPhone version. Apple doesn't let apps see what Spotify is playing, so it could only control the lights.
