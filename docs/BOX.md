# SongLight Box

A small computer that your USB DMX adapter plugs into, with no screen or keyboard. It runs the lights by itself, and you work it from the Android app. SongLight on a PC can run its lights over Wi-Fi too. It can be:

- a **Raspberry Pi** 3, 4, 5 or Zero 2 W
- a **container on Proxmox**
- any other computer or virtual machine with 64-bit Debian, Ubuntu or Raspberry Pi OS

It works with Open DMX USB cables (FTDI chip) and Enttec DMX USB Pro.

## Raspberry Pi

You need a memory card of 8 GB or more, and a USB charger for the Pi. A Zero 2 W also needs an adapter lead for the USB plug.

1. Download `SongLight-Pi.img.xz` from the [newest release](https://github.com/LifespanSoftware/songlight/releases/latest).
2. Open [Raspberry Pi Imager](https://www.raspberrypi.com/software/), choose your Pi, then **Use custom** and the file, then your memory card. Write it.
3. Put the card in the Pi, plug in your DMX adapter, then the power. The first start takes a few minutes.
4. On your phone, join the Wi-Fi called **SongLight**. Its password is **songlight**. Your phone offers to sign in: that opens the setup page. If it doesn't, go to `http://10.42.0.1` in a browser.
5. Choose a PIN, then your own Wi-Fi and its password. The SongLight Wi-Fi goes away. If it comes back after a minute, the password didn't work, so try again.

On a network cable you can skip the Wi-Fi: open `http://songlight.local` on the same network.

Away from home, or if your router is off, the Pi makes the SongLight Wi-Fi again after about a minute. Join it and the app works as usual. When nobody is using it, it looks for your own Wi-Fi every few minutes.

## Proxmox

Needs Proxmox 8.2 or later. Plug the DMX adapter into the server, open that server's **Shell**, and run:

```bash
bash -c "$(curl -fsSL https://github.com/LifespanSoftware/songlight/releases/latest/download/songlight-box-proxmox.sh)"
```

It makes a small Debian container and ends with the address of the setup page. The adapter is passed through in a way that survives unplugging it, and the container starts without it. In a cluster, run it on the server the adapter is plugged into, and leave the container there.

To choose for yourself, put any of these before `bash`: `ID=120`, `STORAGE=local-lvm`, `TEMPLATES=local`, `BRIDGE=vmbr0`, `ADDRESS=192.168.1.50/24 GATEWAY=192.168.1.1`.

**In a virtual machine:** make a Debian one, then in Proxmox open its **Hardware** and choose **Add**, **USB Device**, **Use USB Vendor/Device ID**, and your adapter (usually `0403:6001`). Then follow the next part inside it. An adapter can belong to a virtual machine or a container, not both.

## Another computer

On 64-bit Debian, Ubuntu or Raspberry Pi OS:

```bash
curl -fsSL https://github.com/LifespanSoftware/songlight/releases/latest/download/songlight-box-install.sh | sudo bash
```

## Set up the lights and your phone

1. On the setup page, the adapter is used by itself if it's the only one. Under **Lights**, say how many you have and what they use, then set each light to its number. **Test** turns one white.
2. In the SongLight app, choose the box. Press **Open the box's setup page**, then **Pair a phone** there, and type the code into the app.
3. To follow the music, turn on **Lights follow what this phone plays** in the app. The box has no speakers, so the DJ stays on the PC.

## From the PC

In **Settings**, open **Connection**, press **Search the network**, then **Use** beside the box. The PC runs the lights while SongLight is open there. The lights and their numbers come from the PC's own settings. When you close it they go dark; press **Blackout** in the Android app, or **Turn the lights back on** on the setup page, to bring the box's own show back.

Other lighting programs can use it too, as an Art-Net box.

## Good to know

- **Forgot the PIN?** On a Pi, put an empty file called `reset-pin` on the memory card's small drive, using a PC, and start the Pi again. Elsewhere, run `sudo songlight-box reset-pin` (on Proxmox, `pct exec 120 -- /usr/local/bin/songlight-box reset-pin` with your container's number).
- **Updates** to SongLight install by themselves overnight. The Raspberry Pi system underneath isn't updated by itself, so that pulling the plug stays safe. Writing a new image to the card now and then brings it up to date.
- **Who can use it:** only devices on your own network. The setup page needs the PIN, and phones need a code. Art-Net has no password, so any device on your network could send it colours. The setup page isn't encrypted, as no box at home can have a certificate that browsers trust, and the SongLight Wi-Fi has a password everyone knows. Use a PIN you don't use elsewhere.
- **Something wrong?** The setup page keeps a list of errors, under **Errors**. Press **Report a problem** to read it and send it to Lifespan Software. The box needs to be online for that. `journalctl -u songlight-box` shows what it has been doing. On the Pi image nobody can sign in unless you add a user, as [Raspberry Pi explains](https://www.raspberrypi.com/documentation/computers/configuration.html#configuring-a-user).
