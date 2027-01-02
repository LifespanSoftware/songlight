# Changelog

All notable changes to SongLight are written here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/). There is one version a
day at most: every change made on the same day goes under that day's version, or
the next day's if that one is already out.

## [0.1.6] - 2027-01-02

### Added

- Moving heads: give a light Pan and Tilt channels (or pick the new moving head light type) and it points somewhere new on the beat, drifting gently when there is no beat. Set how far it may turn for each light, so it never hits a wall or the ceiling.

## [0.1.5] - 2026-12-31

### Changed

- Changing the music on DJ no longer stops the mix. The song that's playing finishes, then blends into the new music.
- The code on Phone now opens songlight.tavvi.app/download, which always has the newest version for each device.

### Fixed

- In a small window, the right-hand side of pages is no longer cut off.
- Songs only just added to Jellyfin can be mixed straight away, before it has finished reading them.

### Added

- On DJ, look through your whole Jellyfin library inside SongLight, with covers: albums, playlists, artists, genres, favourites and songs. Search it, open anything to see its songs, and play them here without opening Jellyfin.
- Play any Jellyfin song on DJ now or next, or add it to your mix. A mix can be made from several albums, playlists, artists, genres and songs together.
- A Play next button beside every song in your mix on DJ, for your own files too.
- Make your own light shows. On Show, press Make your own, then choose a name, how it moves, its colours and its speed. Several movements on the beat can take turns, and your shows are listed first on Show, on Home and in the Android app.
- Lights can have different colours in a show you make. Give each light one colour to keep, or several to go through.
- A guide with pictures of every part of SongLight, on GitHub.
- A list of what goes wrong, kept on your PC, phone or SongLight Box with private details taken out. In About, press Report a problem to read it and send it to Lifespan Software. Nothing is sent unless you do.
- Links to help, contact, the privacy policy, terms and licence, in About on the PC, in the Android app and on SongLight Box's setup page.
- A page in the guide about errors: what's in the list, how to send it and what happens next.

### Try it

- On DJ, choose Jellyfin server and open an album. Press Mix this: it should start playing in SongLight with Jellyfin closed. While it plays, search for a song and press Play next: it should show as Next, and the music shouldn't stop.
- On Show, press Light shows, pick one, then press Make your own. Give it a name, press Different for each light and choose a colour for each. The lights should change as you do it. Press Done: the show should be under Yours, and still there after you close and reopen SongLight.
- In the Android app, press Light shows. The show you made should be under Yours, and pressing it should start it.
- On GitHub, open the guide from the top of the README. Each part should have pictures that match what the app shows.
- On Phone, point your phone's camera at the code. songlight.tavvi.app/download should open, and its Android button should download this version.
- Unplug the DMX adapter while SongLight is using it, then open About. The count of errors should go up. Press Report a problem: the error should be listed, with nothing private in it.
- Press Send to Lifespan Software. It should thank you and show a reference number. Try it in the Android app too, under About at the bottom.
- In About, press Contact us, Privacy policy, Terms and Licence. Each should open its page on songlight.tavvi.app.

## [0.1.4] - 2026-12-30

### Changed

- On Home, the brightness slider is now part of Automatic effects, so everything below moves up. Brightness only has a part of its own if you leave Automatic effects out.
- Home fits much more on one page. Its boxes, buttons and gaps are smaller, and when there's still too much for the window, the tallest boxes scroll inside instead of pushing the rest off the bottom.
- On Home, DJ is now part of Now playing: start or stop your mix, set its volume and see the next song in the same box. DJ only has a part of its own if you leave Now playing out.

### Fixed

- The Remove, < and > buttons work again when customising Home.

### Try it

- On Home, press Customise, then Remove on one of the parts. It should go, and you can put it back under Add more. The < and > buttons should move a part by one place.
- On Home, move the brightness slider beside Automatic effects. The lights should dim and brighten.
- Add every part to Home and make the window smaller. Boxes that don't fit should scroll when you turn the mouse wheel over them.
- On Home, press Start the mix in Now playing. It should show the song, the next one, the volume and Stop the mix.

## [0.1.3] - 2026-12-29

### Changed

