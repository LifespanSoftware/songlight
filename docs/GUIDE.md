# SongLight guide

Everything SongLight does, with pictures of the app. The pictures use made-up songs. For lights that run without a PC, see [SongLight Box](BOX.md).

## Getting started

Install SongLight and tell it about your lights. You can look round first: with nothing plugged in, the lights show on screen.

### Install it

Download [SongLight-Setup.exe](https://github.com/LifespanSoftware/songlight/releases/latest/download/SongLight-Setup.exe) and open it. It needs 64-bit Windows 10 (version 1809 or later) or Windows 11, and no administrator password.

The app isn't code-signed yet, so Chrome or Windows may warn about it. To check that your download is the real one, compare its SHA-256 with `SHA256SUMS.txt` on the [release page](https://github.com/LifespanSoftware/songlight/releases/latest).

### Say how your lights are connected

The first time SongLight opens, it asks how your lights are connected. Choose **USB adapter**, **Network box**, or **Nothing yet** to try it with lights on the screen.

![The first step of setting up, asking how the lights are connected](images/setup.webp)

### Say what lights you have

Choose how many lights there are and how many channels each one uses. The light's manual or display says, for example 7CH. SongLight then shows the number to set on each light, using the buttons and display on its back. It may show as A001 or d001.

### Check they work

Press each light on the screen. That light should turn white for a moment while the others go dark. If one doesn't, press **No, help me** and SongLight suggests what to try.

To do this again later, open **Settings**, then **Lights**, and press **Set up step by step**.

## Lights that follow your music

SongLight takes colours from each song's cover and moves the lights to the beat. There's nothing to sign in to.

### Play a song

Play music on the PC, in Spotify or any other player that Windows shows media controls for. **Home** shows the song, its colours and what your lights are doing.

![Home, with five lights following a song](images/home.webp)

The sound has to play through this PC, because that's how SongLight hears the beat. Nothing is recorded or sent anywhere.

### Choose an effect

**Smart** follows the music by itself: gentle for quiet parts, livelier for busy ones. Or pick one of the ten others, such as Wave, Chase or Sparkle. Change **Beat strength** and **Speed** on **Show**.

### Change a song's colours

Press a colour under the song to change it. SongLight remembers it for that song.

### Follow a different player

SongLight follows Spotify first, then whatever else is playing. To follow just one player, open **Settings**, then **Connection**, and choose it beside **Follow**.

### If the lights change too early

Bluetooth speakers play a little late. In **Settings**, **Connection**, move **Lights wait for the sound** until the lights match the beat.

## Light shows and colours

Ready-made shows for a party or a quiet evening, with or without music.

### Play a light show

On **Show**, press **Light shows** and pick one. Party shows keep to the beat. Calm ones, such as Ocean and Candlelight, drift at their own pace.

![The Disco light show, with a different colour on each light](images/light-shows.webp)

### Make your own

Press **Make your own**. Give the show a name, choose how it moves, then its colours. The lights change as you do it. Moves on the beat can take turns, and with **Different for each light** every light has its own colours. Press **Done**, and your show is listed first, under **Yours**.

![Making a light show, choosing its moves and colours](images/make-your-own.webp)

### Set a colour

Press **Colour** to keep the lights on one colour. It sets them all, or click a light at the top to colour just that one.

![Colour mode, with each light a different colour](images/colour.webp)

### Turn the lights off quickly

Press **Blackout** at the top of any page, or the B key. Press it again to bring the lights back.

## DJ

SongLight can mix your own music into one long set, with the beats matched and the lights in step.

### Choose your music

On **DJ**, choose a style: Clubbing, House party or Chill. Then choose a folder of music files (MP3, FLAC, WAV, M4A, AAC or OGG), or **Jellyfin server** to use music on your own [Jellyfin](https://jellyfin.org) server. Your files are only read, never changed.

### Start the mix

Press **Start the mix**. SongLight listens to each song once to learn its speed and key, then blends them together. **Next song** moves on early.

![A mix playing, with the next song and the rest of the list](images/dj.webp)

### Choose what's next

Open **Songs** and press **Play next** beside one. It blends in after the song that's playing.

### Add DJ tags

A DJ tag is a sentence or a sound file with its own button, such as "Happy birthday". Add them in **Settings**, under **DJ tags**. They play over music from any player except Spotify, whose rules don't allow it, and can play by themselves as songs change.

### Fill a Spotify playlist

DJ can also fill a private playlist in your Spotify account, and Spotify plays it. You need Premium and your own free client ID from [Spotify's developer page](https://developer.spotify.com/dashboard). The DJ page walks you through it.

## Your phone

Work the lights from an Android phone on the same Wi-Fi.

### Get the app

On the PC, open **Phone** and point your phone's camera at the code. It opens [songlight.tavvi.app/download](https://songlight.tavvi.app/download), which always has the newest version. Press **Download for Android**, then open the file. Android asks you to allow installs from your browser the first time. The app needs Android 8 or later. There is no iPhone app.

![The Phone page, with the code that opens the download page](images/phone.webp)

### Pair it

Turn on **Let paired phones control the lights**. If Windows asks about network access, allow private networks. In the app, choose your PC and type the six numbers it shows. The code works once.

### Control the lights

The app has the same effects, light shows and colours as the PC. It also starts, skips and stops the DJ.

![The Android app following a song](images/android-automatic.webp)

![Light shows in the Android app](images/android-light-shows.webp)

### Follow the phone's music

Turn on **Lights follow what this phone plays**. Android needs notification access for that, because it is the only way an app can see the current song. SongLight never reads your notifications. The phone listens to the beat with its microphone and sends only how loud the sound is.

## Settings

### Set each light's number

**Settings**, **Lights** lists every light with its address and channels. Set the light itself to the same address. **Test** turns one white. If its colours are wrong, press **Channels** and change their order.

![The list of lights, with their addresses and channel layouts](images/lights.webp)

### Choose the connection

**Connection** finds USB adapters by itself and Art-Net boxes when you press **Search the network**. SongLight works with Open DMX USB, Enttec DMX USB Pro, Art-Net and sACN. uDMX adapters aren't supported.

![The Connection page, with Art-Net chosen](images/connection.webp)

### Arrange Home

On **Home**, press **Customise** to choose what it shows, in what order and how wide. **Put back the usual page** undoes it all.

![Arranging the parts of the Home page](images/customise-home.webp)

### Use a second screen

Plug a TV or projector into the PC, then open **Settings**, **Second screen** to loop a GIF, video or picture on it. A video's own sound isn't played. SongLight can't check videos for flashing, so choose carefully if anyone there may be sensitive to it.

### Lock the settings

**Lock** guards Settings with a PIN or Windows Hello. It's there to prevent accidents: anyone signed in to the PC could still delete SongLight's settings file.

### Control Jellyfin players

On **Jellyfin**, connect to your own server with a short code. You can then find and play music on any Jellyfin player signed in as you, such as a TV or a browser. The lights only follow music that plays through this PC.

## When something goes wrong

SongLight keeps a list of errors on your PC, phone or SongLight Box. Send it to Lifespan Software, who make SongLight, and it helps them find and fix the problem.

### Send an error report

1. On the PC, open **About** and press **Report a problem**. In the Android app, it's under **About** at the bottom. On a SongLight Box, it's under **Errors** on the setup page.
2. Say what you were doing, if you can. Add your email address if you'd like a reply.
3. Read what will be sent, then press **Send to Lifespan Software**.

You get a reference number. Keep it if you want to ask about the report later. If it can't be sent, press **Copy** on the PC and paste it into [Contact us](https://songlight.tavvi.app/contact).

![The Errors part of About, showing the report before it's sent](images/errors.webp)

### What's in the list

Each line has the time (in UTC), the part of SongLight and what went wrong. The same error again adds to its count. A report also has SongLight's version, your Windows, Android or box system version, and how the lights are connected.

Passwords, sign-in codes, email addresses, network addresses and your Windows user name are taken out before a line is written down. On the PC, an error may name a music file that wouldn't open. See the [privacy policy](https://songlight.tavvi.app/privacy).

### What happens to a report

Nothing is sent unless you press the button. Reports are checked for faults in SongLight, and a person approves every fix before it goes into a new version.

### Find or clear the list

On Windows the list is a text file, `%APPDATA%\SongLight\errors.log`. On a SongLight Box it's `errors.log`, beside its settings. It keeps the newest 150 errors. **Clear the list** empties it.
