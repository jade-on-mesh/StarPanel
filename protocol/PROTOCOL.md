# StarScreen wire protocol, version 1

The bridge and each panel talk over one serial link (USB CDC or a USB-serial chip). The same
bytes work over any byte stream, so a future Wi-Fi or ESP-NOW link can carry them unchanged.

## Framing

Each frame is `COBS(payload ‖ crc16)` followed by one `0x00` byte.

- `crc16` is CRC-16/CCITT-FALSE (poly `0x1021`, init `0xFFFF`) over the payload, little-endian.
- A decoded frame is at most 512 bytes. Drop frames with a bad CRC or a bad length; never reply to them.
- `payload = type:u8 ‖ body`. All integers are little-endian. Strings are `len:u8 ‖ bytes` (UTF-8, ≤ 120).

## Messages

| Type | Name | Direction | Body |
|---|---|---|---|
| `0x01` | HELLO | panel → bridge | `proto:u8=1 ‖ kind:u8 ‖ name:str ‖ count:u16 ‖ ids:u16[count]` |
| `0x02` | WELCOME | bridge → panel | `proto:u8=1 ‖ bridge_version:str` |
| `0x03` | STATE | bridge → panel | `link:u8 ‖ count:u8 ‖ entries` |
| `0x04` | EVENT | bridge → panel | `event:u8` |
| `0x05` | ACTION | panel → bridge | `req:u8 ‖ hold_ms:u16 ‖ action:str` |
| `0x06` | ACTION_RESULT | bridge → panel | `req:u8 ‖ status:u8` |
| `0x07` | PING | both | empty. The bridge pings once a second; a panel that hears nothing for 3 s shows BRIDGE LOST. |
| `0x08` | LOG | panel → bridge | `text:str`. The bridge prints it. |
| `0x09` | SHAPE | bridge → panel | `rev:i32 ‖ chunk:u8 ‖ chunks:u8 ‖ count:u8 ‖ segs:i8[count][6]`. The flown ship's outline for the hologram, up to 80 segments a message, sent once per session and again when it changes. Each segment is `x1 y1 z1 x2 y2 z2` in -127..127 on glTF's axes (Y up, nose towards -Z); the panel turns, tilts and zooms it. The `shape_rev` field names the outline that goes with the current ship. |
| `0x0A` | PAGE | bridge → panel | `name:str`. Show this page (its short name, e.g. `FLT`). Sent by the bridge's panel coordinator (roles, swaps, mirrors, voice). |
| `0x0B` | PANEL | panel → bridge | `cmd:u8 ‖ args`. 1 page shown `name:str` (after any page change); 2 flight recorder `op:u8 ‖ arg:u8 ‖ pos:f32` (1 play flight `arg`, 2 pause, 3 resume, 4 back to live, 5 seek to `pos` s, 6 start/stop recording, 7 show debrief of flight `arg`); 3 wing ping `handle:str` (empty = everyone); 4 fetch trade prices again; 10 crew `op:u8 ‖ text:str` (1 mark a target by name, empty clears; 2 a quick call; 3 take a seat, empty leaves); 11 place in a panel wall `place:u8` (0 none, 1 left, 2 centre, 3 right, 4 overhead, 5 low; sent after WELCOME and when it changes); 16 a location map `map:i16 ‖ deck:i8 ‖ a:i16 ‖ b:i16 ‖ have:i32` (−1: where the player is, the fullest deck, no way asked for; `have` the revision of the deck held). The answer is two pictures for that panel alone: kind 13, tab-separated lines (`vmfd_ui_plan.c` lists them), then kind 12, the deck: `w:u16 ‖ h:u16 ‖ left top metres-per-pixel:f32 ‖ row starts:u32[h+1] ‖ runs` (2 bits nothing/floor/wall, 6 bits length); 17 a list `list:u8 ‖ op:u8 ‖ arg:i16` (1 shopping, 2 your things, 3 service records, 4 mining lasers, 5 plan a route, opened with the map as `arg`; op 0 show it or its part `arg`, 1 tick row `arg`), answered with picture kind 14, tab-separated lines (`vmfd_ui_lists.c`); 18 timers `op:u8 ‖ arg:i16` (the Executive Hangar's lights: 1 all turned red now, 2 the `arg`th turned green, 3 the `arg`th went out, 4 forget them; 5 a new timer of `arg` minutes, 6 end the `arg`th, from 0); 19 a rock `mass:f32 ‖ resistance %:f32` (answered in `mine_calc` and `mine_gear`). A map asked for with a = −3 has the planned route on it |
| `0x0C` | MODEL | bridge → panel | `kind:u8 ‖ rev:i32 ‖ chunk:u8 ‖ chunks:u8 ‖ count:u8 ‖ items`. Kind 1: the flown ship's solid faces, triangles `x1 y1 z1 x2 y2 z2 x3 y3 z3` (9 bytes, up to 50 a message, at most 360) in the outline's space. Kind 2: the target's outline, segments as in SHAPE; `tgt_rev` names it. Only multifunction panels (kind 1 in HELLO) get these. Kind 3: the moving part of each outline segment, one byte each in SHAPE's order (0 = the ship itself); kind 4: the same for the faces. Their `rev` is the outline's. |
| `0x0E` | SETTING | bridge → panel | `key:u8 ‖ value:u8`. A setting changed in the app for this panel; key 1 = place in a panel wall (as PANEL cmd 11). The panel saves it and reports it back. |
| `0x0F` | PARTS | bridge → panel | `rev:i32 ‖ n:u8 ‖ n × (qx qy qz qw:i16 ×32767 ‖ tx ty tz:i16 ×64)`. Where each moving part of a ship from the game's own files is now (landing gear, VTOL, wings, nacelles, spindles): part *k* (1..n) is turned by the quaternion and moved by *t*, in the outline's model units (−127..127). `rev` is the outline's; sent when the parts move. The hologram's points (picture kind 4) then carry a sixth row, each point's part. |
| `0x10` | AUDIO | bridge → panel | `seq:u8 ‖ n × u8`. The radio, for a panel with a speaker: 16 kHz mono G.711 μ-law, 400 samples (25 ms) a message, sent in real time about a third of a second ahead. The panel buffers a quarter-second before it plays and again whenever it runs dry, and mixes it with its own sounds at its volume setting. |

**HELLO.** A panel sends HELLO about once a second until it gets WELCOME, and again after
any reset. `kind`: 1 = MFD, 2 = side panel. `count = 0xFFFF` with no ids means "every field".
After WELCOME the bridge sends a full snapshot of the subscribed fields, then only changes,
plus a full resend every 2 s.

**STATE entries.** `id:u16 ‖ type:u8 ‖ value`. Value by type:

| Type | Value |
|---|---|
| 0 ABSENT | nothing: the game didn't send it |
| 1 BOOL, 2 U8 | 1 byte |
| 3 I32, 4 F32 | 4 bytes |
| 5 I64 | 8 bytes |
| 6 STR | `len:u8 ‖ bytes` (≤ 63) |
| 7 F32X4 | `n:u8 ‖ f32[n]`, n ≤ 4 |

Field ids and types are in [`fields.def`](fields.def).

**link** (in every STATE): 0 = no game (bridge running, game not reachable), 1 = connecting,
2 = live, 3 = stale (no new frame for 5 s), 4 = passphrase rejected.

**EVENT**: the game's `GameEventType` ordinals: 1 spawn, 2 dead, 3 enter seat, 4 leave seat,
5 respawn, 6 downed.

**ACTION.** `action` is a game action id, e.g. `v_toggle_landing_system`. `hold_ms` 0 means a
tap; otherwise hold for that long (holdable actions only, at most 10 000). A panel sends an
action only when the player touches a control. The bridge never invents one.

**ACTION_RESULT** `status`: the game's `TriggerGameActionStatus` (1 OK, 2 unknown action, 3 map
inactive, 4 rate limited, 5 failed, 6 hold not allowed, 7 filtered), or bridge codes:
100 = game not connected, 101 = actions turned off in the game, 102 = not in the game's allowlist.
