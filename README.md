<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/brand/starscreen-logo-dark.svg">
    <img src="assets/brand/starscreen-logo-light.svg" alt="StarScreen" width="560">
  </picture>
</p>
<p align="center"><em>Physical Cockpit Displays For Star Citizen</em></p>
<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/community/MadeByTheCommunity_White.png">
    <img src="assets/community/MadeByTheCommunity_Black.png" alt="Made by the Community" width="72">
  </picture>
</p>

> **This is an unofficial Star Citizen fan project, not affiliated with the Cloud Imperium group of
> companies.** All content in this project not authored by its host or users are property of their
> respective owners. The official site is [robertsspaceindustries.com](https://robertsspaceindustries.com).
> This project is unofficial and independent. It is neither endorsed nor supported by Roberts Space
> Industries or Cloud Imperium Games. Star Citizen®, Squadron 42®, Roberts Space Industries® and
> Cloud Imperium® are registered trademarks of Cloud Imperium Rights LLC. See [LEGAL.md](LEGAL.md).

# StarScreen

> **StarScreen was called StarPanel until 0.9.0.** It's the same project; only the name changed,
> because other Star Citizen projects were already called StarPanel. Old links to
> `github.com/jade-on-mesh/StarPanel` lead here. From 1.0 the releases no longer carry copies under
> the old file names: a StarPanel app or panel older than 0.9.0 needs one update by hand from the
> Releases page (its settings, ship models and places still move over the first time it starts).

<p align="center">
  <img src="docs/img/cockpit-photo.jpg" width="100%" alt="Star Citizen on the monitor, parked in a hangar, with three StarScreen touchscreens below it showing the Nyx star map, the page menu and the flight configuration switches">
</p>

https://github.com/user-attachments/assets/46030190-a861-448c-a184-61660e2cb519

<p align="center">
  <img src="docs/img/starscreen-2.0-at-a-glance.png" width="100%" alt="StarScreen 2.0 at a glance: the panels, any screen, cockpit feel, navigation, your game files, voice, lore, community data, logbook, crew, accessibility, privacy, and The People's Radio of Levski">
</p>
<p align="center">
  <img src="docs/img/DRAK-NAV-800.jpg" width="30%" alt="Navigation, Drake theme">
  <img src="docs/img/ORIG-FLT-800.jpg" width="36%" alt="Flight, Origin theme">
  <img src="docs/img/VNCL-CMBT-800.jpg" width="30%" alt="Combat, Vanduul theme">
</p>
<p align="center">
  <img src="docs/img/TRIP-FLT-480.jpg" width="24%" alt="StarTrip theme on a 3.5 inch panel">
  <img src="docs/img/GLASS-FLT-480.jpg" width="24%" alt="Glass cockpit theme on a 3.5 inch panel">
</p>

**Cheap touchscreens become your cockpit.** StarScreen turns ESP32 touchscreens, an old phone or a
spare monitor into multifunction displays that follow your ship live: flight, power, shields,
navigation, combat, missions and trade. Each ship maker gets its own look, and the panels press your
game binds for you. Download it from [Releases](https://github.com/jade-on-mesh/StarScreen/releases).

<table>
<tr>
<td width="50%"><img src="docs/img/quantum-tunnel.gif" alt="The quantum tunnel"><br><b>Quantum travel</b><br><sub>A tunnel on every panel, in your theme's colours if you like.</sub></td>
<td width="50%"><img src="docs/img/nav-verseguide.gif" alt="Navigation steering to a place"><br><b>Navigation</b><br><sub>Steering to a place by its heading, distance and ETA, from your own /showlocation or VerseGuide.</sub></td>
</tr>
<tr>
<td width="50%"><img src="docs/img/now-arriving.gif" alt="The arrival card"><br><b>Now arriving</b><br><sub>Where you've arrived, its gravity, air and daylight.</sub></td>
<td width="50%"><img src="docs/img/voice-companion.gif" alt="The voice companion's waveform"><br><b>A crew companion</b><br><sub>Voice commands and an in-character companion, its voice drawn on the panels as it speaks.</sub></td>
</tr>
</table>

### What's on the panels

<table>
<tr><td width="33%"><img src="docs/img/RSI-MAP-800.jpg" alt="Star map"><br><b>Star map</b><br><sub>Your system, your route, your position and the places around you.</sub></td><td width="33%"><img src="docs/img/ANVL-SYS-800.jpg" alt="Your ship's own power"><br><b>Your ship's own power</b><br><sub>Its own columns, from weapons and shields to every cooler and the quantum drive.</sub></td><td width="33%"><img src="docs/img/MISC-VIT-800.jpg" alt="Vitals and injuries"><br><b>Vitals and injuries</b><br><sub>Health, oxygen and the environment, with injuries by body part.</sub></td></tr>
<tr><td width="33%"><img src="docs/img/CRUS-TRADE-800.jpg" alt="Trade"><br><b>Trade</b><br><sub>Prices where you are and the best runs from here, from UEX.</sub></td><td width="33%"><img src="docs/img/ARGO-MSN-800.jpg" alt="Missions"><br><b>Missions</b><br><sub>The contract you took, its brief, its enemies and the clock.</sub></td><td width="33%"><img src="docs/img/VNCL-CMBT-800.jpg" alt="Combat"><br><b>Combat</b><br><sub>Threats, hits taken and your countermeasures.</sub></td></tr>
</table>

### 27 themes, one for every maker

Drake looks like Drake, Origin like Origin. Or pick StarTrip, Steam gauges, Phosphor CRT, Night red
and more, for every panel or one each, in the app's Themes tab. Each picture is the same flight screen.

<table>
<tr><td align="center"><img src="docs/img/themes/DRAK.jpg" width="160" alt="Drake theme"><br><sub>Drake</sub></td><td align="center"><img src="docs/img/themes/ORIG.jpg" width="160" alt="Origin theme"><br><sub>Origin</sub></td><td align="center"><img src="docs/img/themes/AEGS.jpg" width="160" alt="Aegis theme"><br><sub>Aegis</sub></td><td align="center"><img src="docs/img/themes/ANVL.jpg" width="160" alt="Anvil theme"><br><sub>Anvil</sub></td><td align="center"><img src="docs/img/themes/RSI.jpg" width="160" alt="RSI theme"><br><sub>RSI</sub></td></tr>
<tr><td align="center"><img src="docs/img/themes/MISC.jpg" width="160" alt="MISC theme"><br><sub>MISC</sub></td><td align="center"><img src="docs/img/themes/CRUS.jpg" width="160" alt="Crusader theme"><br><sub>Crusader</sub></td><td align="center"><img src="docs/img/themes/ARGO.jpg" width="160" alt="Argo theme"><br><sub>Argo</sub></td><td align="center"><img src="docs/img/themes/CNOU.jpg" width="160" alt="Consolidated Outland theme"><br><sub>Consolidated Outland</sub></td><td align="center"><img src="docs/img/themes/BANU.jpg" width="160" alt="Banu theme"><br><sub>Banu</sub></td></tr>
<tr><td align="center"><img src="docs/img/themes/XIAN.jpg" width="160" alt="Aopoa theme"><br><sub>Aopoa</sub></td><td align="center"><img src="docs/img/themes/GAMA.jpg" width="160" alt="Gatac theme"><br><sub>Gatac</sub></td><td align="center"><img src="docs/img/themes/GRIN.jpg" width="160" alt="Greycat theme"><br><sub>Greycat</sub></td><td align="center"><img src="docs/img/themes/KRIG.jpg" width="160" alt="Kruger theme"><br><sub>Kruger</sub></td><td align="center"><img src="docs/img/themes/VNCL.jpg" width="160" alt="Vanduul theme"><br><sub>Vanduul</sub></td></tr>
<tr><td align="center"><img src="docs/img/themes/ESPR.jpg" width="160" alt="Esperia theme"><br><sub>Esperia</sub></td><td align="center"><img src="docs/img/themes/TMBL.jpg" width="160" alt="Tumbril theme"><br><sub>Tumbril</sub></td><td align="center"><img src="docs/img/themes/RACE.jpg" width="160" alt="Mirai theme"><br><sub>Mirai</sub></td><td align="center"><img src="docs/img/themes/TRIP.jpg" width="160" alt="StarTrip theme"><br><sub>StarTrip</sub></td><td align="center"><img src="docs/img/themes/GLASS.jpg" width="160" alt="Glass cockpit theme"><br><sub>Glass cockpit</sub></td></tr>
<tr><td align="center"><img src="docs/img/themes/STEAM.jpg" width="160" alt="Steam gauges theme"><br><sub>Steam gauges</sub></td><td align="center"><img src="docs/img/themes/PHOS.jpg" width="160" alt="Phosphor CRT theme"><br><sub>Phosphor CRT</sub></td><td align="center"><img src="docs/img/themes/VECT.jpg" width="160" alt="Vector wireframe theme"><br><sub>Vector wireframe</sub></td><td align="center"><img src="docs/img/themes/NIGHT.jpg" width="160" alt="Night red theme"><br><sub>Night red</sub></td><td align="center"><img src="docs/img/themes/HIVIS.jpg" width="160" alt="High visibility theme"><br><sub>High visibility</sub></td></tr>
</table>

### Fits the screen you have, and one app runs it all

<p>
  <img src="docs/img/BANU-FLT-800.jpg" width="49%" alt="A 7 inch panel, Banu theme">
  <img src="docs/img/app-themes.jpg" width="49%" alt="The StarScreen app's Themes tab">
</p>

From a 2.8″ CYD to 7″ ESP32-S3 and P4 panels, a phone over Wi-Fi, or a window on any monitor. The
app flashes panels, sets themes, roles and the wall layout, and updates the app and every panel from
one button. *Pictures from the StarScreen simulator with demo flight data.*

## Coming next (on main, not in a release yet)

- **More radio stations.** HCN's five stations join The People's Radio, with HCN's permission ([hcnradio.com](https://www.hcnradio.com/)): HCN Radio One and Two, Investigative, Beats and Classical. Touch a logo along the bottom of the RADIO page (swipe for more), or say "play HCN 1" or "play TPR", to *computer* or your companion. "Play the radio" is still The People's Radio. StarScreen now plays AAC streams as well as MP3, so more stations of your own work too.
- **The song's cover first.** The RADIO page shows the song's cover whenever there is one, and the station's logo only when there isn't. Covers are sharper too, and the song's name is bigger.
- **Rock calculator.** On OPS in mining mode, the keypad now takes a rock's mass and resistance as well as its signature, and says whether your laser breaks it, breaks it with a gadget (and which), or how many lasers like yours it takes. It works from the laser you set up, or your ship's own; *Laser* picks another. A community estimate: CIG never published the sums.
- **Plan a route through a location map.** *Route* on the location map: tick the cards and fuses you have, where you come in and up to five places to go, and get the shortest run that opens every door on it, step by step, with a stop at a card printer or for fuses where you'll need them. It says so when something's in the way that nothing there gets you past. *Show it on the map* draws it. (Not on the small CYD panels.) Ruin Station's three vault doors and their own cards are on the map now too.
- **Timers, a page of its own.** *TIMERS* has everything you're waiting on, soonest first: your contract's clock, refinery orders and your timers (they were on Mission, OPS and PERF). *New timer* starts one from the panel; tap one twice to end it. Say "show timers".
- **The Executive Hangar on a screen.** On the same page: its five lights as they are now, how long until it opens or closes, and its next openings by your clock. The game doesn't say where the hangar is in its cycle, so set it once by its lights, there on the panel.
- **Update the Android app from inside it.** *Update app* in Settings, right above *Update bridge*, downloads the newest version and hands it to Android to install. Releases up to 2.0.4 were each signed with a throwaway key, which Android won't update, so the next one has to be installed fresh once (uninstall, then install); after that the button does it.
- **She hears you on the microphone you picked.** After her name, your companion listened on Windows' default microphone whatever you'd chosen, so "Nova… play the radio" could go unheard. Now it's the one you picked, from your first word. Say it in one breath ("Nova, play the radio") and she doesn't talk over you, and if she catches sound but no words, she says so. "Play radio" and "put on the radio" work as commands too.

## New in 2.0.4

- **You, on the location map.** *Locate* on the location map types `/showlocation` in the game, opens the map you're on and marks where you stand; pick a room or a door in *Find* and the way starts from you. It works out where each station is from the game's own files. The mark says how old your position is: the game only gives it when asked.
- **Loot: a page of its own.** *LOOT* on the panels and the tablet (or say "show loot"). *Looted* is what you took from crates and bodies, by day and place, noted as you take it. *Loot here* is what can turn up where you are and how rare it is, with anything from your shopping list on top; loot something on that list and it ticks itself off. *Your things* lists what you're wearing and carrying, and the places where you've left something. It comes from Game.log, live, and from the older logs the game keeps. The game never writes a full list or says what's in a crate, so it only knows what it saw move. (Not on the small CYD panels.)
- **Your lists on the panels.** *My list* on TRADE is the shopping list planned in the app, stop by stop: tick things off as you buy them. *Record* on the Ship page is the ship's service record, the one you're in first. (Not on the small CYD panels.)

## New in 2.0.3

- **Fixed: replay maps didn't load.** In 2.0.2 the *Terrain* and *Planet* views of a flight replay showed "no PlanetFab map" even when you had one.
- **Fixed: ships were out of proportion.** The holograms made from the game's own files (since 2.0) scaled each ship to the wrong one of two boxes in its model: a Zeus came out 57 m long in place of 45.6, with its parts off to one side of its hull. They now match the game's figures to the centimetre. Each ship is worked out again the first time you're in it (a few seconds).
- **Location maps.** *Navigation* has floor plans of the insides of contested zones (Checkmate, Orbituary, Ruin Station), the Executive Hangar, Pyro's and Nyx's stations, the ASD facilities and Levski, drawn from your game's own files: rooms by the game's names, card printers, card doors with their level, fuses, relays, safes and lifts. It says which card opens which door and draws the way there on foot, or between any two things you pick, naming the locked doors you'd pass. On the panels and the tablet it's the *Location maps* key on MAP (or say "show location map"): at a place with one map it opens by itself; drag and zoom it, step through the decks, tap two marks for the way between them, or use *Find*. (Not on the small CYD panels, which have no memory for pictures.)
- **See the slot on the ship.** The Loadout lab shows the ship in 3D: point at a slot and that part lights up, or click a dot on the ship to go to its slot.
- **Two flights side by side.** Pick a second flight *Beside* the first in Flight replay: they play together, lined up by their starts or their ends, turn and zoom together, and export as one clip.
- **Your ship flies into the tunnel.** When a jump starts, the hologram shoots away into the quantum tunnel, and comes back out of it at the other end.
- **Emotes.** *Emotes* on the Vitals page opens 34 of them, played through the game's own telemetry (or, if it won't take one, with your key for it or its chat command).
- **Eject and self-destruct, under hinged covers.** *Emergency* on the Ship page: lift the cover, then press. It falls shut by itself after six seconds.
- **Where to trade, refine, heal or refuel.** Four new lists on NAV's *Destination* screen (and a *Services* key on the star map), nearest first; or ask your companion "where can I refine this?" From UEX's terminals and StarMap's places.
- **Your things.** The Logbook lists what you've put away, bought or dropped and where, from Game.log and the older logs the game keeps. Or ask your companion "where did I leave my helmet?" The game never writes a full list, so it only knows what it saw you move.
- **Timers.** "Set a timer for ten minutes for the refinery", or in the app under Navigation; they count down on the PERF page and ring out loud. The Executive Hangar has its own: tell it once what its lights are doing, and it knows when the hangar opens.
- **Shopping list.** In the Loadout lab: list what you want and get the fewest stops that sell all of it, at the lowest price among those, then send them to tonight's plan.
- **Loadouts side by side.** Save loadouts and compare up to four, of one ship or several, with the best figure in each row marked.
- **Ship service records** in the Logbook: hours, flights, jumps, landings, time in combat and more, for each ship you've flown.
- **Session cards.** *Card* beside a session makes a picture of it to share.
- **Stream overlays.** Options › Tools has addresses for OBS browser sources: flight, radio, session, contract, timers, or all of them. Your place is left out unless you turn it on, so viewers can't follow you.
- **Buttons came out flat** on some pages of the game-style themes when a panel started on them: fixed.
- **3D space stations.** At a station, NAV and the star map show the station itself, drawn in lines like the ships: turn it with a finger, zoom with + and −. Its landing pads are marked with their size, and with the number painted on them where the game's data gives one (Pyro and Nyx; Stanton's pads have none). 105 stations and bases are in, from Port Tressler and the rest stops to Grim HEX and Levski, each worked out on your PC from your own game files the first time you're there (up to a minute), then kept.
- **Fly down to the ground.** + on the star map's globe now takes you closer and closer, down to 8 km across, with the names of the places round you coming up as you go and a scale bar. With a PlanetFab map of the body, the ground gets sharper on the way; without one it's StarScreen's own drawing. Drag to look round, and the reset button brings you back.
- **Your companion answers when you ask where you are.** She'd say "On it." and then nothing: "where are we" only opened the NAV page, and an answer waiting its turn could be cleared away with old listening requests. Now "where are we" is answered out loud, waiting answers are kept, she no longer says "Done." before one, and if her brain or voice can't be reached she still gives you the place's name.
- **"Scan area"** sends the ship's radar ping: contacts show on your radar.
- **The destination list scrolls.** Drag it on NAV's *Destination* screen, or flick it; the bar at its edge shows where you are in the list.
- **"Any hostiles around?" gets an answer.** Ask your companion (or say "scan for hostiles") and StarScreen sends the ship's radar ping and tells you what it knows: whether you're being hit, from where, and who by. The game doesn't share its radar contacts, so she says so rather than guessing. She also no longer says she's scanning or checking something she can't.