- The Speed slider reaches much further. At 100%, Flow, Wave and Breathe run about eight times quicker than at 50%, and Pulse and Split change colour on every beat.
- Speed now works on Chase, Bounce, Fill and Sparkle too. With three or more lights, Chase, Bounce and Fill move twice on every beat at high speeds. No light flashes more than three times a second.
- Light shows that don't follow the beat can run up to four times their usual pace, up from double. Flickering and twinkling ones still stop at double.
- DJ tags are now set up in Settings, under DJ tags. You can have up to 12 sentences as well as your sound files.
- DJ tags play over music from any player on the PC except Spotify, not just your own mix. They can play by themselves as its songs change too.
- Party light shows no longer repeat one movement. Most change to a new one every eight bars, and all the lights hit together when the beat drops.
- Speed now works on the chases, sweeps and fills in party light shows with music playing. Slow speeds move on every other beat, and with eight or more lights, high speeds move twice on every beat.

### Added

- DJ tags: a button for every sentence and sound file. Press one and it plays over the music on the next beat, and press it again to stop it. They're on Show, on DJ and in the Android app, and you can add them to Home.
- Each DJ tag has its own colour. Change it in Settings, under DJ tags.
- Arrange Home however you like: press Customise, drag the parts around, and make each one a third, half, two thirds or the full width. The page uses the whole window, and the picture of your lights grows or shrinks to fit.
- Eleven more light shows: Rave, Eighties, Latin, Comet, Sunrise, Forest, Lava lamp, Storm, New Year, Winter and Carnival.
- Second screen: loop a GIF, video or picture on a TV or projector plugged into the PC, and give each DJ tag its own to show while it plays. Set it up in Settings, under Second screen.
- Jellyfin page: see what's playing on your Jellyfin players, such as a browser, a TV or a phone, and play, pause, skip, shuffle, repeat, move through the song and change the volume. Find a song, artist, album or playlist, then play it now, next or after everything else. You can add the controls to Home too.

### Fixed

- The title bar stays dark whatever colour Windows uses, so the minimise, maximise and close buttons show clearly when you point at them. This needs Windows 11.

### Try it

- Play dance music, open Show, choose Light shows and pick Club. After about eight bars the lights should change from a chase to swapping colours, then later open out from the middle.
- Pick Comet, then Storm. One should glide across with a tail, and the other should flash like lightning now and then.
- Play a song, open Show and choose Automatic with Flow. Move Speed from 50% to 100%: the colours should change much quicker.
- Choose Pulse with Speed at 100%. The colour should change on every beat.
- With three or more lights, choose Chase. At 50% the light moves once a beat, and at 100% twice.
- In Settings, open DJ tags and add a second sentence and a sound file. Open Show, play music in a browser, and press each button: it should play, light up in its own colour, and stop when pressed again.
- In Settings, under DJ tags, press the coloured square beside a tag and choose another colour. Its button should change on the PC and in the Android app.
- On Home, press Customise. Drag a part next to another, set both to 1/2, and press Done. Make the window bigger and smaller: the parts should stay side by side and your lights should fill the space left.
- In the Android app, scroll to DJ and tap a tag. It should play on the PC.
- Open Jellyfin in a browser and SongLight's Jellyfin page beside it. Find an album and press Play: the browser should start it. Then try Pause, Next, the volume, and Play next on another song.
- Plug in a TV or projector, hold the Windows key, press P and choose Extend. In Settings, open Second screen, choose a GIF or video under All the time, pick the screen and tick Show the second screen. It should fill that screen and loop.
- On Second screen, choose a different GIF beside one of your tags, then press that tag's button. Its GIF should take over for at least four seconds, then the loop should come back.
- In Settings, under DJ tags, tick Also play one by itself as songs change and choose Every song. Skip to another song in a browser or music player, but not Spotify: a tag should play a few seconds later.

## [0.1.2] - 2026-12-28

### Added

