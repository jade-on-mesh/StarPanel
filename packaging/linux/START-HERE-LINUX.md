# StarScreen for Linux

StarScreen is an unofficial Star Citizen fan project. It is not affiliated with the Cloud Imperium
group of companies, and is neither endorsed nor supported by Roberts Space Industries or Cloud
Imperium Games.

## Install

```sh
tar xzf StarScreen-linux-x86_64.tar.gz
cd StarScreen
./install.sh              # copies StarScreen to ~/.local/opt/StarScreen and adds it to your app menu
sudo ./install.sh --udev  # once: lets you open panels' USB ports without root
```

Then open **StarScreen** from your app menu. It opens a window with the same tabs as on Windows:
Status, Flash a panel, Options, Updates, Notices and Log. The window is a Chromium-family browser
(Chromium, Chrome, Brave, Edge or Vivaldi) in app mode when you have one, otherwise your
default browser.

You can also run it without installing: `./StarScreen` from this folder. The command-line bridge
is `./starscreen-bridge --help`.

## Star Citizen under Wine

Star Citizen runs on Linux through Wine (for example with the LUG helper or Lutris). The game's
telemetry service listens on your computer's own network, so StarScreen connects to it like it
does on Windows. Nothing runs inside Wine.

1. In the game, turn on **Game Telemetry** under Options > Comms, FOIP, VR & Head Tracking.
2. StarScreen reads the passphrase from your game profile. It looks in the usual Wine prefixes:
   `$WINEPREFIX`, `~/Games/star-citizen` (the LUG helper's and Lutris' default), other folders in
   `~/Games`, Bottles, Steam's compatdata and `~/.wine`.
3. If your game is somewhere else, set **Options > Game > Game folder** to your Wine prefix (the
   folder with `drive_c`) or to the `StarCitizen` folder inside it.

The game log (for mission and combat events) and Starglance's key are found in the same prefixes.

## Panels over USB

- Without the udev rule, a panel's port says *permission denied*. Run `sudo ./install.sh --udev`
  and plug the panel in again. (Joining the `dialout` group works too; on Arch it's `uucp`.)
- On some distros `brltty` grabs CH340 serial chips, which many CrowPanels use, so the port
  disappears a second after you plug in. Removing brltty fixes it.
- Ports are named `/dev/ttyACM0` (boards with native USB) or `/dev/ttyUSB0` (CH340 and CP210x
  chips).

## What's different from Windows

- **Voice commands** use Windows' speech recognizer, so they're Windows-only for now. Spoken
  warnings work if you have `speech-dispatcher` (`spd-say`) or `espeak-ng` installed.
- **Start when I sign in** adds `~/.config/autostart/starscreen.desktop`.
- Settings, logs, flights and ship models are kept in `~/.local/share/StarScreen`.
- **Updates**: StarScreen updates itself from GitHub releases, as on Windows, as long as its
  folder belongs to you (the installer puts it in `~/.local/opt/StarScreen` for that reason).

Support and privacy questions: https://github.com/jade-on-mesh/StarScreen/issues.
See NOTICES.md and the `licenses` folder for the notices and licences.
