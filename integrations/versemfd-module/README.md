# StarPanel module for VerseMFD

A [VerseMFD](https://mfd.verseguide.com) module that lets VerseMFD feed StarPanel's physical
touchscreens. Today it forwards the values of VerseMFD's own **VerseGuide** module (location card,
directions, heading guide, sunrise and sunset) to the StarPanel bridge, which shows them on the
panels' MSN page as a VerseGuide card.

How the data moves, all on your PC: VerseGuide Desktop → VerseMFD's VerseGuide module → this module
→ `ws://127.0.0.1:2955` → the StarPanel bridge → the panels over USB. Nothing goes to the internet
or to other players. The module runs no game actions and presses no keys.

## Install

1. Copy the `starpanel` folder into VerseMFD's modules folder (the **Your modules folder** button on
   VerseMFD's Add-ons tab opens it), then restart VerseMFD.
2. On the Add-ons tab, click **Review** on "StarPanel touchscreens" and **Allow and start**.
3. Start a development build of the bridge (`--features verseguide-dev`, or
   `starpanel-bridge-verseguide-dev.exe`) with `--versemfd` (and `--versemfd-port` if 2955 is taken; set the same port in
   the module's settings).

The module asks for: telemetry limited to `plugins.verseguide` (the VerseGuide module's values),
the network address `127.0.0.1:2955`, and publish (its own `connected` value).

## Status

Waiting on VerseGuide: its data is under the verseguide.com terms, so this module isn't shared on
VerseMFD's Marketplace until VerseGuide says yes.
