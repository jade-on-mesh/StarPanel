# StarScreen module for VerseMFD

A [VerseMFD](https://mfd.verseguide.com) module that lets VerseMFD feed StarScreen's physical
touchscreens. Today it forwards the values of VerseMFD's own **VerseGuide** module (location card,
directions, heading guide, sunrise and sunset) to the StarScreen bridge, which shows them on the
panels' MSN page as a VerseGuide card.

How the data moves, all on your PC: VerseGuide Desktop → VerseMFD's VerseGuide module → this module
→ `ws://127.0.0.1:2955` → the StarScreen bridge → the panels over USB. Nothing goes to the internet
or to other players. The module runs no game actions and presses no keys.

## Install

1. Copy the `starscreen` folder into VerseMFD's modules folder (the **Your modules folder** button on
   VerseMFD's Add-ons tab opens it), then restart VerseMFD.
2. On the Add-ons tab, click **Review** on "StarScreen touchscreens" and **Allow and start**.
3. In StarScreen, open **Options**, turn on **VerseGuide through VerseMFD** and
   click **Save** (or start the bridge with `--versemfd`). If port 2955 is taken, set another in
   **Module port** and the same one in the module's settings.

The module asks for: telemetry limited to `plugins.verseguide` (the VerseGuide module's values),
the network address `127.0.0.1:2955`. It publishes nothing; its status line in VerseMFD says what it's doing.

## Status

VerseGuide (LordSkippy) has said VerseGuide's data may reach StarScreen through this module, reviewed
on VerseMFD's Marketplace, limited to `plugins.verseguide` and `127.0.0.1:2955`.

To test before review: request access at mfd.verseguide.com/#/marketplace/access. StarScreen's
package then gets an exemption to receive `plugins.verseguide` values, and test builds are signed on
mfd.verseguide.com with a 7-day certificate tied to your Citizen handle. Once it works, share it at
mfd.verseguide.com/#/marketplace/share for review; submitted, the exemption becomes permanent. VerseGuide's maps are made from CIG's game data
and aren't to be shared: StarScreen draws its own chart and only links to verseguide.com.
