# Third-party notices

## SC Signature Scanner (mineral signatures and charge-window values)

`bridge/src/mining_table.rs` holds data from SC Signature Scanner,
https://github.com/Diftic/SC_Signature_Scanner, under this licence:

MIT License

Copyright (c) 2026 Mallachi

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.


## sc-cockpit-relay (Data.p4k and DataCore readers)

`bridge/src/p4k.rs` and `bridge/src/datacore.rs` are ports of `bridge/scdata.py` and
`bridge/datacore.py` from [sc-cockpit-relay](https://github.com/MrMaco/sc-cockpit-relay), and the
contract walk in `bridge/src/gamedata.rs` follows its missions plugin.

```
MIT License

Copyright (c) 2026 Manuel Wolf

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## SC Bridge Companion (Game.log patterns)

Several of the Game.log line patterns in `bridge/src/gamelog.rs` and `bridge/src/logbook.rs` follow
[SC Bridge Companion](https://github.com/SC-Bridge/sc-companion)'s `internal/logtailer/parser.go`.

```
MIT License

Copyright (c) 2026 SC Bridge

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## QuantumWake (Game.log format notes)

The Game.log reader also draws on QuantumWake's documentation of the log's line formats
(`docs/log-format-reference.md`, `docs/untapped-signals.md`), Copyright 2026 nekron, licensed under
the Apache License, Version 2.0 (https://www.apache.org/licenses/LICENSE-2.0).
[QuantumWake](https://github.com/peans99/QuantumWake).

## Espressif esp_lcd_jd9165 and esp_lcd_touch / esp_lcd_touch_gt911 (Guition JC1060P470 firmware)

The Guition JC1060P470 firmware (`firmware-p4-guition/`) is built with Espressif's JD9165 MIPI-DSI
screen driver (from esp-iot-solution) and GT911 touch driver (from esp-bsp). They are fetched at
build time by `firmware-p4-guition/fetch_drivers.sh` and are not kept in this repository.

Copyright Espressif Systems (Shanghai) CO LTD. Licensed under the Apache License, Version 2.0
(https://www.apache.org/licenses/LICENSE-2.0). Distributed on an "AS IS" basis, without warranties
or conditions of any kind.

## Star Citizen Wiki (voice companion lore)

The voice companion fetches article introductions from the Star Citizen Wiki
(https://starcitizen.tools) while you talk, to give the AI its facts. Wiki text is by the wiki's
contributors under the Creative Commons Attribution-ShareAlike 4.0 licence
(https://creativecommons.org/licenses/by-sa/4.0/). It is fetched on demand, not shipped with
StarScreen.

## rustls and webpki-roots (voice companion connection to ElevenLabs Agents)

rustls is licensed under Apache-2.0, ISC or MIT. webpki-roots is licensed under
CDLA-Permissive-2.0 and carries Mozilla's root certificate list.