- Light shows: 17 ready to play, from Disco, Club and Neon to Ocean, Candlelight and Fireworks. Party shows move to the beat, and all of them run without music too. Pick one on Show, or in the Android app.
- A step-by-step guide for new people. It opens the first time you start SongLight, asks how your lights are connected and which kind they are, shows the number to set on each light, then tests them. Open it again with Set up step by step, under Lights in Settings.
- Six more effects in Automatic: Wave, Breathe, Bounce, Fill, Sparkle and Burst. They are in the Android app too.
- Connection, in Settings, lists the USB adapters plugged into this PC, and finds Art-Net boxes when you press Search the network. Press Use to change to another one at any time.
- DJ: choose a folder of music files and SongLight mixes them into one long set by itself. It works out each song's speed, key and energy, picks an order that builds through the night, and blends each song into the next with the beats matched. Songs that can't be matched get a simple fade. It has three styles: Clubbing, House party and Chill.
- Jellyfin: DJ can mix music from your own Jellyfin server. Connect with a short code, then choose a playlist, an album or your whole library.
- The lights follow the mix exactly, and build up in the bars before a drop.
- Play, pause and skip on Show, for Spotify, your own mix or any other player on this PC.
- Spotify playlists: DJ can fill a new private playlist in your Spotify account with songs for the style you choose. It needs Spotify Premium and a short, one-time setup.
- Home: a page you arrange yourself. Press Customise to choose its parts, such as your lights, the song, effects, light shows, colours and DJ, and put them in any order.
- A lock for Settings, with a PIN or Windows Hello, so nobody changes your lights or connection by accident.
- Music buttons in the Android app: start and stop the DJ, play, pause and skip, and set its style and volume. They work Spotify and other players on the PC too, or the phone's own player while the lights follow the phone.
- A timing slider for speakers that play late, such as Bluetooth ones. The lights wait up to a second, so they land on the beat you hear. It's in Settings under Connection, and in the Android app.
- DJ tag: SongLight says a few words of your choice, such as your DJ name, as one song blends into the next. The music dips under it. Pick a Windows voice, or add tags you already have as sound files and they play in turn. Choose how often, and press Say it now on the PC or in the Android app.
- SongLight Box: run the lights from a Raspberry Pi, with your USB DMX adapter plugged into it and no cable to the PC. Write one file to a memory card, plug it in, and set it up from your phone. It plays every effect and light show without a PC, and makes its own Wi-Fi when there is none.
- SongLight Box for Proxmox: one command makes a small container with the USB DMX adapter passed through to it. It keeps working when the adapter is unplugged and put back.
- SongLight on the PC finds a SongLight Box under Search the network, and runs its lights over Wi-Fi when you press Use.
- A QR code on the PC's Phone page. Point your phone's camera at it to download the newest Android app.

### Changed

- Smart listens more closely. It tells quiet, steady and lively parts of a song apart, marks the beat coming back after a break with a Burst, changes effect on the beat, and gives each song its own order.
- SongLight works out for itself whether a USB adapter is an Open DMX or a DMX USB Pro, and notices when one is plugged in or taken out.
- Lights and Connection are now in Settings, and SongLight opens on Home.

### Fixed

- Changing to another adapter or box turns off the lights on the one you leave. They used to stay on their last colour.
- The Android app could freeze when you opened another app, so Android closed it and the lights stopped following your phone. It also uses less battery now, as it only draws the lights when they can be seen and are changing.

### Try it

- In Automatic, choose Smart and play a song with a quiet part and a big drop: the effect named after Now changes with the music, and shows Burst when the beat comes back.
- Try Wave, Bounce, Fill, Sparkle and Burst: each looks different. Pick one in the Android app too.
- In Settings, open Connection and plug in your USB adapter: it appears within a few seconds. Press Use: the lights work, and it says Open DMX USB or DMX USB Pro.
- With two adapters, or an adapter and an Art-Net box, press Use on the other one: its lights come on and the first ones go dark.
- On Show, press Light shows, then Disco with nothing playing: the lights change colour at a steady pace. Play a song: they change on its beat.
- Pick Ocean: slow waves of blue and turquoise, and the Beat strength slider goes away.
- In the Android app, press Light shows and pick Candlelight: the lights flicker orange, and the PC shows Candlelight chosen.
- In Settings, open Lights, press Set up step by step and go through it without changing the lights: your lights, names and colours are still there afterwards.
- In the guide's last step, press Test on a light: only that light turns white.
- On DJ, press Choose a music folder and pick one with at least two songs: they are counted as SongLight listens to them, and Songs shows each one's speed and key.
- Press Start the mix: music plays, and the lights on Show take its colours and move on its beat.
- Press Next song: within a few seconds the next song blends in without the beat stumbling.
- Press Pause, then Play: the music stops and carries on from the same place.
- Press Stop: the music fades out.
- Play a song in Spotify and press Pause, Play, Next and Back on Show: Spotify does each one.
- On DJ, open Set up Spotify, follow the steps, then press Make playlist and agree in your browser: a private playlist called SongLight Clubbing appears in Spotify.
- Press Start the mix while Spotify is playing: the button is greyed out and asks you to pause Spotify first.
- On Home, press Customise, add DJ, move it to the top and press Done: it shows first, and is still there after closing and opening SongLight.
- In Settings, open Lock, save a PIN and press Lock now: Settings asks for it, a wrong PIN is refused, and the right one opens it.
- Turn off the PIN and press Turn on Windows Hello: Windows checks it's you, and asks again after Lock now.
- On DJ, press Jellyfin server, type your server's address and press Connect: a six-digit code appears. Type it into Jellyfin under Quick Connect: SongLight says it's connected.
- Press Choose music, pick a playlist, then Start the mix: songs from the server play and blend.
- In the Android app, press Start the mix, then Pause, Play, Next and Stop: the PC does each one, and the app shows what's next.
- Play a song in Spotify on the PC and press Pause and Next in the Android app: Spotify does each one.
- With Pulse chosen and a song playing, move Lights wait in the Android app to 0.50 s: the lights fall behind the beat. Put it back to 0.00 s: they match again.
- On DJ, turn on DJ tag, type your DJ name and press Say it now: a voice says it. Start the mix and press Next song: it's said as the next song comes in, with the music quieter under it.
- Choose Play my own tags, press Add tags and pick two short sound files, then press Say it now twice: each one plays. Remove takes one off the list, and your original file is still there.
- Write SongLight-Pi.img.xz to a memory card with Raspberry Pi Imager, put it in the Pi and turn it on: within three minutes your phone can join a Wi-Fi called SongLight, password songlight, and it offers the setup page.
- On that page, choose a PIN, then your Wi-Fi: the SongLight Wi-Fi goes away, and the Android app finds SongLight Box on your own Wi-Fi.
- On Proxmox, run the command from docs/BOX.md: it ends with an address, and that page shows your DMX adapter in use.
- On the setup page, set up your lights and press Test on one: only that light turns white.
- In the Android app, choose the box, press Open the box's setup page, then Pair a phone, and type the code: Light shows and Colour work with the PC turned off.
- Unplug the adapter from the box and plug it back in: the lights come back by themselves.
- On the PC, in Settings, open Connection, press Search the network, then Use beside the box: the PC's lights play through it. Close SongLight: the lights go dark, and Blackout in the Android app brings them back.
- On the PC, open Phone and point an Android phone's camera at the code: the newest SongLight app downloads, and opens to install.

