SONGLIGHT
DMX colour control for Windows that follows the song playing in Spotify.
Needs 64-bit Windows 10 (version 1809 or later) or Windows 11.

START
1. Open SongLight from the Start menu. (Using the zip instead of the
   installer? Unzip it and open SongLight.exe.)
   The app is not code-signed, so Windows may show a blue SmartScreen warning.
2. Play a song in the Spotify app on the same PC. The lights on screen change
   to the song's colours. This works before any DMX is connected.

LIGHT SHOWS
On Show, press Light shows and pick one. They run with or without music. To make
your own, press Make your own, then choose how it moves and its colours. Each
light can have different ones.

DJ
On DJ, choose a folder of music files and press Start the mix. SongLight blends
the songs into one long set, with the lights in step. Music on your own
Jellyfin server works too: look through it or search it, then mix an album or play
a song now or next. DJ can also fill a playlist in your Spotify account.

JELLYFIN
On Jellyfin, connect to your own server, then find music and play it on any
Jellyfin player that's open and signed in as you. Pause, skip and change the
volume from there too.

SECOND SCREEN
Plug in a TV or projector, then open Settings, Second screen to loop a GIF or
video on it. Each DJ tag can show its own while it plays.

CONNECT YOUR LIGHTS
SongLight guides you the first time it opens. To see the guide again, press
Set up step by step in Settings, Lights. To do it yourself, open Settings:
1. Connection: press Use beside your adapter. For an Art-Net box, press
   Search the network first. If yours isn't listed, choose its type and its USB
   port or address below the list.
   Simple FTDI USB cables: Open DMX USB.   Enttec Pro: DMX USB Pro.
   uDMX adapters are not supported.
2. Lights: give each light the same start address and channel layout as
   the light itself. The manual lists the channels.
3. Press Test to turn one light white. If the colours are wrong, open Channels
   and change the order. If it stays dark, its dimmer or strobe channel may
   need a different Fixed value.

CONTROL IT FROM AN ANDROID PHONE
1. Open Phone, turn it on, and allow private networks if Windows asks.
2. Install SongLight-Android.apk on the phone from the releases page below.
3. On the same Wi-Fi, choose this PC in the app and type the code shown.
4. The app also starts and stops the DJ, and skips songs on the PC.

WITHOUT A CABLE TO THE PC
A Raspberry Pi or Proxmox server can hold the DMX adapter, and this PC reaches
it over Wi-Fi. See docs/BOX.md at the address below.

GOOD TO KNOW
- Press Customise on Home to choose what it shows.
- To stop accidental changes, open Settings, Lock and set a PIN or use
  Windows Hello.
- Change a colour under a song and it is kept for that song.
- To follow another music app, choose it under Follow in Settings,
  Connection.
- The sound must play through this PC. If Spotify is playing on a phone or
  speaker, the beat cannot be heard.
- Bluetooth speakers play a little late. Move "Lights wait for the sound" in
  Settings, Connection until the lights match the beat.
- Beat flashes are limited to three a second. Lower Beat strength for a
  gentler show.
- B turns blackout on and off.
- New versions install when you close SongLight. Change this on About.
- Settings are in %APPDATA%\SongLight\settings.json

SOURCE CODE AND UPDATES
https://github.com/LifespanSoftware/songlight

Free to use, change and share under the MIT licence (LICENSE.txt).
Copyright 2026 LifespanSoftware.com   https://lifespansoftware.com/