## New in 2.0.2

- **Flight replays on the map.** Logbook › Flight replay now shows a recorded flight where it happened: *Terrain* lays the track over PlanetFab's map of the ground with the places round it, *Planet* shows the whole trip on the globe, jumps as arcs and lit as it was that day, and *System* draws the route between planets and stations. The old view is still there as *Shape*. The game doesn't send your position, so StarScreen works it out from the places you landed at, your `/showlocation` fixes, and the distance and heading of each jump. It says how it placed each part, and when nothing in the recording says where a part was, it says that instead of guessing. Flights you've already recorded work too.
- **The companion keeps quiet outside the 'verse.** She no longer speaks up by herself with the game closed, at the main menu or on a loading screen.
- **Ships drawn in lines.** The ship hologram is now drawn from thousands of clean lines (panel seams, doors, gun barrels, thruster rings, canopy frames) in place of dots, and the lines behind the ship are hidden. Finer seams come up as the ship gets bigger or you zoom in. Worked out on your PC from your own game files, once per ship; needs the new firmware on the panel. Boards without PSRAM keep the simple model.
- **The Mission page shows the whole contract.** Everything it asks for, line by line, ticked off as you finish it, with where each plant or ore is found when the game's data says; where it's delivered; the time left, difficulty, usual time and reputation; and the full brief with the place filled in. The telemetry only sends the top line, so the rest is read from Game.log. The type is smaller, and *Where you are* is left to NAV. The difficulty, terms, enemies and brief never matched before (the game writes a contract's id differently in its data), so they're new for every contract. The reward isn't shown: the game doesn't send it.
- **"Take off" takes off.** Flight ready if she isn't, up about 30 metres, and the gear up on the way. It holds your strafe-up key and lets go by the ship's own vertical speed, or at once if she isn't lifting, takes a hit, or you say anything else. The game doesn't say when you're in a hangar, so anywhere that might have one, the first "take off" asks for clearance and the second one goes: wait for the doors.
- **Every voice command checked against the game.** "Jump" and "engage" work: the game turned down the held press StarScreen asked for. So do decoys, noise, VTOL on and off, and "exit seat", which used names the game has changed. Commands with a direction now go that way whatever the ship is doing: "gear out" lowers the gear and never raises it. Lowering power to weapons, engines or shields presses Alt before the F key. "Lock target" picks the target in view when you haven't given Lock Target a key, and "fox two" clicks fire in missile mode when Launch Missile has none. When the game refuses a command, StarScreen says so. "Missile mode" still needs a key of yours: the game has none for it.
- **A bunk isn't a cockpit.** Waking up in a ship's bed shows the on-foot pages (the game counts a bed as a seat), and no longer starts a flight recording. Recordings that never went anywhere are left out of the replay list; the files stay.
- **Panel sounds on your PC.** Options › Panels › Cockpit sounds can play every tap, page change and alert your tablet and panels make on the PC's speakers too, with its own volume. Off until you turn it on; needs the new app or firmware on the panel.
- **CrimeStat counts crimes, not visits.** The game says "CrimeStat Rating Increased" again each time you come back to a jurisdiction that wants you, and StarScreen counted each one as another level. It also knows which jurisdiction wants you, so it isn't shown where nobody does.
- **NAV lets go of the planet you left.** At a station, it no longer shows the last spot VerseGuide had for you on the ground.
- **The flight instructor has a switch**, in the Logbook, and starts turned off.
- **Sunrise and sunset on NAV**, counted down under the local time, and your track on the globe is a dotted trail along the ground.

**Update your panels and tablet too:** the holograms, Mission page, sunrise and sunset, and panel sounds need the new firmware or app.

## New in 2.0.1

- **The sun is on the right side of the planet.** StarScreen counted longitude the way StarMap does, half a turn away from VerseGuide and PlanetFab. With VerseGuide giving your position, the Navigation page could show night by day and the wrong local time, put the Places dots on the wrong side of the globe, and steer wrongly to a destination picked in StarScreen. With StarScreen's own `/showlocation` position, the PlanetFab map and biome were read from the opposite side. All of them now agree, on every planet and moon. Longitudes from your own position now read as VerseGuide shows them, 180° from StarMap's website.
- **A companion with a mind of her own.** She has tastes and views about the 'verse and gives real answers with her reasons instead of turning a question back to you. She also has thoughts about your flying: your last few sessions, the places you go most and how the ship stands right now. A brain on your PC always knows these; a cloud brain hears them only if you turn on *Tell a cloud brain about my flying* (Options › Voice companion, off by default). Left off, a cloud brain hears nothing from the game. *Strict records* now lets her opinions through, as long as every place, ship or thing she names is one the archive knows.
- **Pick her speakers.** Options › Voice companion › *Speakers* chooses where the companion's voice plays: your speakers, a headset or any other output, with *Test* to hear which is which. If the one you picked is unplugged, the default plays it.
- **Hear the cockpit sounds on your PC.** Options › Panels › Cockpit sounds plays each pack's click, page change, power-up and alarm on this PC or on your panels, and the startup jingle too.

Everything else is as in 2.0.0.

## New in 2.0

🎄❄️ **Happy Holidays from StarScreen!** 🎁✨ StarScreen 2.0 is the biggest update yet: a theme and page designer of your own, a Comms page, room lighting, an LED price ticker, a bass shaker, cockpit sound packs, 3D flight replays, a career logbook, accessibility options, and a companion that can run entirely on your PC. ⛄🌟

- **Theme designer.** Make a theme of your own in the app (Theme designer): pick five colours (ground, accent, text, dim text, alarm) and the rest are worked out from them, or set every colour yourself; then the frames, gauges, typeface (open fonts only), layout, button shape, corners and lines, capitals, segmented bars, scanlines and more, with a sketch of the Flight page as you go. Text has to stay readable: a theme saves only when every colour pair passes the same contrast check as the built-in themes (4.5:1), and *Fix it* nudges a colour until it does. Saved, it's on every panel as *Your theme* (it shows in the panels' theme lists only once you've made one); a panel using it changes the moment you save again. Export a theme as a file to share it, and import someone else's.
- **Your org's logo at power-up.** In the Theme designer, give your RSI handle and StarScreen takes the logo of the Main organization on your RSI citizen page (or upload a PNG, JPEG or WebP). When a ship powers up, the logo fades in with your org's name under it, then the page fades in behind it: on your own theme, on every theme (the makers' too), or both, as you choose. Logos are always see-through: a picture with no transparency of its own has its background taken out from the edges in, so the logo sits cut out on any theme. The CYD panels, which take no pictures, fade in the name alone. *Colours from the logo* builds a theme from the logo's own colours, then makes every text readable.

- **Approach and landing guide** (off by default; turn on *Landing guide* in Settings). Coming in to land (under 300 m and coming down), a card comes up over the Flight and Navigation pages: a height tape with your ship on it, your sink rate against the one to aim for at that height (slower near the ground), the time to the ground, and the gear (red if it's still up below 60 m). At touchdown it grades the landing from how fast you came down (A under 1.5 m/s, B under 3, C under 5, D faster or with the gear up) and keeps the last 20 in landings.json. The game doesn't say where the pad is, so there's no glide slope to a pad.
- **Monitor wall.** Turn a spare monitor into a cockpit (Panels page, *Monitor wall*): panel windows fill it edge to edge, each starting on its own page. Layouts: Full cockpit (a big NAV with Vitals, Power and Combat), Four MFDs, Two MFDs, One big NAV. Each cell is drawn at a size the pages are made for and scaled to fill it. It needs StarScreen Panel beside StarScreen.
- **Panels in VR.** Panels floating in your cockpit through SteamVR (Panels page, *Panels in VR*): left or right of the stick, low in front of you, or on either wrist, each on the page you choose; point a controller at one to touch it. StarScreen uses the SteamVR you have installed and builds none of it in. SteamVR has to be running and the game has to use it for VR (with a Pimax or other headset that has its own runtime, set SteamVR as the OpenXR runtime). The places are measured from your seat; recentre in SteamVR if they're off.
- **Evening planner** (Navigation, *Tonight's plan*). Join the evening's stops into one route: places from the search (*+ Plan*), the contract you're tracking, a trade run from UEX, a refuel. Each leg shows its distance, time and quantum fuel; the whole trip adds up travel and time at each stop, with UEX profit, and warns when the fuel won't last. *Send route to NAV* makes the first stop your destination and moves on to the next each time you arrive. Times and fuel come from your own jumps: StarScreen times each finished jump (distance, seconds, fuel, from telemetry) and learns each ship's drive. Until a ship has jumped once, times are a rough guess and fuel isn't shown. Legs into another system go through a jump point and aren't timed.
- **Live globe.** The NAV globe now shows real day and night: StarScreen works out where the star is overhead on the body you're on (from StarMap's positions and each body's spin), so the lit side, the night side and the dusk line between are where they are in the game, and they move as the body turns. Your track on this body this flight is drawn too, under the way to your destination.
- **Loadout lab** (app, *Loadout lab*). Pick a ship and try other components in it: each slot offers the parts of the same kind and size as the one fitted, and the totals show what changes, against the default loadout: power made and drawn (in the ship's power segments, everything switched on), the coolers' supply, EM and IR signatures, shield health and regeneration, quantum speed and spool-up. *Where to buy* lists shops and prices from Cornerstone's Universal Item Finder. Everything comes from the game's own files on your PC (each ship's default loadout and each component's figures); nothing changes in the game. The game keeps its slot limits in encrypted files, which StarScreen doesn't open, so other sizes aren't offered. The evening planner uses the fitted quantum drive's speed from the same files until it has timed a jump of yours.
- **Companion 2.0.** The companion speaks up when quantum fuel falls to a sixth of the tank (once, until it's topped up again), alongside the contract clock warnings and the quiet-flight remarks it already had. It now knows a little about you without being told: your org, from your RSI page if you gave your handle for the boot logo, and, only with a model on this PC, when you last flew and how many flights are in your logbook. *What the companion remembers* (Options) shows all of it with what you've asked it to remember, and lets you forget a note or everything.
- **The companion has read the Comm-Link archive.** Every in-universe Comm-Link (Galactic Guides, Portfolios, Time Capsules, Whitley's and Traveler's Guides, the Galactapedia pieces, the stories and serials, the Tevarin, Banu and Xi'an pieces) was read and noted in StarScreen's own words: 777 notes in all, with the out-of-universe parts (sales, development news) left out. Ask about a person, a company, a place or an event by name ("who was Jerry?", "what is the Zona Souli?", "tell me about the Siege of Orison") and the companion draws on them, the most specific name first, four notes at most. The notes live on your PC and only go to the brain you've chosen to answer you.
- **Companion without accounts or keys.** In Options › Voice companion, StarScreen can download everything the companion needs and run it on your PC: a brain (*A model StarScreen downloads*: Qwen2.5 1.5B, Phi-3.5 mini or Qwen2.5 7B, run by llama.cpp, on the processor at low priority or on the graphics card, and on a PC with more than one card, the one you pick), and a voice and ears (*Voice and ears on this PC*: Piper voices with free licences, and Whisper speech recognition through whisper.cpp) in place of ElevenLabs. Downloads show their progress and carry on where they stopped. Nothing you say leaves the PC; with the local model as its brain, the companion may also hear how the ship is doing.
- **Flight instructor** (off until you turn on *Grade my flying* in the Logbook). Drills graded from telemetry as you fly, out of 100, each coming up as a card on your panels: landings (sink rate at touchdown, gear down by 60 m, the approach from 300 m), quantum alignment (aligning to travelling), and evasion (in a fight of 20 s or more, hits taken a minute and hull kept; shot down scores 0). Best and recent scores are in the Logbook, kept in instructor.json. The game doesn't say where pads are, so lining up isn't graded.
- **Gathering planner** (Resources, Wikelo trades, *Plan the gathering*). A trade's shopping list: for each thing Wikelo wants, how you get it and where, with how far you've got. Ores, salvage and plants come from the game's harvest data, the bodies nearest you first; anything else is bought or looted, and *Where to buy* asks Cornerstone's Universal Item Finder only when you press it. *+ Plan* puts a place in Tonight's plan, and *Route it* adds the nearest place for everything still to gather.
- **Comms page.** A new panel page (COMMS, or say "show comms") with the messages the game writes to its log, newest first: party invites, new friends, party leaders, someone in your party jumping to you, the hangar queue and *Hangar ready*, mission contacts (who sent it and for which organisation), CrimeStat, impounds and injuries. *Request landing* calls ATC with your landing key. With spoken warnings on, the companion mentions the important ones in fixed lines that name nobody. The game doesn't log hails or chat, so those can't appear.
- **Room lighting** (Options › Room lighting). Lights on your home network follow the game: WLED strips, Philips Hue lights (through the bridge, paired with its button) and Nanoleaf panels (paired by holding the power button). By default red flashes for an alarm or missile lock, a slow blue pulse during quantum travel, amber for low hydrogen or quantum fuel, and the ship maker's colour (the panels' theme accent) when landed; each can have its own colour and effect, or be off. *Test alarm* tries it. StarScreen talks only to addresses on your local network.
- **Options in tabs.** General, Panels, Voice and companion, Radio, Navigation, Wing, Room lighting and Other tools, so there's no long scroll; the app remembers the last one.
- **LED ticker** (Options › Panels › LED ticker). UEX market prices scrolling on HUB75 RGB LED matrix panels (64 × 32, up to four chained), driven by an ESP32-S3: flash the `ticker_wsmatrix` firmware to Waveshare's ESP32-S3-RGB-Matrix board, or `ticker_s3` to any ESP32-S3 wired to the panel by the pins in platformio.ini, and plug it into the PC like a panel. Each commodity shows its code, UEX's average sell price per SCU and, from the second day, an arrow with the change since yesterday (StarScreen keeps a daily price on your PC). Two styles, switched in the app: *Scroll* (a big line scrolling, the rest of the list smaller below it) or *Flip* (one whole item at a time, laid out for the width). Pick up to ten commodities, the speed and brightness too. The panels need 5 V at up to about 2.5 A each: on the Waveshare board, a 5 V supply into its power input feeds both the board and the panels through its 5 V output (it takes up to 10 A).
- **Bass shaker** (Options › Bass shaker). A seat transducer on any audio output, driven by low sound StarScreen makes from telemetry (under about 80 Hz): a rumble that follows the G you pull and the boost, a thump for every hit as hard as it was, a clunk as the landing gear moves and locks, the quantum drive spooling, jumping and humming while you travel, and a touchdown as hard as you landed. Each effect has its own strength, with a master level and *Feel a test hit*. Windows for now.
- **Accessibility** (Options › Accessibility), for every panel: colour-blind safe alarms (a caution gets "!" and a thin ring, a warning "!!" and a heavy ring, so they differ in shape as well as colour), bigger text one size up, *read panels aloud* (hold a readout and this PC's own voice reads it, never a cloud voice) and single-switch scanning (a highlight steps through the controls by itself; a tap anywhere on the panel chooses). Every control already works by voice too.
- **Career** (Logbook › Career). Your year in numbers: hours flown, quantum jumps, places visited and landings graded, from your flight recordings, the instructor and your sessions. A map of each system shows where you've been, sized by visits; a place counts once you've stayed there 20 seconds, and the nav track and flights already on your PC are counted from the start. Nine achievements the data can check (an A landing, 100 jumps, every moon of one planet, three systems and more), and a *Year summary* you can copy as text. Pick any past year. Nothing leaves your PC.
- **Flight replay** (Logbook › Flight replay). Any recorded flight as a 3D track you can turn and zoom, coloured by speed, with the ship moving along it. A timeline marks take-offs, landings, quantum jumps, fights and deaths; play at 1× to 60× and read speed, shields, hull and G at any moment. *Export clip* saves the replay as a WebM video. The game doesn't send your position, so the track is rebuilt from speed, heading and climb rate: close in shape, not exact. Each leg after a quantum jump is set beside the one before.
- **Cockpit sound packs** (Options › Panels › Cockpit sounds). The panels' own synthesized sounds, 16 packs (StarScreen, Drake, Origin, Aegis, Anvil, RSI, MISC, Argo, Crusader, Banu, Vanduul, Esperia, Aopoa, Greycat, StarTrip, Retro): follow each theme's maker or pin one pack for every panel, and optionally use the pack's own alarm instead of the shared warning (still three beats, so it reads as a warning). Each pack's click, page change, power-up and alarm can be played from the app, on this PC or on your panels, and so can the startup jingle the panels play with the splash. No game audio.

## New in 1.3.10

- **Page designer (a first look at 2.0).** Make a page of your own in the app (Page designer) and turn it on: up to 16 readouts, dials, bars, chips and buttons on a grid of up to 6 × 6, from any of the game's readings. It joins every panel's pages as CUSTOM and is drawn in each panel's own theme; change it and the panels follow at once.
- **The radio's covers as the station shows them.** The Radio page asks The People's Radio's own web player what's playing and shows its picture for it (the news, the station's shows and the artists it has pictures of), then Apple's album covers as before.
- **A waveform like a DJ deck's.** *Fine* under Options › Radio is now the last 4 seconds as one solid shape, lows, mids and highs drawn over each other, scaled so each beat stands out however loud the track is.
- **A 32-band graphic equaliser.** A third choice under Options › Radio: 32 bands from 40 Hz to 16 kHz, worked out on your PC from what's playing, as segmented bars that rise at once and fall smoothly, with caps that hold the peaks.
- **The right cover after a restart.** A panel no longer shows an older song's cover when StarScreen restarts (the covers were numbered from one again), and on a panel whose link drops parts, a resend now only fills the gaps, so its cover arrives.
- **More voice commands, said more ways.** Each ship command now answers to the ways people say it ("gear down", "deploy landing gear", "drop the gear"; "shields up", "raise shields"; "weapons hot"; "kill the engines"…), and said politely too ("could you raise the shields for me, please"). New: "radio on/off" (also "turn the radio off", "shut off the radio", "play some music"); "lower landing gear below four hundred meters" (fifty to two thousand) puts the gear down once the ground is that close; "launch missile" (or "fox two"); "lock" / "target lock" locks the target under the reticle and "unlock" releases it; "gimbal" / "gimbal lock" locks the guns' gimbals and "unlock gimbals" frees them; missile, guns, scanning, mining and salvage modes; decoys and noise; VTOL, cruise control and the speed limiter. "Lock" alone is always the target: the doors and gimbals are always named.
- **"Stay alive" and "panic mode".** "Stay alive" (also "keep me alive", "don't log me out") nudges the mouse one pixel and back every three minutes while the game is the window in front, so an idle character isn't logged out during a timelapse; "cancel stay alive" (or "stay alive off", "I'm back") stops it, and it stops by itself when the game closes. "Panic mode" (also "dump countermeasures", "break lock") fires three decoys and three noise, one after another.
- **Jump commands.** "Jump", "engage" or "engage jump" (also "punch it") makes the jump: quantum mode if the drive isn't spooling, then the engage key (B) held once it has spooled; "prepare to jump" (or "spool quantum") only puts the ship in quantum mode; "abort jump" turns the engines and the ship off, waits a second, then runs flight ready.
- **The game's own power off.** The game keeps the power plants, coolers and life support running when you power a ship down; the panels now see that as off (blank, "Tap to power on"), and "power on" no longer thinks the ship is already on.
- **Location pictures for more places.** The location card now takes any picture the Star Citizen Wiki uses for a place (a Creative Commons one first), credited as before, so places like Nyx I get one. Places looked up before and left without a picture are looked up again.
- **"Exit seat"** (also "get up", "leave the seat") holds the exit key for you.
- **The surface card fits.** On StarTrip's centre panel the band of buttons is slimmer with a smaller font, and the surface card drops its extra lines (the nearest place, then the sun) before the latitude or the Biomes and Places buttons get cut off. The nearest place is left out when it's only a file name or more than 50 km away.
- **Self Status framing.** Long, low ships like the Zeus get the view from above again; only ships that stand taller than they're wide (the Reliant upright) get the level one.
- **The companion acts on what you talk about.** Say a command to it in conversation, or say yes when it offers something ("Want some music?" "Yes."), and it does it: the radio, the gear, the lights, pages and the other commands.
- **Covers on panels with a noisy link.** A small picture (the cover) no longer waits behind a big one (the body model) that a link dropping frames could take minutes to finish.

## New in 1.3.9

- **The station's pictures first.** On the Radio page a picture The People's Radio (or any Shoutcast 2 station) sends for its stream now comes before album covers from Apple's search, and the station's own shows ("The People's Radio - SpaceWeather") show the station's picture or logo rather than a guess from Apple.

## New in 1.3.8

- **A compass on Navigation.** Under ATC on panels with a column of buttons, in the lower right corner elsewhere (on StarTrip's centre panel, where you are moves to the middle). In a seat the card turns with the ship's heading; on foot it turns to the way you're walking, worked out from your positions (the game sends no facing on foot), and standing still it shows north up with an arrow to your destination. The destination is a marker on the ring.
- **A new centre layout for StarTrip.** One bar straight across the top that joins the side panels' bars into one line, the page name in a gap in the middle, the pages as tabs under it and the page's buttons in a band along the bottom. No name, clock or state on it: the side panels show those.
- **MENU on the page rail.** It takes PERF's place and opens the page menu; PERF moves below SET (scroll the rail down to reach it).
- **Less cut-off text.** A line cut short with "…" wraps onto a second line wherever its column has room; headings switch to a short form when the long one doesn't fit ("Wanted" → "Want"); and any text still cut short opens in full over that side of the panel when you tap it.
- **Every commodity a terminal trades.** The Trade page lists up to 14, out-of-stock ones included (as the game's own list shows them), scrolling when they don't all fit.
- **Two radio waveforms.** Pick *Bars* (as before) or *Fine*, thin lines zoomed out over the last few seconds with a bright centre line, under Options › Radio. A waveform that stalled with its newest part flat now catches up by itself.
- **A powered-off ship keeps the panels dark.** Sitting in a ship with its power off, the panels show only *Ship power off* (no pages behind it) until it powers up; tap a panel to power the ship on.
- **A mind of her own.** She has tastes and views about the 'verse (favourite places, ships, stories, what she makes of its history and news) and gives real answers with her reasons instead of turning a question back to you. Each answer brings a few more corners of the 'verse from the Comm-Link notes to think with, and when you ask what she'd do or pick, a wider look to choose from. She also has thoughts about your flying: your last few sessions, the places you go most and how the ship stands right now. A brain on your PC always knows these; a cloud brain hears them only with *Tell a cloud brain about my flying* on (Options › Voice companion, off by default), and nothing else from the game.
- **Strict records (optional, off by default).** Under Voice companion in Options. With it on, every fact the companion gives about the 'verse has to come from its sources (StarScreen's lore sheets, the Galactapedia and the Star Citizen Wiki), and each answer is checked against them on your PC before it's spoken, with no extra wait: anything they don't back up is left out. Her own opinions still get through ("I'd go to Terra for its history"), as long as every place, ship or thing she names is one the archive knows. Off, it works as before.
- **Quiet-time remarks come from the archive**: an event from the timeline (this month's when there is one) or a Galactapedia article.
- **Quiet while the radio plays**: a companion setting that holds its quiet-time remarks while the radio is on.
- **CrimeStat on Vitals and Navigation**: a chip from pale yellow (1) to bright red (5), hidden when you're clean.
- **"Voice control off"** works the same as "stop listening".
- **Waveshare 7" on either port**: with its UART switch on UART 1, the port marked UART works as well as the one marked USB.
- **Room on the CYDs.** Their firmware leaves out the two largest font sizes, which small screens never use: from 99% of their flash to 67%, with nothing taken away.
- **Fixes**: directions to a destination you pick on a panel while VerseGuide gives your position; the radio's waveform after stopping and starting it; its cover art after leaving the Radio page or getting out of a seat; a Play button on the Radio page.

## New in 1.3.7

- **Loot.** Ask the companion *where can I loot an FS-9 LMG?* or *where does the Arrowhead drop?*: it
  names the kinds of place whose crates, lockers and weapon racks can hold it, its best rarity there
  and the nearest one, and the panels show a card. *Where can I buy …* now adds where it turns up as
  loot too, and *what loot is here?* tells you about the place you're at. The **Resources** page
  shows the loot of the place you're at ("Weapons (epic), Armour, Medical…"). All of it comes from
  the game's own loot tables, read once on your PC after each patch, with the game closed.
- **NAV fits on every theme**: on 7" panels the Drake and Origin themes cut off the distance, ETA and
  heading under the steering arrow.

## New in 1.3.6

- **Everything in 1.3.5, for every panel.** Panels that ran a 1.3.5 test build before its release say 1.3.5 but lack some of it; 1.3.6 brings them all to the full release.
- **"Stop listening"** now says "Voice recognition off." so you know commands are being ignored.
- **Injury scan**: when you're hurt, a scan sweeps up your hologram and shows the bones of each injured part, tinted minor, moderate or severe. The bones stay while the injury does. (Idea from [Xparrow](https://github.com/BlackXparrow/xparrow) by BlackXparrow.)
- **Each ship's own power layout**: the power page shows that ship's columns from its default loadout, weapons, engines and shields, then every cooler, life support, radar, quantum drive, tractor beam, mining or salvage head it carries, each with its own segments. (Idea from Xparrow by BlackXparrow.)
- **A more detailed body hologram**: almost twice the points from your character's own models, the pinholes between them closed, and only the outside edge outlined, so armour plates and folds show. Panels need 1.3.6 for it.
- **Themes tab in the app**: one theme for every panel, or a theme per panel, each choice shown as a picture of the same flight screen in that theme.
- **A new acknowledgement sound** when the wake word or a command is heard (Windows speech and Vosk alike). It plays only once you have stopped talking.
- **More lore for the companion.** The 'verse lies in our own Milky Way and shares Earth's history until the 2030s; every system's star is a real one ("what star is Stanton?": 18 Scorpii, in Scorpius, 45 light-years from Sol); the year each ship was introduced ("when did the Idris come out?"); and a timeline of 171 events from 132 to 2951: ask about a year or decade ("what happened in 2546?"), an event ("the Atrocity at Jata"), or "what's this month in history?", which it tells from its This Month in History piece.

## New in 1.3.5

- **The voice companion as crew.** It stays in the 'verse (never "the game" or "lore"), answers "Yes?", "Go ahead." and the like when called (never the same twice running), and reacts in character when you power up, jump, arrive, land, take off, score a kill, take a contract or go down. It fills a slow answer with a line ("Let me check the archive."), speaks up now and then on a quiet flight, remembers your conversations and what you ask it to ("remember that…", "forget…"), and keeps a conversation going: when it asks you something, just answer, no wake word needed. Its voice can sound like a comms radio or inside a helmet, and the panels show its waveform in step with your speakers. A model on your PC as its brain also knows how the ship is doing; a cloud brain never does.
- **Lore from the Galactapedia.** RSI's in-universe encyclopedia first (an index of all its articles kept on your PC), the Star Citizen Wiki for the rest. "What is this place?" or "where am I?" tells you the lore of where you are.
- **Time.** "What time is it?" in Standard Earth Time (UTC, the year +930), and "what's the local time?" by the sun where you stand on a planet or moon, which the Navigation screen (on a planet or moon only) and the arrival card (under a known place's photo) show too.
- **Where to buy it, and the market.** "Where can I buy an Arclight pistol?" from Cornerstone's Universal Item Finder (by Meepowski, with his permission), with a card and picture on the panels. "What's the price of Laranite?", "the best route for Agricium?", "the ROI on medical supplies?", "the most profitable routes?", "the most popular routes?" (UEX's route score) and "is anyone selling a Sadaryx on the marketplace?" from UEX.
- **Radio.** "Computer, play the radio" plays The People's Radio of Levski (or any MP3 stream) on your PC or a panel's speaker; "stop the radio", "turn it up", "turn it down". A RADIO page comes up while it plays: station, track, cover art (the station's own, else the album's, else its logo) and the music's waveform; the radio dips while the companion talks.
- **Voice commands.** Windows speech hears the microphone StarScreen captures itself (headsets that gave only silence now work); a microphone sensitivity slider; the wake word only once per play session; "vitals" works as well as "show vitals"; "stop listening" (silent) and "voice control on" / "start listening"; "call ATC", "hail"; Options says when voice commands aren't on yet.
- **Quantum tunnel in the theme's colours**, an app switch.
- **Accepting a contract** puts the Mission page on your largest panel until you move on, and, when the objective names a place the map knows, the star map on the next largest with that place pulsing for the first minute.
- **Navigation** only looks for where you are in the system you're in.
- **Moving parts** start in place, and say what moves them.

## New in 1.3.4

- **Power page like the ship's own.** The ship's output in power segments (14 on an 85X, as its screen's 1/14), and weapons, engines, shields and coolers columns sized from the ship's parts in the game files, lit while each group is on. + and − press the game's power-split keys (tap for a segment, hold for max or min), and Reset split resets it. The game doesn't send how the segments are set, so the columns show on or off, not the level.
- **Contracts.** From the game files, the Mission page now shows the contract's brief, the enemies you'll meet (groups by name, ships by role, faction and combat rating), whether it's illegal or shareable, and what completing it opens up. What it paid you before shows too, once you've done it.
- **AU at the lore's scale.** Star Citizen builds its systems at a tenth of the lore's size, so AU are game distance × 10: microTech is 2.9 AU from Stanton, as on the ARK star map.
- **Arrivals.** The arrival card shows the place's photo when there is one, and fires when you arrive in a planet's orbit too. Navigation drops its estimated position after quantum travel, so it no longer shows the planet you left.
- **CrowPanel 7" and other USB-serial boards** read incoming data sooner, so fewer messages are lost while the screen is busy; the memory check that slowed the 7" panels is off.
- **VerseGuide.** The VerseMFD module (1.0.1) says in its status line whether VerseGuide's values are coming in.

## New in 1.3.3

- **Sunton ESP32-8048S070C (7").** The screen shows the panel again instead of stripes and a rolling band: a display timing setting corrected. Thanks to miya-sun for finding and testing the fix.

## New in 1.3.2

- **Arrival card.** It shows the photo of the place you arrived at (the one Navigation shows under Location), and the globe of the body you're arriving at when there is no photo.
- **Navigation.** An ATC button after Star Map. Biomes and Places are on by default, and their buttons show whether they are on. The top card says Steering only while it steers you somewhere. Latitude, longitude and altitude take one line each, so the Surface card's buttons are no longer hidden. Shorter hints, with nothing cut off.
- **Ship hologram.** Areas turn yellow or red only once the hull has taken damage, not for any lit warning light. The Reliant flattens when its gear goes down while it is upright, and tall ships open level.
- **Body hologram.** The game's head when your character has none listed, arms hanging naturally, and the clothes and backpack you're wearing.
- **StarTrip layout.** Left, right or centred (an elbow each side, the page name in the middle of the top bar).
- **Screens.** Main panels are always landscape; side panels and button boxes have a Screen setting (auto, landscape or portrait). The menu title shows the menu icon. Combat follows Self Status. When you sit in an unpowered ship, the ship pages show it powered off.
- **Landings.** No pull-up warning on a gentle descent, and a "Landed" callout when you touch down.
- **Distances in AU** start at 10 million km; below that, plain km.
- **Voice.** The Windows wake word reads the microphone properly, and the companion's volume applies as soon as you let go of the slider.
- **7" panels.** The Waveshare 7" no longer tears. Panels report in the app's log what they're missing and how many messages arrived damaged, which helps with the CrowPanel 7" (still being looked into: it can still show speckles).

## New in 1.3.1

- **CrowPanel 7" fixed.** It no longer reboots, freezes or fills with green blocks and lines: the screen copy no longer clashes between the board's two cores. Every 7" board also gets a larger serial buffer, so models arrive whole.
- **Reliant.** The wings move on the game's Transform key (Left Alt+K by default, or your own), not the landing gear. Moving parts are sent again every 2 seconds, so a hologram can't stay stuck halfway.
- **Resources page.** A page of its own (RES, or say "show resources") with the full lists. With no contract tracked, the Mission page shows them in its empty space.
- **Buttons the game refuses press their key.** Cycle target and the like aren't accepted over the game's telemetry, so StarScreen presses the action's keyboard key instead: your own binding, or the game's default. Options › *Press keys for buttons the game refuses*.
- **Distances in AU.** Options › Navigation › *Long distances in AU*: from 10 million km in AU, below that in km: no Mm or Gm. The game builds its systems at a tenth of the lore's size, so the AU are the lore's (game distance × 10): microTech is 2.9 AU from Stanton, as on the ARK star map.
- **Self Status.** The shield ring is four quadrants (F, B, L, R), and the zoom buttons sit under Hull.
- **Small screens as main panel.** The CYD 4.0 turns sideways when you pick *Main panel*.
- **Location photo.** Set to the left with more room. Who took it is listed under Options › *Photo credits*.
- **Startup sound** with the splash animation, and clearer body silhouettes on Self Status.

## New in 1.3

- **Use any panel as you like.** Settings › *Use this panel as…*: a main panel (pages), a side panel (lamps and switches) or a button box, on every board, so a single 2.8" panel can be any of them.
- **Resources.** The app's Mining tab is now *Resources*. *Resources here* on the Mission page lists what ships, ROCs and hand mining find on the body you're at, its plants (or salvage), each with its share, from your game files; *Where to find it* in the app searches every body, with Go.
- **Storage and crafting.** Keep the materials you have and their quality in the app; look up any of the game's 1,700 recipes, pick a quality per slot and see what it does to the result, as the game works it out (quality bands, effects that add up), whether you have enough, and take the materials out of storage after crafting.
- **Wikelo's trades.** All of them from your game files, with a checklist per trade; track one in mobiGlas and the Mission page shows what's still to bring.
- **Ground vehicles and the ATLS.** The Flight page becomes *Drive* (or *ATLS*): speed in km/h, heading, the route, hull and fuel; quantum and flight-control pages and switches step aside. The game sends no vehicle there, only your seat: StarScreen works out the vehicle from your game files.
- **Trade page:** buy and sell per SCU, stock and demand, what limits each run, and your last ship's hold while you're on foot.
- **Transforming ships:** a Transform button for the Hull series (the game doesn't report it, so StarScreen follows the button and Alt+K), VTOL buttons only where fitted, and the Reliant's wings follow its landing gear.
- **Menu from any page:** the page bar opens the page menu everywhere.
- **Arrival cards** show the body itself (your PlanetFab map, or its drawn surface) and its gravity, air and temperature from StarMap.
- **Master caution** says what's lit ("Caution: Thrust") and that a tap acknowledges it; it no longer flashes for lights that blink as systems switch.
- **4" CYD:** touch takes a light press.
- Fixes from 1.2.8 and 1.2.9: panels no longer crash on page taps, drop to *Waiting for bridge* on arriving somewhere, or miss parts of a ship's model (so ships transform); models and pictures go to panels at a pace they can take. A tapped button no longer stays lit. Panels now report the first memory damage they find to the bridge's log, to track down the 7" CrowPanel's reboots.

## New in 1.2

1.2.7: fixes a panel reboot (a divide-by-zero in line drawing, hit by the hologram's shield ring while a ship transforms or its gear moves); the Reliant's wings fold with its VTOL, as the game reports them, so it sits wings-level on the pad; every visible moving part of a ship model now keeps some lines and points in the hologram (small fins, hinges and struts vanished before, as on the Reliant); a **wormhole** animation replaces the quantum tunnel when you go through a jump point; no made-up globe on NAV where there's no planet or moon; the page arrows no longer stay lit after a tap; the page bar says MENU while the page menu is open; the quantum screen no longer says "Arriving at Quantum travel" with no destination; flights that were cut short play back again.

1.2.6: the wake word works on its own: say "computer", hear the tone, then say the command within 6 seconds (saying it all in one go still works), with Windows speech and Vosk. Options › Voice shows **Wake word heard** and a green **✓ command** when one is recognised. Picking a speech engine now switches to it straight away (before, it waited for Save and restart), and Teach says so if Vosk isn't the engine listening instead of waiting forever.

1.2.5: a chosen microphone is opened through Windows' wave mapper, which converts from its own format (USB and wireless headsets that only give 48 kHz stereo sent silence before); **Test microphone** in Options › Voice records 3 seconds and says whether any sound arrives; the voice log says when a microphone gives no data or only silence.

1.2.4: holograms from your game files are drawn clean: only what can be seen from outside the ship, and the outline taken from a simplified copy of each part, so interiors and struts no longer pile up into a white mass.

1.2.3: Vosk, an offline speech engine for voice commands (Windows and Linux) that you can teach how you say a command; one threat level (calm, alert, danger) with a hazard stripe and a tone when it rises; warning bars flash; volume for the Windows and ElevenLabs voices; "Taking fire" only when the game's HIT light says so; the Hull A's and Hull B's cargo arms move on the hologram; Self Status names your ship and the target view names the target's ship; MISC and Gatac page arrows line up.

1.2.2 (1.2.1 didn't build): voice commands report what they hear and use the Windows speech recogniser; fewer false warnings (hydrogen with engines off, wrong shield side on a mode switch).

- **Ships that change shape, from your game files.** With Game.log on, the hologram uses your
  ship's own model from the game you have installed, and its moving parts move as the game
  moves them: landing gear and gear doors, VTOL thrusters, wings (Reliant, Scorpius, Fury,
  Vanguard, Corsair...), nacelles (Starlancer), blades (Glaive, Scythe), the Hull series'
  spindles and the Defender's wings, at the game's own speed. Read on your PC from Data.p4k,
  never sent anywhere; the panels get only the outline, faces and points made from it.

## New in 1.1

- **Voice companion.** Talk with an AI crewmate about the Star Citizen universe in one of your own
  ElevenLabs voices. Hold the talk key (or say *computer, let's talk*) and ask about places,
  factions, ships, history or in-universe news. Pick the brain: Claude, an ElevenLabs Agent, a model
  on your PC (Ollama, LM Studio) or any OpenAI-compatible service, each with your own key. See
  **Voice companion**.

## New in 1.0

- **Living hologram.** The ship hologram keeps scorch marks where the hull loss came from, fading
  as you repair, and a failing shield face shimmers.
- **Quantum tunnel.** While you travel, every panel shows the jump: destination, time left,
  progress, fuel left after it and your contract's clock. All panels drop out together with a
  flash. Tap to hide it for that jump.
- **Arrival cards.** A new place gets a card with its planet or moon drawn, the gravity and air
  there, day or night, and whether it's an armistice zone.
- **Threat board.** On the COMBAT page: where fire is coming from over the last 30 s, how hard and
  whether it's rising, and who Game.log names. Tap a name to mark it for your crew.
- **Crash debrief.** After a crash, a card shows the last 20 seconds of your descent, the last
  moment a pull-up would have worked, and what went wrong.
- **Contract planner.** On MSN when no contract is tracked: your contracts ranked by what they pay
  for your time. StarScreen learns each contract's pay and time when you finish it.
- **Mining advisor.** Check a rock in the app's Mining page and the mining operator page says
  Crack it, Marginal or Skip it, with the value and the best refineries.
- **Trade copilot.** The TRADE page ranks runs by profit per hour, with a time for each, a run
  back from the best one's end, and how the cargo fits your hold.
- **Personal logbook.** The app's Logbook page: your sessions, earnings per session, personal
  bests. Kept on your PC.
- **Voice copilot.** Ask "how is my fuel", "when do we arrive", "who is shooting", "best contract",
  "best trade run", "is this rock worth it" or "server status". Fire from one side is called out.
- **Crew mode.** With a crew seat set, your crew sees your seat, the calls you press (Shields ready,
  Need repairs...), the target you mark and a shared note, over the Wing relay. Only what you
  press or type crosses the network, never game data.
- **Panel wall.** In the app's Wall layout page, put each panel where it sits. Hits sweep across
  the wall from their side, and panels without set pages start on one that suits their place.
- **Patch-day check.** After each game patch, StarScreen checks that the telemetry, Game.log and
  the game files still give it what it reads, and says what stopped working.
- **More hardware.** Guition JC8048W550 (5") and JC1060P470 (7" ESP32-P4) boards, StarScreen Panel
  windows for any monitor or small USB screen, a DIY build guide ([docs/DIY.md](docs/DIY.md)), and
  MQTT and JSON-over-UDP outputs for SimHub, Home Assistant and other tools on your network.
- **StarScreen splash** when a panel powers on.

Multifunction displays for Star Citizen on cheap ESP32 touchscreens, driven by the game's
official Telemetry SDK. Each panel shows live ship data and sends the game actions you touch.
Panels pick their visual theme from the manufacturer of the ship you sit in, or from a list of
generic themes.

Telemetry stays on your PC and the panels plugged into it. Support and privacy questions:
[GitHub issues](https://github.com/jade-on-mesh/StarScreen/issues).

```
 Star Citizen ──gRPC (localhost)──> starscreen-bridge.exe ──USB serial──> panels
  (your PC)        Telemetry SDK          (your PC)          COBS + CRC   Waveshare 7", CYD 4.0", CrowPanel 3.5"
```

## Boards

| Board | Layout | Sound | Connect |
|---|---|---|---|
| Waveshare ESP32-S3-Touch-LCD-7 (800×480) | Full MFD: 17 pages, page rail, action rail, caution strip | None built in; a buzzer or vibration motor on the Sensor header's GPIO6 (pick it in SET) | The port marked **USB** (native USB), not UART |
| Elecrow CrowPanel Advance 7.0" (800×480 IPS) | Full MFD, like the Waveshare | None used; a buzzer or vibration motor on the I/O header's GPIO19 | Its USB-C port (CH340) |
| Elecrow CrowPanel Advance 5.0" (800×480 IPS) | Full MFD, like the Waveshare | As the 7.0" | Its USB-C port (CH340) |
| Elecrow CrowPanel Advance 3.5" (480×320) | The same MFD, compact | Speaker on its SPK connector (onboard I²S amplifier) | Its USB-C port |
| ESP32-32E 4.0" "CYD" E32R40T / E32N40T (320×480) | Side panel: master caution, 10 lamps, power, gear, IFCS | Speaker on its speaker connector (DAC and onboard amplifier) | Its USB-C port |
| Waveshare ESP32-S3-Touch-LCD-4.3 (800×480) | Full MFD, like the 7" (same design, smaller glass) | As the Waveshare 7" | The port marked **USB** |
| Sunton ESP32-8048S070C (7", 800×480) | Full MFD | None | Its USB-C port (CH340) |
| Sunton ESP32-8048S050C (5", 800×480) | Full MFD | None | Its USB-C port (CH340) |
| Guition JC8048W550C (5", 800×480) | Full MFD (the Sunton 5" wiring) | None | Its USB-C port |
| Guition JC1060P470 (7" ESP32-P4, 1024×600) | Full MFD. Built with ESP-IDF (`firmware-p4-guition/`) with Espressif's JD9165 and GT911 drivers | None | Its USB-C port |
| M5Stack Tab5 (5" ESP32-P4, 1280×720) | Full MFD in landscape. Built with ESP-IDF (`firmware-p4-tab5/`). Finds which of the Tab5's three screens it has (ILI9881C + GT911, ST7123 or ST7121) at start-up; board details and screen tables from espp (MIT) | None | Its USB-C port |
| Waveshare ESP32-P4-WIFI6-Touch-LCD-7B (7", 1024×600) | Full MFD. Built with ESP-IDF (`firmware-p4-ws7b/`) with Espressif's EK79007 and GT911 drivers | None | Either USB-C port |
| StarScreen Panel (Windows, any size) | Full MFD, button panel or round gauge in a window, on any monitor or a small USB/HDMI screen | None | Runs on the PC: open one from the app's Wall layout page |
| Guition JC4827W543C (4.3", 480×272) | Full MFD, short layout. 4 MB flash: updates through the PC only | None | Its USB-C port |
| Waveshare ESP32-S3-Touch-LCD-2.1 / 2.1B (round, 480×480) | Round gauge: speed, altitude, heading, shields, hull, hydrogen, quantum, G, health. Tap for the next, hold for the previous; the bezel flashes on cautions | None | Its USB-C port |
| ESP32-2432S028R "Cheap Yellow Display" (2.8", 240×320) | Button box: master caution, and tabs for the lamps, power and gear, IFCS and settings. For the ST7789 versions build with `-DVMFD_CYD28_ST7789` | Speaker connector (DAC) | Its USB port |
| LILYGO T4-S3 2.41" AMOLED (600×450) | Full MFD | None | Its USB-C port |
| Waveshare ESP32-S3-Touch-AMOLED-2.41 (600×450) | Full MFD | None | Its USB-C port |
| LILYGO T-Display-P4 (ESP32-P4; 4.05" TFT 1168×540 or 4.1" AMOLED 1232×568) | Full MFD, landscape. Built with ESP-IDF (`firmware-p4/`); its firmware file is GPL-3.0 because it includes LilyGo's drivers | None yet | The **P4.U** USB-C port (right side) |

Every panel shows its firmware version at the top of **Settings** (the round gauge shows it for a
few seconds after starting).

The Sunton, Guition, round, 2.8", 2.41" AMOLED and T-Display-P4 boards are new in 0.3.4 and 0.3.5, the Guition 5" and 7" P4 in 1.0, and the M5Stack Tab5 and Waveshare 7B in 1.3; they haven't all been tried on the hardware
yet: their pins and timings come from the makers' examples and community board definitions. Tell
us how they do. To build a panel from loose parts, see [docs/DIY.md](docs/DIY.md).

## Quick start (Windows 11)

1. **Turn on telemetry in the game.** The StarScreen app checks this for you: if a game folder is
   missing a setting, its Status page shows **Switch on telemetry**, which adds the lines below
   (keeping your old file as `USER.cfg.starscreen.bak`). By hand: add to `user.cfg` in your game
   folder (for example
   `C:\Program Files\Roberts Space Industries\StarCitizen\LIVE\user.cfg`):

   ```
   server.game.telemetry.enabled = 1
   server.game.telemetry.trigger.actions.enabled = 1
   server.game.telemetry.debug.displayinfo = 1
   ```

   The second line lets panel buttons send actions. The third feeds the PERF page. You can also
   set these in **Options › Comms, FOIP, VR & Head Tracking**. Leave **Local Services Access** on
   **Local Only**: the bridge runs on the same PC, so nothing needs to listen on your network.

2. **Get StarScreen.** Download `StarScreen-windows.zip` from the
   [releases](https://github.com/jade-on-mesh/StarScreen/releases), unzip it anywhere and
   double-click **StarScreen.exe**. Its window has everything:

   - **Status:** the game link and the panels connected.
   - **Flash a panel:** lists the USB ports with what's on them, checks the chip, and writes
     StarScreen to a new board. No Python or esptool needed (the images come with the zip, or are
     downloaded from the release).
   - **Options:** every bridge option as a switch or a box (ship models, trade, Game.log, voice,
     Starglance, wing relay, panel pages, demo...). Saving restarts the bridge.
   - **Updates:** updates the bridge and the panels from GitHub.

   StarScreen keeps running after you close the window; start it again to reopen the window, or
   pick **Start with Windows** in Options. Its log and settings are in `%LOCALAPPDATA%\StarScreen`.

   **Waveshare 7":** the board has a small UART switch, **UART 1** or **UART 2**. Boards often
   arrive set to UART 2; put it on **UART 1** before you flash it, or the PC can't reach its
   bootloader. After that StarScreen talks over either USB-C port: the one marked **USB**, or the
   one marked **UART** (with the switch on UART 1).

   The resistive CYD asks you to tap four corner arrows on first boot. Hold the screen while
   powering on to calibrate again.

3. **Play.** Start the game. The panels show **WAITING FOR BRIDGE**, **NO GAME** or
   **CONNECTING** until data flows. A Waveshare 7" on its UART port that never gets past **WAITING FOR
   BRIDGE** has its UART switch on UART 2: move it to UART 1, or use the port marked USB.

**Command line.** `starscreen-bridge.exe` in the same zip is the same bridge with a console,
for scripts and the options below. `starscreen-bridge.exe --flash` flashes a panel from the
command line. Prefer esptool? Every image goes at address 0:
`esptool --chip esp32s3 --port COM5 write_flash 0x0 StarScreen-waveshare7.bin` (`esp32` for the
CYD).

**Build it yourself:** VS Code with the PlatformIO extension, open `firmware` and pick an
environment (`waveshare7`, `crow70`, `crow50`, `crow35`, `cyd40`). For the bridge:
`winget install Rustlang.Rustup`, `winget install protobuf`, then in `bridge`:
`cargo build --release` (command line) or `cargo build --release --features app` (StarScreen.exe).

Try everything without the game: **Demo flight** in Options (or `starscreen-bridge.exe --demo`) flies a scripted 100-second lap
(board, power up, take off, quantum jump, combat, mining, land) in a different maker's ship
each lap, through the SDK's own mock game server.

## Bridge options

| Option | What it does |
|---|---|
| `--demo` / `--demo-ship DRAK` | Demo flight, all ships or one maker |
| `--replay FILE` | Replay a capture recorded with the SDK/StarDeck `capture` tool |
| `--passphrase X` | Use this passphrase instead of the one in your profile (`VMFD_PASSPHRASE` also works) |
| `--game-dir DIR` | Your Star Citizen folder, if not under `C:\Program Files\Roberts Space Industries` |
| `--port COM7` | Only use these ports (repeat for several). Default: scan ESP32-style USB serial chips |
| `--scan-all` | Scan every serial port |
| `--list-ports` | Show ports with their USB ids and exit |
| `--record-wire FILE` | Record what a panel receives, for the simulator |
| `--ship-models` | Draw your actual ship (and a target) on the hologram, from FleetYards.net models in the cache (see below). Off by default |
| `--fetch-models SHIPS` | Download models into the cache and exit: `all`, or names, e.g. `"Cutlass Black,Gladius"` |
| `--model-cache DIR` | Where the models are kept (default `%LOCALAPPDATA%\StarScreen\models`) |
| `--role COM5=FLT,NAV` | Give a panel its pages (repeatable). See **Several panels** |
| `--mirror COM5,COM7` | These panels follow each other's page (repeatable) |
| `--swap` | Picking a page another panel shows gives that panel your old page |
| `--no-record` / `--flights DIR` | Don't record flights / where to keep them (default `%LOCALAPPDATA%\StarScreen\flights`) |
| `--trade` | Trade prices from UEX for the TRADE page. See **Trade** |
| `--game-log` | Read the game's Game.log: deaths, crashes and ships destroyed, contracts, blueprints, injuries, purchases and fines, your party and server. See **From Game.log and your game files** |
| `--voice` / `--speech` | Voice commands and spoken warnings / spoken warnings only. See **Voice** |
| `--wake WORD` / `--tts-voice NAME` | The wake word (default `computer`) / which Windows voice speaks |
| `--wing HOST:PORT --wing-key PHRASE --wing-handle NAME` | Join a wing through a relay. See **Wing** |
| `--wing-relay 0.0.0.0:7741` | Run the wing relay on this PC |
| `--starglance` | Show your Starglance wing (ship, place, hull, shields) on the WING page. See **Wing** |
| `--versemfd` | Take VerseGuide's values from VerseMFD's StarScreen module instead of StarScreen's own navigation (Options → Navigation). See **VerseMFD and VerseGuide** |
| `--no-showlocation` | Don't read /showlocation positions from the clipboard |
| `--no-locate-keys` | The Locate button doesn't type /showlocation into the game |
| `--planetfab-dir DIR` | Where your PlanetFab exports are (default `Documents\PlanetFab`). See **Planets and moons** |
| `--update` / `--no-update-check` | Update the bridge from GitHub now / don't check at start. See **Updates** |
| `--crew-seat SEAT` | Crew mode: your seat (Pilot, Gunner, Engineer...). Needs `--wing`. See **Wing** |
| `--mqtt HOST[:PORT]` / `--mqtt-prefix P` / `--mqtt-user NAME` | Send every field to an MQTT broker on this PC or your network as `<prefix>/<field>`; the password comes from `STARSCREEN_MQTT_PASSWORD` |
| `--udp-json HOST:PORT` | Send the whole state as JSON over UDP ten times a second, to this PC or your network |

**Other serial devices.** The bridge only listens when it probes a port: it opens it, waits
2.5 s for a panel's HELLO, and closes it again. A port that didn't answer is left alone for 30 s.
If a radio or flight controller shares a COM port range with your panels, use `--port` to name
the panels' ports and the bridge won't touch anything else.

**Ship hologram.** The SHIP page draws the ship you fly as a hologram of light: tens of
thousands of glowing points that pick out its panel lines, canopy frames and hatches, shaded by
how exposed each spot is on the full model. It banks and climbs smoothly with you, you can turn
and zoom it, and an area with a warning light glows amber or red with the same detail. Without
`--ship-models` it's a generic ship of ours. For your real ships, download their models from
[FleetYards.net](https://fleetyards.net), the community ship database, once:
`starscreen-bridge --fetch-models "Cutlass Black,Gladius,Prospector"` (or `all`, a few hundred MB).
Then run with `--ship-models`: the bridge turns each model into points on your PC (a few seconds
per ship, the first time; they're kept next to the model in the cache) and sends the panels only
those. It never contacts FleetYards while you play, so which ship you fly stays on your PC.
The 2.8" and 4.0" CYDs have no PSRAM for the glow, so they keep the solid, outlined model.

## Pages (MFD)

| Page | Shows | Buttons |
|---|---|---|
| FLT | Speed, compass, G, VSI, fuel, boost, altitude, mode, gear | Gear, lights, NAV/SCM, decouple, VTOL, G reset, ATC |
| SHIP | Self status: your ship's solid hologram with its shield faces around it (a side flashes when hit; an area of the ship turns amber or pulses red with its system's warning light), gimbal mode, weapon group, shield and hull, each gun ready or not | Gimbal, shields, weapons, stagger, ping |
| SYS | Shield faces (adapts to 1, 2 or 4), hull, 9 power groups | Power, shields, thrust, weapons, doors, locks, lights |
| QT | Drive state, spool and calibration rings, destination, ETA, distance | QT mode, engage, NAV, SCM |
| WPN | Preset, each weapon's power/ready/group, countermeasures, settings | Gimbal, stagger, lead/lag, fade, precision, charged ping (hold) |
| CMBT | Target (name, maker, range, closing speed, aspect, hull, shield faces, subsystems, its outline turned to its aspect), a hit ring showing where hits land, a one-minute shield/hull timeline with hit and missile marks, kills/deaths, combat log | Cycle target, decoy, noise |
| IFCS | 12 flight-control settings, tap to toggle. On Aegis and Anvil: the game's Configuration screen, FLIGHT / GUNNERY / HUD lists of switches | G reset, limiter ±, night vision, advanced HUD |
| OPS | Context buttons for mining, salvage or scanning; in mining, a keypad for a rock's signature, or its mass and resistance (does your laser break it?) | Seat mode switches |
| VIT | Vitals with a heart monitor trace, and environment | Helmet, torch, visor, mobiGlas, star map |
| NAV | Navigation (StarScreen's own from /showlocation and StarMap, or VerseGuide's): a destination picker, a heading tape with your heading and the destination's, a turn arrow and instruction, distance, ETA, the planet or moon you're on with you, the destination and the route, latitude, longitude, altitude and sunrise/sunset, and where you are | Locate, Destination, QT mode, NAV/SCM, star map |
| MAP | Star map in the mobiGlas's style: the system's star, planet orbits in order, belts and gateways, you on your planet or moon, the quantum destination, and your mission's waypoint. Tap MY LOCATION for your planet and its moons; with VerseGuide, the planet view shows the globe of the body you're on with you and the destination. Charted: Stanton, Pyro, Nyx | QT, lights, gear |
| MSN | The tracked contract: title, giver, objectives done, time left, how long you've had it, the current objective, the place it names (with a jump to the map), and the objectives already done; where you are: location, jurisdiction, armistice, CrimeStat and UEC | mobiGlas, star map |
| TRADE | What the terminal where you are buys and sells (price, stock), and the best runs from it for your ship's hold | Refresh |
| WING | Your Starglance wing (ship, place, hull and shield bars, status, warning lights), or who is online through the relay, with pings | |
| LOG | Flight recorder: every flight recorded; play one back on the panels with pause, seek (drag the bar) and marks for quantum jumps, combat, landings and deaths; and its debrief | Play, pause, live, record |
| LOOT | What you've looted, what can turn up where you are, what's on you and where you've left your things | |
| TIMERS | What you're waiting on, soonest first (contract, refinery, timers), and the Executive Hangar's lights, countdown and next openings | New timer, set the hangar by its lights |
| PERF | FPS, frame/GPU/thread times, VRAM, ping, loss, server FPS, shard | |
| SET | Theme picker, on-foot and unknown-ship theme, night auto, follow the situation, screen effects, brightness, volume, what the spare pin drives, updates (check, update bridge, update this panel; on Android, update app) | |

With **Follow the situation** on, the bridge puts the pages that help on your panels (see
**Several panels**): on foot VIT, MSN, TRADE, MAP and NAV; QT while the drive aligns or travels;
CMBT in combat (for 20 s after the last hit, missile or major shield warning); OPS in a
mining, salvage or scanning seat; FLT and NAV flying.

**On foot** (out of a vehicle, walking or on EVA) the panels switch to the on-foot theme and only
offer the pages that make sense there: VIT, MSN, RES, TRADE, MAP, NAV, LOOT, TIMERS, WING, PERF and SET. Flight,
quantum, ship systems, weapons and the other ship pages come back when you sit in a ship.

The star map is a chart, not a radar: the game sends where you are as names (system, planet,
moon, place), never coordinates, so distances aren't to scale and a station the chart doesn't
know is placed at a fixed spot near its planet.
A page you pick yourself stays until what you're doing changes entirely (see **Several panels**).

Dangerous actions need two taps (jettison volatile cargo). Charged ping is press-and-hold: the
hold time is sent as the game's `hold_ms` (up to 10 s).

## Themes

**AUTO** picks the theme from the ship's maker code; unknown makers use the theme you set as the
fallback (StarTrip by default; Settings calls it the theme **On foot and unknown ships**). On foot
the panels always use that theme. Panels still on the old default (Glass cockpit) move to StarTrip
once; pick Glass again in Settings to keep it. **Night red** takes over while canopy night vision is on, if
you allow it.

| Theme | Picked for | Look |
|---|---|---|
| Drake | DRAK | Matched to the Command Module: olive CRT with scanlines in a thick charcoal housing, spaced monospace type, amber-outlined lamp keys, glowing orange keypad, cream title band and active tab, square slide switches |
| Origin | ORIG | Matched to the 325a cockpit: dark blue glass, ice-blue linework, condensed oblique type (Barlow Condensed), slanted lamp tabs, capsule toggle column, chevron paging, fuel ring, zoned HUD bars, altitude tape |
| Aegis | AEGS | Matched to the Gladius: teal glass, white text, boxed lamp tabs, hatched title band, checkbox toggles, pill switches |
| Anvil | ANVL | Matched to the Asgard: green phosphor with scanlines, corner brackets, lamps in a console grid, solid title bar, lit value blocks, boxed guns |
| RSI | RSI | Matched to the Skylark: white type on slate glass in a brushed silver bezel, white-ringed rounded lamp keys that turn orange for attention, a dark bezel strip of switch names with orange bars, thin title band between slanted chevron boxes, red lights for settings that are off; lamp keys stand in the strip beside the screen |
| RSI (Zeus) | RSI Zeus-class ships | Matched to the Zeus: white bold italic type on slate glass in a blue-steel housing, lavender-ringed lamp keys in two columns at the top of the side strip, switch tags with orange bars below them, solid lavender title band, steel-grey tabs. Picked by ship class, ahead of the maker theme. |
| MISC | MISC | Matched to the Starlight: cream-gold bold italic type (Exo 2) on olive glass in a thick slate bezel, gold-outlined lamp keys, teal for whatever is on, teal and gold tabs, gold-outlined title band with staggered teal arrow boxes |
| Crusader | CRUS | Matched to the Intrepid: narrow white italics (Sofia Sans Condensed) on charcoal glass in a dark bezel with a thin blue inner line, blue-ringed lamp keys in two columns on a pillar beside the screen, toggle tags with cyan bars along the top, dark grey title band between blue-outlined boxes, pill switches |
| Argo | ARGO | Matched to the M.O.L.E: charcoal rugged tablet bezel, orange linework, amber lamp pod, white toggle lights with red captions, thin-rule title, numbered shield faces |
| Consolidated Outland | CNOU | Matched to the Nomad: slate glass with a lit teal trim, squared type (Chakra Petch), chunky rounded lamp keys, grey toggle tabs with yellow bars, flat grey title band, buttons with white end bars, hatched idle tabs |
| Banu | BANU | Matched to the Defender: red-black glass in a glowing coral wing frame, wide type (Michroma), solid red lamps, yellow toggle bars and active tab |
| Aopoa | XNAA | Matched to the San'tok.yai: pale italics (Titillium Web) on slate-blue holo glass with a glowing cyan foot line and cyan triangles, blue-ringed lamp keys, translucent tags with lime bars, blue title band between lime-outlined boxes, lime active tab and switches |
| Gatac | GAMA | Matched to the Syulen: holographic violet glass in a glowing neon tube frame with a slanted corner, violet outlined lamps, HUD tags with cyan bars, pink-to-violet title band with staggered arrow boxes |
| Vanduul | VNCL | Matched to the Scythe: smoky glass panes with no bezel, white bold italic type, slanted violet neon lamp keys with yellow for attention, lavender pill tags that glow violet when on, navy title band outlined in blue |
| Esperia | ESPR | Matched to the Stinger: pale lavender wide rounded type (Audiowide) on dusky glass framed by glowing violet lightning veins, round lamps, outlined pill tags, slate title band outlined in lavender, periwinkle tabs, violet pill switches |
| Tumbril | TMBL | Matched to the Cyclone: charcoal screens with cut top corners in a chunky mustard housing with an orange glow along the top, cyan-lit lamp keys, dark switch keys with cyan lights, silver title band between cyan-outlined boxes, red for settings that are off |
| Grey's Market | GLSN, GREY | Matched to the Basher: green phosphor on a scanlined CRT in a thick rusty housing with amber side lights, blocky monospace type (Kode Mono), a 5 x 2 key pod, a black keypad that rings green, a lit striped green title bar with dark capitals, green and red block switches |
| Greycat | GRIN | Matched to the UTV: cream and orange on black glass in a chunky grey housing with orange trim, rounded-square type (Orbitron), solid orange lamp tiles, tan utility buttons, tan-ruled title band between orange arrow tiles, red lights for settings that are off |
| Mirai | MRAI | Matched to the Guardian MX: deep navy hexagonal screens with glowing magenta side edges, slanted light-blue lamp tabs, light-blue HUD tags with magenta bars, navy title band between double-chevron boxes, pink for settings that are off |
| Kruger | KRIG | Matched to the L-22 Alpha Wolf: mint on black in deeply rounded screens, rounded geometric type (Exo 2), round lamp buttons, side pods with right-set switch names and small bars, mint-tinted title band, olive idle tabs |
| StarTrip | on foot and unknown ships (default) | An original take on the 24th-century starship console look: elbow bars, pill buttons and pastel blocks on black, in Antonio (an open-licence tall condensed face). **StarTrip reversed** (a switch in a panel's Settings) puts the elbow, the page list and the title on the right and the page's buttons on the left |
| Glass cockpit | | Airliner black with green, magenta, amber |
| Steam gauges | | Bezels and needle dials |
| Phosphor CRT | | Green monospace with scanlines |
| Vector wireframe | | Outlines only, cyan |
| Night red | night vision | Dark-adapted red |
| High visibility | | Larger text, heavy borders, shape-coded warnings |

**Choosing themes.** Settings has two levels:

- **Every ship uses**: AUTO picks each ship's theme from its class (the Zeus) or maker. Picking any
  other theme here, generic or a maker's, applies it to every ship.
- **This maker's ships use**: while you're in a ship, you can switch its maker to one of the
  generic themes (StarTrip, Glass cockpit, Steam gauges, Phosphor CRT, Vector wireframe, Night red,
  High visibility), or back to its own. The choice is kept per maker; makers with an override are
  listed, with a button to clear them all. A theme picked for every ship takes priority.

Night red still takes over while the canopy's night vision is on, if that option is enabled.

Themes can go beyond colour: each one picks a **chrome** (where pages, lamps and buttons live), a
**shape** for buttons and lamps (rectangle, slanted, capsule), a **frame** for panels and a
**typeface**. Origin is the first theme rebuilt from in-game reference screenshots; the other makers
follow as references come in. Themes use no game artwork, logos or fonts: lookalike typefaces are
open-licence fonts (see `firmware/lib/vmfd_core/src/fonts/`).

**Readable in every theme.** `vmfd_theme_check()` tests every text/background pair of every
theme against WCAG contrast (4.5:1), including button text on accent fills and lamp text on lit
and unlit lamps. The simulator and CI fail on any miss, and the firmware reports one over the
link at boot. Add a theme by adding one entry to `firmware/lib/vmfd_core/src/vmfd_theme.c`.

## Cockpit feel: power-up, page changes, damage and sound

- **StarScreen splash.** When you switch a panel on, it shows the StarScreen splash for about five
  seconds: a burst of stars, the mark sweeping in, the name, the firmware version and whether the
  bridge has answered yet. Tap to skip it. With effects off it is a still card for 1.6 seconds.
- **Power-up.** When the ship's power comes on, each maker's screens start their own way: Drake,
  Grey's and Consolidated Outland screens warm up like a CRT; Origin, RSI, Crusader and Mirai
  sweep on; Aegis, Anvil, Argo, Greycat, Kruger and Tumbril print a self-test; Banu, Aopoa, Gatac,
  Esperia and Vanduul resolve like a hologram; StarTrip fills in coloured blocks.
- **Page changes** are each maker's too: a chevron sweep (Origin), a CRT roll (Drake), a shutter
  (Aegis, Anvil), an iris (Banu, Esperia, Mirai), a fade (RSI, Crusader), coloured bars (StarTrip).
- **Damage.** Screens glitch with recent hull damage, flash on a heavy hit, and flicker with a
  low hull. When every power group drops at once (an EMP) the screens black out with static and
  power up again when power returns. With the ship's power off they go dark. A page whose system
  has no power is veiled: WPN says *weapons offline*, QT *quantum drive offline*, CMBT and SHIP
  *sensors offline*. Turn all of it off with **Screen effects** in SET.
- **Sound.** A small synthesizer on the panel, no samples: each maker has its own button click,
  page sound and power-up (Drake's chunky relays, Origin's glass, Aegis' double tick, Aopoa's
  bells, StarTrip's chirps...). Alerts are the same everywhere so they always mean the same thing:
  a caution chime, a master warning, the missile tone (repeating while the warning lasts), a hit
  thump, a sonar ping, the EMP zap. Volume is in SET. The `sounds` folder of the ready-to-flash
  package has every sound as a WAV file.
- **Buzzer or vibration (Waveshare 7").** It has no speaker, but its Sensor header's GPIO6 is
  free: in SET, make it drive a passive buzzer (plays the sounds' notes) or a small vibration
  motor through a transistor (buzzes on hits).

## Several panels

With more than one multifunction panel the bridge makes them work as one cockpit. Each starts on
its own page: FLT, SYS, CMBT, NAV, WPN, MAP... in the order they connect, or the pages you give
with `--role COM5=FLT,NAV` (the first is shown at start; see `--list-ports` for port names).
`--mirror COM5,COM7` makes panels follow each other. Voice page commands and *battle stations* go
to the panel you touched last.

**A page you pick stays.** Picking a page on one panel never changes another. The bridge leaves
that panel alone until what you're doing changes entirely; it works out the context from the game's
telemetry and Game.log:

| Context | What starts it |
|---|---|
| On foot | Walking or on EVA, inside a ship's corridors too |
| Firefight on foot | Your health falling fast outside armistice, or Game.log saying you destroyed a ship or lost yours in combat (lasts 30 s) |
| In a ship | Sitting in it; another ship is another context |
| Combat in a ship | Hits, missiles, major shield warnings, or a close target in a weapons seat mode (lasts 20 s) |

Inside one context (quantum travel, mining, a trade terminal, a new contract) only the panels you
haven't picked a page on change, and they never take a page another panel shows.
`--swap` brings back swapping: put a page another panel shows on yours and that panel takes your
old one.

## Voice

`--voice` listens through your PC's microphone with Windows' built-in speech recogniser (no
install, nothing leaves your PC): say the wake word and a command.

- *computer, show map* (flight, ship, power, quantum, weapons, combat, target, mission, trade,
  recorder, debrief, wing, settings, navigation, vitals, performance...)
- *computer, gear down / gear up / lights on / open doors / lock doors / shields off / power on /
  nav mode / combat mode / quantum mode / decouple / night vision / request landing / call ATC / hail (or hail target) / flight ready / ping*
- *computer, status report*: hull, shields, fuel and location, spoken
- *computer, battle stations* (or *red alert*): combat on your main panel, systems on the next
- *computer, play the radio*, *play TPR*, *play HCN 1*, *stop the radio*, *turn it up*, *turn it down*: see [Radio](#radio)
- *computer, stop listening* or *computer, voice control off*: it says "Voice recognition off." and every command is ignored until *computer, voice control on* or *computer, start listening*

Commands that set a state are skipped when the ship is already in it (no gear up when you said
down). Spoken warnings (`--speech` on its own, or with `--voice`): power failure, incoming
missile, hull at half and critical, shields down, hydrogen and quantum fuel low, quantum drive
calibrated, arriving. The panel shows what it heard. If Windows has no recogniser for your
language, the bridge says so and keeps the spoken warnings.

Warnings say only what is happening: nothing while the ship is off or its gauges settle,
hydrogen only with the engines running (sitting in a ship with engines off, or switching them off
before powering down, says nothing), and fuel only after it has read low for 3 s. A hit's side is
named only when one shield face clearly took it; shields draining together, or moving power
during an SCM/NAV switch, isn't fire, and hull hits with no shield to tell the side are just
"taking fire".

**Speech engine.** Windows' own recogniser, or **Vosk** (alphacephei.com/vosk, Apache-2.0): an
offline engine that works on Windows and Linux and doesn't depend on Windows' speech setup. Pick it in
**Options › Voice › Speech engine** and click **Download Vosk**: the library (0.3.45, from Vosk's
GitHub releases, checked against its SHA-256) and the small English model (alphacephei.com, about
40 MB) go to StarScreen's data folder. Nothing of Vosk ships with StarScreen, and what you say never
leaves your PC. **Teach** a command that Vosk mishears: say it three times and the ways it heard you
become more ways to say it (`voice_aliases.json`). On Linux StarScreen listens through PulseAudio or
PipeWire (`parec`), or ALSA (`arecord`).

**If it never hears you.** With **Voice commands** on, **Options** shows the microphone level, the
recogniser and input in use, and the last thing heard (also as `voice:` lines in the log):

- *No sound*: StarScreen listens to the Windows default recording device unless you pick a
  microphone; VoiceAttack may be set to a different one. Pick the same microphone in both.
- *Hearing you, nothing recognised*: say the wake word first (*computer, gear down*). "Not sure"
  lines show what it thought it heard. The recogniser used is the one set in Windows (**Settings ›
  Time & language › Speech**), the same one VoiceAttack uses by default.

## Ships from your game files

On by default when Game.log is on (**Options › Ships from your game files**, or `--no-game-models`).
When you board a ship, the bridge finds it in the game's own database and reads its model and
animations from Data.p4k (a few seconds the first time per ship and patch, then kept in
`%LOCALAPPDATA%\StarScreen\gamemodels`). The panels get the outline, faces and hologram points as
before, each piece tagged with the part it belongs to, and then, while something moves, where
each moving part is. The game's telemetry says when the gear, VTOL or transformation changes; the
parts follow the game's own animations at the game's speed.

- Every ship the game animates is covered: there is no list of ships to keep up to date.
- Landing gear kept as separate rigid models is added at its hardpoints; bent (skinned) gear legs
  aren't drawn yet.
- Nothing from the game's files leaves your PC, and none of it ships with StarScreen.
- Without Game.log, or with it off, the FleetYards models (`--ship-models`) are used as before.

## Radio

The **RADIO** page and **Options › Radio** play internet radio through your PC's sound output or the
speaker of a panel that has one (CrowPanel 3.5", CYD 2.8" and 4"). Six stations are in:

| Station | In the 'verse | Say |
|---|---|---|
| [The People's Radio](https://thepeoplesradio.space) | 1337.0 | *play TPR*, *play The People's Radio*, or just *play the radio* |
| HCN Radio One | 305.5 | *play HCN 1* |
| HCN Radio Two | 315.0 | *play HCN 2* |
| HCN Investigative | 319.7 | *play HCN Investigative* |
| HCN Beats | 320.0 | *play HCN Beats* |
| HCN Classical | 317.9 | *play HCN Classical* |

HCN's stations and logos are here with HCN's permission: [hcnradio.com](https://www.hcnradio.com/).

Touch a station's logo at the bottom of the RADIO page (swipe the row for more), click it in the app,
or say it after *computer* or to your companion. *Put on*, *tune to* and *switch to* work like
*play*, and so do the frequencies (*tune to 305.5*). *Play the radio* always means The People's
Radio; the Play button starts the station you had last. *Stop the radio*, *turn it up* and *turn it
down* do as they say, and the radio dips while the companion talks. (The small CYD panels show the
stations by name: they have no memory for pictures.)

The page shows the station, the track, the music's waveform in step with the speakers, and the
song's cover: the one the station shows for it, else the album's from Apple's public search by artist
and title. Only when there's no cover does it show the station's logo.

StarScreen decodes the stream (Shoutcast or Icecast; MP3, AAC and AAC+) on your PC; a panel with a
speaker gets it as 16 kHz audio over its link. The address of any other station can go in **A station
of your own**: it joins the row, and *play the radio* then plays it. Song requests go to The People's
Radio, whatever is playing.

## Voice companion

In the app, **Options › Voice companion**: add your ElevenLabs API key, press **Load my voices**,
pick one, pick a brain and add its key (or agent ID, or the address of a model on your PC), set a
talk key, and **Save**. Windows only for listening and speaking.

- **Talk:** hold the talk key (F8, Mouse4, CapsLock...) while you speak, or with voice commands on
  say *computer, let's talk* and then your question.
- **What it knows:** RSI's [Galactapedia](https://robertsspaceindustries.com/galactapedia), the
  'verse's own encyclopedia, comes first. StarScreen keeps an index of all its articles' titles and
  tags on your PC (refreshed weekly, through the Star Citizen Wiki API's copy), finds the best few
  for each question there, and hands the brain the best one in full (with its facts: affiliation,
  jump points, founding...) and two more in part; articles are kept a month. The
  [Star Citizen Wiki](https://starcitizen.tools) (CC BY-SA) fills in what the Galactapedia doesn't
  cover. It answers in character in a sentence or three. The conversation shows in the app.
- **Speakers:** pick where the companion's voice plays (Options › Voice companion › *Speakers*): your
  speakers, a headset or any other output, with *Test* to hear which is which. If the one you picked
  is unplugged, the default plays it.
- **Your own game stays home.** Questions about your ship and session (fuel, arrival, who is
  shooting, where you are, status, best contract, trade run, this rock, servers) are caught before
  anything is sent and answered on your PC by the Windows voice. The brain gets your words and the
  wiki text, plus (only if you turn on *Tell a cloud brain about my flying*) a short summary of your recent
  sessions, the places you go and how the ship stands, so it can have thoughts about your flying.
  It's off by default, and while it's off a cloud brain hears nothing from the game.
- **Warnings in this voice** (optional): the fixed warnings (*Shields down.*, *Incoming missile.*...)
  are made once in your ElevenLabs voice and kept in `%LOCALAPPDATA%\StarScreen\voice_cache`.
  They're fixed phrases, so no game numbers are ever sent.
- **Stays in the 'verse:** it never mentions a game, players, developers, servers or lore; it
  greets you in words when called ("Yes?", "Go ahead."), never the same line twice running.
- **Crew moments** (on by default): a word in character when you power up, jump, drop out of
  quantum, land, take off, score a kill, take a contract or go down, with a cooldown for each. The
  lines are fixed text voiced once and kept on your PC, so nothing from the game is sent.
- **No dead air:** when a reply takes more than a second it says a short line first ("Let me
  check the archive."), and on a calm flight it now and then says something unprompted, at most
  twice until you talk, and only while you're in the 'verse: not with the game closed, at the main
  menu or on a loading screen. Those remarks get no game data either.
- **Conversations:** when it asks you something, answer: it listens a few seconds for your reply
  (no wake word, no key) and the talk goes on, ten turns at most in a row; say nothing and it drops.
  It asks back now and then itself, and closes without a question once you're done.
- **About this place:** *computer, what is this place?*, *tell me about this place* or *where am I?*
  (or the same asked in conversation) and it tells you the lore of where you are: the place, then
  its planet or moon, from the Galactapedia. Only the place's name goes to the lookup and your
  brain, and only when you ask. Without the companion, *where am I* still gets the ship's directions.
- **The time:** *what time is it?* or *what's the date?* is answered from your PC's clock in
  Standard Earth Time (UTC), with the year as the 'verse counts it (2026 is 2956), in its voice.
  *What's the local time?* on a planet or moon gives the time by the sun where you stand (a 24-hour
  clock over that body's own day: noon when the star is highest) and when it next rises or sets. The
  Navigation screen shows the local time while you're on a planet or moon, and the arrival card shows
  it under the photo of a known place.
- **Where to buy it:** *where can I buy an Arclight pistol?*, *who sells the Pembroke helmet?* and
  the companion finds it in Cornerstone's [Universal Item Finder](https://finder.cstone.space) (by
  Meepowski, used with his permission), says the cheapest shops (in your system first) and their
  prices, and the panels show a card with its picture and shops.
- **Where to loot it:** *where can I loot an FS-9 LMG?*, *where does the Arrowhead drop?* and the
  companion says which kinds of place have it in their crates, lockers and weapon racks (caves,
  derelicts, distribution centres, ASD facilities, underground facilities…), its best rarity there,
  and the nearest such place, with a card on the panels. *Where can I buy …* adds where it turns up
  as loot too, and *what loot is here?* tells you about the place you're at. It's read from the
  game's own loot tables on your PC; the Resources page shows the loot of the place you're at.
- **The market:** *what's the price of Laranite?*, *where can I sell Quantainium?*, *what's the best
  route for Agricium?*, *what are the most profitable trade routes?*, *what's the ROI on medical
  supplies?*, *is anyone selling a Sadaryx on the marketplace?* are answered from
  [UEX](https://uexcorp.space)'s market data: best sell and buy prices, the most profit per SCU and
  return on investment in your system, and players' marketplace listings, with a card on the
  panels. The prices are fetched whole and the runs worked out on your PC: no position is sent.
- **Memory:** the conversation carries over between sessions, and so does anything you ask it to
  remember (*remember that I fly for the Wildcats*); *forget that…* or *forget everything*. Kept in
  `companion_memory.json` on your PC.
- **Voice sound:** as it is, a comms radio or inside the helmet. While it speaks, the panels show its
  waveform, kept in step with what the speakers are playing.
- **A model on your PC** as the brain also gets the ship's state (hull, shields, fuel, place,
  contract), so it can talk about it in its own voice; a cloud brain does only with *Tell a cloud brain about my flying* on.
- Your words go to ElevenLabs (speech to text and the voice) and to the brain you chose, under
  their terms and on your account. Keys are kept in `companion.json` in StarScreen's data folder
  and never shown back in the app; **Remove keys** deletes them.
- Use voices you have the rights to: ElevenLabs needs the speaker's consent for a cloned voice.

## Flight recorder

Every flight is recorded on your PC: what the panels were shown, 20 times a second, from taking a
vehicle until you've been out of it for a few seconds. The LOG page lists them; tap one for its
debrief (flight time, distance and top speed under your own engines, quantum jumps and distance,
time in combat and hits taken, hull lost, kills and deaths, landings, route) and *Play* to play it
back on the panels: pause, *Live* to go back, drag the bar to seek. Marks on the bar show quantum
jumps, combat, landings and deaths. While playing back, the top bar says REPLAY.

## Trade

With `--trade` the bridge downloads UEX's whole market (every trade terminal and price, from
[uexcorp.space](https://uexcorp.space)'s public API, prices reported by players) at start and every
half hour, and works out on your PC which terminal you're at, what it buys and sells, and the best
runs from it within the system for your ship's hold (the hold from the ship's FleetYards data,
when you've downloaded its model). Nothing about you is sent to UEX: not even which station you're
at. The SDK gives no cargo manifest, so the page doesn't know what you're carrying.

## Combat

The game's telemetry gives shields per face, overall hull, power and the warning lights, but no
targets, no hit directions and no damage per part. So:

- **Hits** are inferred: the side a hit came from is the shield face that dropped (quadrant
  shields give front, back, left, right; front/back shields give two sides; bubble shields light
  all round). Hull damage with no shield to tell the side lights all round.
- **EMP** is inferred: every power group switching off in the same frame, while not landed.
- **Damage areas** on the solid hologram follow the warning lights: radar on the nose, power and
  cooling in the middle, weapons on the wings, thrusters and the quantum drive at the tail.
- **The target** half of CMBT is ready for when CIG adds targets to the SDK. Until then only the
  demo fills it, and the page says so.
- **The combat log** shows incoming missiles and heavy hull hits from telemetry. With
  `--game-log` it also shows your deaths, crashes and ships destroyed (yours, and the ones you
  destroyed, with who and how) from the game's own Game.log. Star Citizen 4.9 and later no longer
  write the old `<Actor Death>` kill lines, so kills of people on foot can't be shown. That file
  isn't one of the SDK's interfaces, so it's off unless you ask.

## From Game.log and your game files

With **Combat log from Game.log** (`--game-log`) on, the bridge reads what the game writes about you
in its own log, and what its own files say about the build you have installed (Data.p4k). Both are
read on your PC; nothing is uploaded and nothing from the game ships with StarScreen.

| What | Where it shows |
|---|---|
| **Blueprints**: each new one pops up as it arrives; the ones you own are kept between sessions, and caught up from the game's older logs the first time | A toast; MSN counts them |
| **The tracked contract's blueprints**: how many of the ones it can give you aren't yours yet, and the chance that completing it gives you one | MSN |
| **Contracts**: accepted, completed, failed or abandoned; pickups and deliveries done on a hauling run | Toasts, MSN, the log |
| **Injuries** by body part (minor, moderate, severe) | VIT (a chip on small screens) |
| **Monitored space, private property, impound zones** | MSN |
| **Purchases, fines, crimes, impounds, insurance claims**, and the aUEC gained or spent since you joined the server | The log, toasts for fines; MSN |
| **Your party, and who's aboard** a ship you're in | WING |
| **The server**: shard, region and how long you've been on it; CIG's server status (status.robertsspaceindustries.com) | PERF |
| **Death recap**: what killed you (a crash: which part and how fast; your ship destroyed: by whom) and your hull, shields, speed, altitude and health in the seconds before | The KIA screen |

From the telemetry, every panel also gets:

- **An arrival title**: the place's name across the screen for a few seconds when you arrive
  somewhere new.
- **Fuel**: how long the hydrogen lasts at the current burn, and how many quantum jumps like the
  last one the tank still allows (FLT, QT).
- **The contract clock against the jump**: on QT, whether you'll arrive before the tracked
  contract's deadline, and a buzz a minute before a jump ends.
- **Crash warnings that know your ship**: SINK RATE and PULL UP over any page, worked out from the
  distance your ship needs to stop a descent. Each ship starts at a careful 2 G of upward thrust and
  learns what it can really do from your own flying (kept per ship).
- **A shield bubble** around the hologram, shaped to the hull and as bright as each shield face,
  with a ripple from the side that's hit.

**From your game's files**, once per game build (a few seconds; kept in StarScreen's folder under
`gamedata`): every contract that pays blueprints with its odds, every blueprint, every rock type
with its minerals and how likely each is (Rock calculator › Materials in the app), the ships' mining
constants, and the game's names for items.

## Wing

Two ways to fill the WING page, and you can use both:

**Your Starglance wing** (`--starglance`). If you fly with a [Starglance](https://github.com/bradqui/starglance)
fleet, the bridge reads the fleet view that the Starglance app on your PC already receives, and the
WING page shows each wingmate's ship, where they are, hull and shields, what they're doing (SCM,
NAV, QT, landed, on foot, down) and their warning lights. `--starglance-show fleet` shows everyone
online instead of only your wing; `--starglance-hub` picks one of several fleets.

How it connects: only to Starglance on this PC (`127.0.0.1:8740`), the way Starglance documents for
"a tool of your own". Starglance first proves it holds this PC's key (`%LOCALAPPDATA%\Starglance\local-secret`,
readable by your Windows account only), then the bridge opens the fleet view with a one-time proof
made from that key; the key itself is never sent. The bridge only listens: it sends nothing to
Starglance or its hub, and it never sends your telemetry anywhere. What each wingmate shares is
their choice, in their own Starglance.

**Pings through a relay** (`--wing`). See who's online and ping them: a sonar ping and a message on
their panels. One of you runs a relay on a PC the others can reach (`--wing-relay 0.0.0.0:7741`,
with that port forwarded if it's on a home network); everyone joins with
`--wing HOST:7741 --wing-key "a phrase you share" --wing-handle YourName`. The relay carries only
what you typed, your handle and your pings, never game data: the Star Citizen Developer Terms keep
telemetry on each player's own devices and forbid pooling it across players. Everything is
encrypted end to end (ChaCha20-Poly1305, key from the phrase with PBKDF2); the relay can't read or
forge messages.

## Updates

The bridge checks GitHub for a new release when it starts and every six hours, and every panel asks
it once when it boots. When there's one, the panel says so, and **Settings → Updates** shows the
versions with buttons:

- **Check for updates** asks GitHub now.
- **Update bridge to x.y.z** downloads the bridge (or `StarScreen.exe` for the app) from the release,
  checks it against the release's `SHA256SUMS`, swaps it in and restarts with the same options. If
  StarScreen lives in a folder you can't write to, such as `C:\Program Files`, Windows asks for
  permission once. A folder of your own, such as `%LOCALAPPDATA%\Programs\StarScreen`, needs no prompt.
- **Update this panel to x.y.z** works two ways:
  - **Over Wi-Fi**, when the panel has a network set up (**Set up Wi-Fi** under Updates: pick your
    network and type its password on the panel). The panel downloads
    `StarScreen-<board>-ota.bin` itself over HTTPS into its spare app slot and restarts into it. If
    the new firmware doesn't start, the panel goes back to the old one. The CYD 4.0" has no spare
    slot, so it always updates through the PC.
  - **Through the PC** otherwise: the bridge closes the panel's connection, downloads the full
    `StarScreen-<board>.bin`, checks it, and writes its partition table and app over the USB cable.
    The panel's settings and Wi-Fi network are kept. Keep the cable in; the panel restarts when
    it's done.

From 0.3.2 the 8 MB panels use bigger app slots (`firmware/partitions_8mb_ota.csv`). Bridges older
than 0.3.2 can't make that change, so update the bridge first, then the panels.

On Windows, StarScreen keeps an icon in the notification area: click it to open the window,
right-click for **Open data folder** and **Quit StarScreen**.

Both buttons ask for a second tap. Nothing is installed without one. On the command line:
`--update` updates the bridge now, `--no-update-check` turns the automatic check off, and
`--update-repo OWNER/REPO` points at a fork. Releases are built by GitHub Actions from a `v*` tag
(see `.github/workflows/build.yml`).

## Navigation

StarScreen finds where you are and steers you anywhere, on its own: no other program to run.

1. **Place yourself:** type `/showlocation` in the game's chat (or press **Locate** on the NAV
   page, in the app, or say "computer, locate"). The game copies your position to the clipboard;
   the bridge reads that text and nothing else from the clipboard. When the game says you've
   arrived at a place StarMap knows (an outpost, a landing zone), StarScreen places you there by
   itself, to within the place's size; a `/showlocation` sharpens it.
2. **Pick a destination:** **Destination** on the NAV page lists places nearest first: near you,
   your mission's place or quantum target, outposts, caves, wrecks, other, favourites, and bodies.
   The app's **Navigation** page searches every place by name, kind, planet or what's there
   (*hadanite*, *med bay*, *cave daymar*).
3. **Fly:** on the same planet or moon, the heading tape, turn arrow, distance and ETA steer you
   over the ground (between two `/showlocation`s the bridge carries your position on with the
   game's speed and heading, shown as estimated). From space or another body, NAV says what to do:
   quantum to the place's own beacon, or to the beacon nearest it then the heading and distance,
   or to the orbital marker nearest it, then down.

NAV also shows the destination's card (what it is, how to get in, pads, med bay, what you'll find,
its temperature, gravity and air, armistice, no-fly and trespass zones, day or night there),
StarMap's screenshot of it (credited to whoever uploaded it), the biome you're in (with PlanetFab's
biome maps), the nearest place and quantum beacon, the nearest orbital marker, sunrise and sunset,
and a warning when you're too low for quantum travel. Places you've been within 1.5 km of are
marked visited; the globe shows every known place on the body (dimmer once visited), and
**Biomes**/**Surface** and **Places** switch its layers.

Places and bodies come from [StarMap](https://starmap.space) (by Graupunkt and its contributors),
downloaded at most once a day and kept on your PC; screenshots are fetched only for your
destination. Your positions are logged on your PC only (`nav\track-<day>.csv` in the data folder),
with your favourites and visited places (`nav\places.json`).

**Photo credits.** The photo of where you are, on the NAV page, comes from the
[Star Citizen Wiki](https://starcitizen.tools) (each photo under its own licence, mostly
CC BY-SA 4.0) or from StarMap's screenshots. Panels show the photo alone, to give it the room: who
took each one and its licence are listed in the StarScreen app, under **Options → Photo credits**,
with a link to the photo's own page. The list is kept on your PC (`credits.json` in the data folder).

The Locate button presses Enter, types `/showlocation`, then Enter and Esc in the game, once per
press. Turn it off (**Options → Navigation**) if you'd rather type it, and turn off **Positions from
/showlocation** to stop reading the clipboard.

## Refinery and mining

**Refinery orders:** the game's log doesn't say when you place an order, so add it in the app's
**Mining** page (station, ores, time left). StarScreen counts down, lists the orders on the OPS page,
says "Refinery order ready at …" (with spoken warnings on) and shows a note on every panel when
one is ready. With **Combat log from Game.log** on, a log line saying an order finished marks it
ready too. **Collected** on the OPS page (or the app) takes the ready ones away.

**What's this rock?** In mining mode the OPS page has a keypad: type the number your scan shows and
it says how many rocks of which mineral that is, with its tier, instability, resistance and best raw
price. Since 4.7 every mineral has its own signature (Gold 3585, Quantainium 3170…), so a
signature is one mineral's value times how many rocks there are. Hand-mining (3000), ROC (4000)
deposits and salvage are built in too; add your own in `mining.json` in the data folder:
`[{"name": "My rock", "rs": 1234}]`.

**Rock calculator** (app, **Mining** page): pick your laser head, modules and gadget once; then type
a rock's mass, resistance, instability and composition from the scan. StarScreen says whether it
breaks (and with how many lasers or which gadget if not), your resistance and instability after
modifiers, where the optimal charge window sits for the main mineral and how your gear widens it,
the inert share, and what the rock is worth raw and refined at the best place, with the refinery
whose yield bonuses suit this mix best (in the system you pick). The fracture maths is the community
model, power ≥ mass ÷ (5 × (1 − resistance)); CIG never published theirs, so treat it as a guide.
The game doesn't give a rock's SCU from mass, so type the real SCU once (from the scan or after
extracting) and tick **learn**: StarScreen then estimates it for later rocks.

**Materials**: every mineable material with its signature, tier, density, instability,
resistance, charge window, typical rock composition, quality range, best raw and refined prices,
best refinery, and every place it spawns with the game's chance. It also lists what spawns where you
are.

The data is downloaded on your PC: game data from the [Star Citizen Wiki API](https://api.star-citizen.wiki)
(every three days; it follows the live game, 4.10.3 at the time of writing), prices and refinery
yields from [UEX](https://uexcorp.space) (daily). Mineral signatures and charge windows are built in,
from Mallachi's [SC Signature Scanner](https://github.com/Diftic/SC_Signature_Scanner) (MIT),
checked unchanged in 4.10.3; `tools/gen_mining_table.py` regenerates them.

## VerseMFD and VerseGuide (optional)

[VerseMFD](https://mfd.verseguide.com) users can feed StarScreen's touchscreens through the module in
`integrations/versemfd-module/`: it forwards VerseMFD's VerseGuide values (location card, directions,
heading guide, sun) to the bridge. Turn it on in the app's **Options → Navigation** (**Use VerseGuide
instead**), add the module in VerseMFD, and keep VerseGuide Desktop running: when VerseGuide gives a
position, its card and directions replace StarScreen's own (the destination picker and the rest
stay). The module is waiting for VerseGuide's review. Everything stays on your PC. This is the only route StarScreen uses for VerseGuide, as
VerseGuide asked.

## Planets and moons

The NAV page and the star map show the planet or moon you're on. By default StarScreen draws each
body its own way (its colours and kind of ground), which is StarScreen's own art, not the game's.

For the real surface, export maps with **[PlanetFab](https://gitlab.com/LordSkippy/PlanetFab)** by
LordSkippy (VerseGuide), which reads them from your own copy of the game. The maps are CIG's data:
the bridge reads your exports on your PC and sends only a small picture to your panels over USB or
your Wi-Fi. They're never uploaded or included with StarScreen, and you mustn't share them.

**The easy way:** in the StarScreen app, open **Options → Planet maps**:

1. **Set up PlanetFab** downloads PlanetFab from LordSkippy's GitLab into StarScreen's data folder
   and installs its Python libraries. It needs Python 3.10, 3.11 or 3.12 (3.11 is best); if none is
   found, **Install Python 3.11** opens a window that installs it with winget.
2. **Export maps** runs PlanetFab on every planet and moon in your game files, with the settings
   the panels need (equirectangular, hill-shaded colour and the biome classes with their legend),
   into `Documents\PlanetFab`. Pick
   **Sharp** (8192 wide, about 1–2 GB) or **Smaller files** (4096 wide, about 300 MB).
3. The panels use the maps the next time you're on a body; no restart needed. After a game patch,
   **Update PlanetFab** and export again.

PlanetFab needs a DirectX 12 graphics card. It reads the game from the usual install folders, or
from the folder set under **Game folder** in Options.

**By hand:** set PlanetFab up as its README says, then export in the **equirectangular**
projection (PlanetFab's default is Eckert IV, which StarScreen skips). In PlanetFab's folder:

```
.venv\Scripts\python -m planetfab export all --projection equirectangular --layers color_shaded,biome_classes
```

The maps go to `Documents\PlanetFab`, where the bridge looks; if you keep them elsewhere, set
**PlanetFab maps** in Options (or `--planetfab-dir`). The bridge uses the `color_shaded` map if
there is one, otherwise `color`; with `biome_classes` (and its `.txt` legend) the globe's **Biomes**
layer and the biome you're in work too.

## VerseGuide (development builds only)

[VerseGuide Desktop](https://gitlab.com/verseguide/VerseGuide-Desktop) has a Local API that serves
its location card, directions, heading guide and sunrise/sunset. Its releases serve it only to
VerseGuide's own MFD app, and VerseGuide's data stays under its terms (no reuse without written
permission). So StarScreen's releases don't include it. For development and testing, build the
bridge with `cargo build --release --features verseguide-dev` and run it with `--verseguide`, next to a
VerseGuide Desktop **developer build** (`cargo build --release --features dev-clients`, as its
`docs/local-api.md` describes) with Settings → Local API on, then press Allow when it asks. The MSN
page then shows a VerseGuide card. A development bridge doesn't update itself.

## Data and privacy

- Telemetry goes from the game to the bridge on your PC and to the panels on its USB ports, and
  nowhere else, with one exception you turn on yourself (the next point). Flights are recorded in `%LOCALAPPDATA%\StarScreen\flights` on your PC.
- Nothing from the game leaves your PC unless you turn on *Tell a cloud brain about my flying* (Options › Voice companion, off by default). Then the cloud brain you chose gets a short summary of your recent sessions, the places you go and how the ship stands, with each thing the companion says, under that service's terms; turn it off and nothing more is sent. The network is used only when you ask: `--fetch-models`
  (FleetYards, ships you name, before you play), `--trade` (UEX, the whole market, on a timer),
  `--wing` (your handle and pings, encrypted). The mining helper downloads public game data
  (Star Citizen Wiki API) and prices (UEX); nothing about you is sent. Voice commands use Windows' own speech engine, on your PC. The voice companion, if you set it up, sends what you say (and no game data, unless you turned that option on) to ElevenLabs and the brain you chose.
- If you share builds of StarScreen with others, add your own support and privacy contact here, as
  the Developer Terms ask.

## Repository

| Path | Contents |
|---|---|
| `protocol/` | Wire protocol spec and `fields.def`, the single field table |
| `tools/gen_fields.py` | Generates the Rust and C field tables from `fields.def` |
| `bridge/` | Windows bridge (Rust, uses the SDK crates from GitHub) |
| `firmware/` | PlatformIO project: shared core (`lib/vmfd_core`) and board drivers (`include/board_*.h`) |
| `sim/` | Desktop simulator: the real panel core under LVGL, fed by recorded bridge output, renders screenshots |

### Interface language

The bridge's built-in web panel can be switched between English and Russian from the select in
the sidebar or under **Options › General › Language**. The choice is remembered in the browser and as the
bridge's default on this PC; English is the fallback. Translations are plain UTF-8 key → text
files in `bridge/assets/i18n/<lang>.json`, one per language and modelled on the game's
`global.ini` language files. This first step covers the web panel only: messages produced by
the Rust bridge, firmware panels and the Android app stay English for now. See
[docs/LOCALIZATION.md](docs/LOCALIZATION.md) for the format, how to add a language, coverage,
the firmware/server plan and the checks (`python tools/check_web_i18n.py`,
`node tools/check_web_scripts.mjs`).

### Simulator

```
git clone -b release/v9.2 https://github.com/lvgl/lvgl.git ../lvgl
cmake -S sim -B build -DLVGL_DIR=../lvgl && cmake --build build -j
starscreen-bridge --demo --demo-ship DRAK --no-scan --record-wire drak.wire --seconds 105
./build/vmfd_sim --wire drak.wire --t 68 --theme all --page all --out shots
./build/vmfd_sim --wire drak.wire --t 68 --layout panel --w 320 --h 480 --theme DRAK
./build/vmfd_sim --check     # contrast check only
```

`--t` is the time in the demo lap: 30 climb, 47 quantum travel, 68 combat, 76 EMP, 85 mining.
`--lap N` waits for a later lap (the recorder's flight list fills from lap 1).

Other options: `--fx WHICH P` freezes an effect at progress P (1 power-up, 2 page change, 3 EMP,
4 power off, 5 damage) for a screenshot; `--effects` leaves effects on (screenshots normally show
pages at rest); `--bridge-page NAME` sends the panel a page request the way the bridge does;
`--wav DIR` writes every sound to WAV files.

`--overflow` checks every rendered page for anything drawn outside its box or off the screen, and
for text wider than its room; `--ellipsis` also lists labels that are cut short with "…". Both
print one line per problem and a total, so a run over every theme and size should end with
`overflow check: 0 problem(s)`:

```
vmfd_sim --wire drak.wire --t 47 --theme all --page all --w 480 --h 320 --overflow --out shots/
```

The panel keeps text inside its boxes on its own: after each page is built, a label too big for
its box steps down through the theme's font sizes, rows of chips that run past their edge get
smaller text, and anything still too long ends in an ellipsis. Text that changes while flying
(speeds, headings) is checked again when it changes, and where heading and speed share a tiny slot
the heading steps aside during quantum travel.

## Status and things to verify on hardware

The bridge is tested end to end against the SDK's mock game server. The panel core is tested in
the simulator (every page × theme × layout, under AddressSanitizer). The board drivers are written
against each vendor's published pins and timings but haven't run on the hardware yet:

- **Waveshare 7":** RGB timing from Waveshare's own board definition; GT911 at 0x5D after the
  expander reset. If touch doesn't respond, try `i2c_addr = 0x14` in `board_waveshare7.h`.
- **CYD 4.0" capacitive (E32N40T):** the touch I²C pins (SDA 32, SCL 25) are a guess from the
  I²C header; check the board's schematic.
- **CrowPanel Advance 3.5":** pins from Elecrow's V1.2–V1.4 driver. Older revisions differ.
  Speaker: I²S on GPIO13/11/12 with the amplifier on GPIO21 (active low), from Elecrow's audio lesson.
- **CYD speaker:** DAC on GPIO26, amplifier enable GPIO4 (active low), from lcdwiki.
- **Voice** needs a Windows speech recogniser for your language (Settings › Time & language ›
  Speech). Spoken warnings work without one.
- The firmware images are built from this source with PlatformIO's toolchain (Arduino-ESP32
  2.0.17) but haven't been flashed to a board yet.

## Hologram and star map controls

The ship hologram flies with you: it banks into turns and pitches with climbs, reddens as the hull
wears, shakes and flashes on a hit, and breaks apart if the ship is destroyed. While the quantum
drive spools, rings spin up around it and line up as calibration fills, pulsing when ready; in
travel, streaks rush past after a flash at the jump. The QT page shows the same behind its gauges.


On the SHIP page, drag the hologram to turn it (left and right) and tilt it (up and down). The + and - buttons zoom; the circular arrow resets the view. The MAP page works the same way: drag to rotate the system and change its tilt, and use + and - to zoom.

## Credits

- [Starglance](https://github.com/bradqui/starglance) (MIT), another Star Citizen companion
  built on the same SDK, for ideas: crease-edge holograms from FleetYards models, its reading of
  the warning lights (the hit light is always major; THR lit in NAV is the quantum drive), the
  flight phases behind Follow seat mode, the heart monitor's waveform model, and the location
  hierarchy's star level.
- [FleetYards.net](https://fleetyards.net) for its public ship data and 3D models (with
  `--ship-models`). The models stay FleetYards'; the bridge keeps a cache on your PC only.
- [UEX](https://uexcorp.space) for community trade prices (with `--trade`), ore prices and
  refinery yields.
- The [Star Citizen Wiki API](https://api.star-citizen.wiki) for mining data: materials, where they
  spawn, rock compositions, laser heads, modules and gadgets (downloaded on your PC, credited in the
  app).
- [SC Signature Scanner](https://github.com/Diftic/SC_Signature_Scanner) by Mallachi (MIT,
  Copyright (c) 2026 Mallachi) for the per-mineral scan signatures and charge-window values built
  into `bridge/src/mining_table.rs`.
- [WingRock](https://github.com/Sokren/wingrock) (MPL-2.0) for showing which Wiki API fields carry
  mining gear; StarScreen's code is its own.
- The [Star Citizen Wiki](https://starcitizen.tools)'s [scunpacked-data](https://github.com/StarCitizenWiki/scunpacked-data)
  for ship weapons' in-game names (the game's telemetry sends their class names for now).
- The [Star Citizen Wiki](https://starcitizen.tools) for pictures of where you are on the NAV page:
  only files its contributors share under a Creative Commons licence (never CIG's own images),
  shown with who took them and the licence. The bridge downloads one small copy per place to your
  PC when you get there.
- [PlanetFab](https://gitlab.com/LordSkippy/PlanetFab) by LordSkippy (Simon Barke), PolyForm
  Noncommercial, for the planet and moon maps players export themselves. StarScreen doesn't include
  PlanetFab or its maps.
- [StarMap](https://starmap.space) by Graupunkt and its contributors, for the bodies, places and
  screenshots behind StarScreen's navigation (its free API, used as its docs ask: cached, at most
  daily, one screenshot at a time, uploaders credited).
- [Project Jericho](https://github.com/Graupunkt/project-jericho) and
  [SC Org Navigator](https://github.com/ByteCollectiveIO/sc-nav), for working out how the game's
  coordinates, body rotation and orbital markers fit together (StarScreen's code is its own).
- [VerseGuide](https://verseguide.com) and [VerseMFD](https://mfd.verseguide.com), also by
  LordSkippy, for the optional location, directions and sun through VerseMFD.
- Fonts: Barlow Condensed, Saira Semi Condensed, Michroma, Chakra Petch, Orbitron, Exo 2, Titillium Web, Antonio, Audiowide, Kode Mono, Sofia Sans Condensed and Share Tech Mono, all SIL OFL 1.1 (see `firmware/lib/vmfd_core/src/fonts`). The Saira, Michroma, Audiowide and Share Tech Mono bitmaps are renamed because those names are Reserved Font Names.

## Licence notes

- The bridge uses the Star Citizen SDK crates under the **Star Citizen Developer Terms and
  Licence**: free, non-commercial Star Citizen projects only; the player starts every action;
  telemetry stays on the player's devices. The crates are fetched by Cargo, not copied here.
- **StarScreen stays non-commercial: no selling panels, kits, firmware or access.** CIG's
  Telemetry licence allows free, non-commercial projects only (section 2 of the Developer Terms);
  anything else would need RSI's prior written agreement.
- No Star Citizen artwork, icons or fonts are used or may be added (section 3).
- A display may update itself from telemetry, but it must never send an action on its own. Every
  action in StarScreen comes from the player: a touch on a panel, or a voice command (an accessible
  input). Page changes between panels, spoken warnings and effects never send actions.
- Telemetry stays on the player's devices (section 5): see **Data and privacy**. That's why wing
  mode shares no game data, trade prices are downloaded whole, and ship models are fetched
  separately from play.
