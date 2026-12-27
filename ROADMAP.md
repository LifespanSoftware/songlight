# Roadmap

Ideas for where SongLight could go next, most useful first. Nothing here has a
date. Have an idea? [Open an issue](https://github.com/LifespanSoftware/songlight/issues).

## Next

- **Android app to control the lights over Wi-Fi.** The PC with the USB DMX adapter does the lights; the phone tells it what to do.
  - Pair once by typing a short code shown on the PC, or scanning its QR code. The code expires after a few minutes, wrong tries are limited, and each phone can be removed on the PC. Off until switched on, and only on the home network.
  - Control colour, brightness, effects and blackout from the phone.
  - Follow the song playing on the phone: its title and cover come from Android's media controls, for Spotify and most other players.
  - Hear the beat through the phone's microphone, or the PC's when the speaker is near it. Spotify doesn't let other Android apps read its sound directly.
  - Signed releases of the Android app next to the Windows ones.

- **Sign the installer and app**, so Windows stops showing a SmartScreen warning and updates prove who made them. Needs a code-signing certificate, kept outside this repository.
- **Try it on more hardware** and list the adapters and lights known to work.

## Lights and hardware

- Library of lights by make and model, so nobody has to type in channel layouts.
- uDMX adapters.
- More than one DMX universe.
- Moving heads: pan and tilt that follow the music, with limits.
- LED bars and pixel lights, with each section as its own light.
- Philips Hue, Nanoleaf and WLED alongside DMX.
- Find Art-Net boxes on the network automatically.

## Music

- Listen only to Spotify, so notification sounds don't affect the beat.
- Spot the build-ups and drops, and save the biggest looks for them.
- Tap tempo, for when the beat is hard to hear.
- Use a microphone or line input, for DJ mixers and live bands.
- A timing slider, for Bluetooth speakers that play late.
- Follow Spotify playing on another device. Spotify's own service needs a sign-in and a Premium account for this.

## Shows

- Groups, such as front and back, with different effects.
- Saved scenes on number keys.
- A look for each playlist.
- Strobe, off by default, with a photosensitivity warning.
- Run from the notification area and start with Windows.
- MIDI controllers and Stream Deck.

## Everyday use

- Export and import settings.
- Undo.
- A live view of the DMX channel values, to help with setting up.
- More languages.
