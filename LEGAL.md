# Notices

<img src="assets/community/MadeByTheCommunity_Black.png" alt="Made by the Community" width="96" align="right">

**Made by the Community.** This is an unofficial Star Citizen fan project, not affiliated with the
Cloud Imperium group of companies. All content in this project not authored by its host or users
are property of their respective owners. The official site is
[robertsspaceindustries.com](https://robertsspaceindustries.com).

This project is unofficial and independent. It is neither endorsed nor supported by Roberts Space
Industries or Cloud Imperium Games.

Star Citizen®, Squadron 42®, Roberts Space Industries® and Cloud Imperium® are registered
trademarks of Cloud Imperium Rights LLC. StarScreen is a tool *for* Star Citizen; it uses no CIG
logos or game artwork, and its maker themes are original drawings, not copies of the game's.

The "Made by the Community" logo (`assets/community/`) is Cloud Imperium's fan logo, shown
unaltered (only scaled) as RSI's Star Citizen Fankit and Fandom FAQ asks of fan works. It is not
covered by StarScreen's MIT licence.

## Star Citizen SDK

The bridge connects to the game through the Star Citizen SDK's telemetry crates, under the Star
Citizen Developer Terms and Licence. Their licence, notice and trademark guidance are in
[`licenses/starcitizen-sdk/`](licenses/starcitizen-sdk/) and ship with every release. StarScreen
does not change the SDK.

What those terms mean here:

- **Free.** StarScreen and all its features are free: no fees, ads, sponsorship, paywalls or paid
  bundles. It accepts no donations.
- **Telemetry stays on your PC** and the panels plugged into it. Nothing is sold, pooled across
  players or used to track anyone. Optional features that reach the internet send no telemetry:
  trade prices are downloaded and matched on your PC, ship models are downloaded once by you, and
  update checks ask GitHub only for the newest release.
- **You press, the game acts.** A panel sends a game action only when you touch it. Panels update by
  themselves from telemetry, but an update never triggers a game action.

## What it does, its limits and your data

StarScreen shows Star Citizen's telemetry on ESP32 touchscreens connected to your PC by USB, and
sends the game actions you touch on them. It reads the game's telemetry on this PC (127.0.0.1)
and, only if you turn the option on, the game's Game.log. It keeps flight recordings in
`%LOCALAPPDATA%\StarScreen\flights` until you delete them, and its log in
`%LOCALAPPDATA%\StarScreen`. Limits: it shows only what the game reports, hits and EMP are
worked out from shield, hull and power changes, and the game's telemetry has no targets.

**Support and privacy questions:** [github.com/jade-on-mesh/StarScreen/issues](https://github.com/jade-on-mesh/StarScreen/issues).

## Other projects StarScreen uses or works with

LVGL (MIT), LovyanGFX (FreeBSD), Arduino-ESP32 (LGPL-2.1), espflash (MIT/Apache-2.0); fonts
Orbitron, Exo, Antonio, Titillium Web, Kode Mono, Sofia Sans and Audiowide (SIL OFL 1.1). Trade
data: UEX (uexcorp.space). Ship models: FleetYards.net. Wingmates: Starglance (MIT). VerseGuide's
data is not used by releases (see the README).
