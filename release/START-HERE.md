# StarScreen: start here

1. In Star Citizen: **Options › Comms, FOIP, VR & Head Tracking** › turn on **Game Telemetry**
   (and **Game Telemetry Actions** for the buttons). Keep Local Services Access on Local Only.
2. Double-click **StarScreen.exe**. Its window opens.
3. New board? Plug it in by USB and use **Flash a panel**: pick its port, check the board, press
   Flash. That's all: no Python or esptool needed.
4. Turn on what you want in **Options** (ship models, trade, voice, Starglance...) and press
   **Save and restart**.

StarScreen keeps running after you close its window. Start it again to reopen the window.
Updates for the bridge and the panels come from **Updates** (and Settings › Updates on a panel).

Command line: `starscreen-bridge.exe --help`. Flash from the command line:
`starscreen-bridge.exe --flash`.

Boards: Waveshare ESP32-S3-Touch-LCD-7, Elecrow CrowPanel Advance 7.0", 5.0" and 3.5", and the
4.0" ESP32-32E "CYD" side panel. Images are in `firmware/`, each flashed at address 0x0.

---

**Made by the Community.** This is an unofficial Star Citizen fan project, not affiliated with the
Cloud Imperium group of companies. All content in this project not authored by its host or users
are property of their respective owners. The official site is robertsspaceindustries.com. This
project is unofficial and independent. It is neither endorsed nor supported by Roberts Space
Industries or Cloud Imperium Games. See NOTICES.md and the licenses folder.

Support and privacy questions: https://github.com/jade-on-mesh/StarScreen/issues
