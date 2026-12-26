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

## Espressif esp_lcd_jd9165 and esp_lcd_touch / esp_lcd_touch_gt911 (Guition JC1060P470 and M5Stack Tab5 firmware)

The Guition JC1060P470 firmware (`firmware-p4-guition/`) is built with Espressif's JD9165 MIPI-DSI
screen driver (from esp-iot-solution) and GT911 touch driver (from esp-bsp). They are fetched at
build time by `firmware-p4-guition/fetch_drivers.sh` and are not kept in this repository.

Copyright Espressif Systems (Shanghai) CO LTD. Licensed under the Apache License, Version 2.0
(https://www.apache.org/licenses/LICENSE-2.0). Distributed on an "AS IS" basis, without warranties
or conditions of any kind.

## Espressif esp_lcd_ek79007 (Waveshare ESP32-P4-WIFI6-Touch-LCD-7B firmware) and Waveshare's board support

The Waveshare 7B firmware (`firmware-p4-ws7b/`) is built with Espressif's EK79007 MIPI-DSI screen
driver (from esp-iot-solution) and the GT911 touch driver (from esp-bsp), fetched at build time by
`firmware-p4-ws7b/fetch_drivers.sh` and not kept in this repository. Its pins, lane rate, backlight
and screen orientation follow Waveshare's board support package for the board
(waveshareteam/Waveshare-ESP32-components, `bsp/esp32_p4_wifi6_touch_lcd_7b`).

Copyright Espressif Systems (Shanghai) CO LTD and Waveshare. Licensed under the Apache License,
Version 2.0 (https://www.apache.org/licenses/LICENSE-2.0). Distributed on an "AS IS" basis, without
warranties or conditions of any kind.

## espp m5stack-tab5 and display_drivers (M5Stack Tab5 firmware)

The M5Stack Tab5 firmware (`firmware-p4-tab5/`) uses facts and code from espp
(https://github.com/esp-cpp/espp, commit b1c3dd93): the Tab5's pins, IO expander settings, screen
detection and timings (from `components/m5stack-tab5`), the ST7123 touch report format (from
`components/st7123touch`), and the ILI9881C, ST7123 and ST7121 start-up tables, converted to C in
`firmware-p4-tab5/main/tab5_init.h` by `tools/gen_tab5_init.py` (from `components/display_drivers`).

```
MIT License

Copyright (c) 2022 esp-cpp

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

## ESP32-HUB75-MatrixPanel-DMA (LED ticker firmware)

The LED ticker firmware (firmware env `ticker_wsmatrix`, `ticker_s3`) drives the HUB75 matrix panels
with ESP32-HUB75-MatrixPanel-DMA by mrcodetastic (github.com/mrcodetastic/ESP32-HUB75-MatrixPanel-DMA),
version 3.1.3, MIT License, Copyright (c) 2018-2032 Faptastic. It is fetched at build time and built
without Adafruit GFX; the ticker's 5x7 letters are StarScreen's own.

UEX (uexcorp.space) supplies the community-reported market prices the ticker shows, from its public
commodity list; nothing from the game is sent to it.

## Vosk (optional speech recogniser)

When you choose Vosk for voice commands, StarScreen downloads the Vosk library
(https://github.com/alphacep/vosk-api, release 0.3.45) and the vosk-model-small-en-us-0.15 model
from alphacephei.com onto your PC. Neither is part of StarScreen. Copyright Alpha Cephei Inc.,
Apache License 2.0 (https://www.apache.org/licenses/LICENSE-2.0).

## Star Citizen Wiki (voice companion lore)

The voice companion fetches article introductions from the Star Citizen Wiki
(https://starcitizen.tools) while you talk, to give the AI its facts. Wiki text is by the wiki's
contributors under the Creative Commons Attribution-ShareAlike 4.0 licence
(https://creativecommons.org/licenses/by-sa/4.0/). It is fetched on demand, not shipped with
StarScreen.

## Radio stations

The People's Radio (https://thepeoplesradio.space) and HCN Radio (https://www.hcnradio.com/): their
names, logos (`bridge/assets/stations`) and streams belong to them and are used with their
permission. They aren't covered by StarScreen's licence.

## rusty_aac (AAC decoding for the radio)

https://github.com/Remade-With-Rust/remade_ffmpeg_rs, Apache License 2.0
(https://www.apache.org/licenses/LICENSE-2.0).

## rustls and webpki-roots (voice companion connection to ElevenLabs Agents)

rustls is licensed under Apache-2.0, ISC or MIT. webpki-roots is licensed under
CDLA-Permissive-2.0 and carries Mozilla's root certificate list.

## Downloaded on request for the voice companion (not shipped with StarScreen)

When you ask for them in Options › Voice companion, StarScreen downloads these into its data folder (llm/) and runs them on your PC:

- **llama.cpp** (llama-server), by Georgi Gerganov and contributors, MIT licence: https://github.com/ggml-org/llama.cpp
- **whisper.cpp** (whisper-cli), by Georgi Gerganov and contributors, MIT licence: https://github.com/ggml-org/whisper.cpp
- **Piper** (release 2023.11.14-2), by Michael Hansen / Rhasspy, MIT licence: https://github.com/rhasspy/piper
- Models: Qwen2.5 1.5B and 7B Instruct (Apache 2.0, Alibaba Cloud), Phi-3.5 mini instruct (MIT, Microsoft), as GGUF files quantised by bartowski on Hugging Face; Whisper base.en and small.en (MIT, OpenAI) in ggml form from ggerganov/whisper.cpp on Hugging Face.
- Piper voices from rhasspy/piper-voices: Kristin (en_US, public domain LibriVox recordings), Alba (en_GB, CC BY 4.0, University of Edinburgh), Joe (en_US, CC0, Nabu Casa), Northern English male (en_GB, CC BY-SA 4.0, OpenSLR 83), Cori (en_GB, public domain LibriVox recordings), Linda (en_US LJ Speech, public domain), Norman, John and Bryce (en_US, public domain LibriVox recordings), Sam (en_US, Apache 2.0).