## [0.1.1] - 2026-12-27

### Added

- Choose which music app the lights follow: Spotify first, whatever is playing, or only the one you pick, such as Apple Music, VLC or a browser. Pick it under Follow on Connection. The song panel shows which app it is following.
- SongLight for Android. Control the lights over Wi-Fi from a phone: colours, brightness, effects and Blackout. Turn it on under Phone, then type the code the PC shows.
- Lights can follow the music playing on the phone, from Spotify and other players, with the screen off too. The phone hears the beat with its microphone, and the sound never leaves it.

### Try it

- Play something in another player with Spotify open, then choose Whatever is playing under Follow on Connection: the lights change to that player's colours.
- Choose Only for one app, then play a song in a different one: the lights ignore it.
- Open Phone on the PC, turn it on and press Pair a phone. In the Android app, choose the PC and type the code: it connects, and the PC lists the phone as Connected.
- On the phone, choose Colour and drag across the colours: the lights follow your finger.
- On the phone, turn on Lights follow what this phone plays, then play a song: its title and colours appear on the PC. Turn the screen off and skip: the lights still change.
- On the PC, press Remove beside the phone: the app says it needs pairing again.

## [0.1.0] - 2026-12-26

### Added

- Automatic mode: takes colours from the cover of the song playing in Spotify and moves the lights to the beat. No Spotify sign-in is needed.
- Your own colours for a song, remembered for next time.
- Colour mode, for all lights or one at a time.
- Flow, Pulse, Chase and Split effects, and Smart, which picks one to suit the music. Beat flashes are limited to three a second.
- Lights of any channel layout, mixed freely, with ready-made layouts from 3 to 8 channels and a warning when addresses overlap.
- DMX through Open DMX USB, Enttec DMX USB Pro, Art-Net and sACN, plus an on-screen preview.
- Blackout button and B key. Lights go dark when the app closes.
- Windows installer that needs no administrator password.
- Free to use, change and share under the MIT licence.
- About page with the version, copyright and links.
- Automatic updates. SongLight checks for a new version, downloads it in the background and installs it when you close the app, never during a show. About shows what's new and lets you update now, only be told, or turn it off.

### Try it

- Play a song in Spotify on the same PC: its cover, title and colours appear, and the lights on screen move to the beat.
- Skip to another song: the colours change within a few seconds.
- Set up one 4-channel and one 8-channel light on Lights and press Test on each: only that light turns white.
- Open About: it shows version 0.1.0 and LifespanSoftware.com opens the website.
- On About, under Updates, press Check now: it says you have the newest version. After a later release, close SongLight and open it again: About shows the new version.
