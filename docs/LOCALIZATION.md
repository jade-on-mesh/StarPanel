# Localization

StarScreen's web panel (the bridge's built-in page, `bridge/assets/app.html`) is localized with
plain UTF-8 key → text files, one file per language. English is the source language and the
fallback; Russian is included. The Russian catalog tracks upstream 2.0, including the new
Themes and Page designer screens, the Radio card with its equaliser picture, and the new Voice
companion and updater controls.

This follows the idea of Star Citizen's own `Data\Localization\<lang>\global.ini`: one file per
language, the same keys in every language, UTF-8 text, no strings baked into the layout. The web
panel uses JSON instead of `key=value` lines because it is a single self-contained HTML page and
can parse JSON natively; a flat JSON object is still just "key → text". A `global.ini`-style file
can be converted with a three-line script if a translation team prefers to work in that format.

## Files

| File | Purpose |
|---|---|
| `bridge/assets/i18n/en.json` | English source strings (reference: every key must exist here) |
| `bridge/assets/i18n/ru.json` | Russian strings, same keys |
| `bridge/assets/app.html` | `data-i18n*` attributes, the small `t()` runtime, the language switcher |
| `bridge/src/app.rs` | embeds every language file into the served page and saves the panel language |
| `tools/check_web_i18n.py` | validates dictionaries, key parity, placeholders, markup and key usage |
| `tools/check_web_scripts.mjs` | `node --check` on every script block + `t()`/`tn()`/fallback runtime smoke test |
| `docs/GAME_GLOSSARY.ru.md` | Russian game glossary checked against `global.ini` (documentation only) |

The bridge wraps the files into one `<script id="i18n-data" type="application/json">` block in the
served page, so there is no build step and no extra request. Nothing in `LICENSE`, `LEGAL.md` or
`THIRD_PARTY_NOTICES.md` was changed.

## Game glossary

The Russian catalog's in-game terms are checked against the game's own localization: English
`global.ini` from the game install → Russian VERSiKit `global.ini`, matched by identical key
(94,907 shared keys). The source paths, coverage and the compact English term → Russian
`global.ini` → applied keys table are in [GAME_GLOSSARY.ru.md](GAME_GLOSSARY.ru.md). Those two
game files are not copied into the repository and are not read at runtime; the glossary is
documentation only. The last pass updated 36 `ru.json` strings (19 glossary entries) — see
`git log` for the commit.

## Language file format

```json
{
  "nav.status": "Status",
  "nav.age.sec": " (/showlocation {n} s ago)",
  "vosk.teach.one": "Teaching \"{cmd}\": say it {n} more time, without the wake word.",
  "vosk.teach.other": "Teaching \"{cmd}\": say it {n} more times, without the wake word.",
  "intro.p1_html": "…turn on <b>Game Telemetry</b> in Star Citizen's options…"
}
```

- Keys are flat dotted ids grouped by screen (`nav.*`, `home.*`, `ref.*`, `wall.*`, `lb.*`,
  `flash.*`, `opt.*`, `cp.*`, `upd.*`, `mc.*`, `mm.*`, `cr.*`, `wk.*`…). Keep them stable.
- `{name}` are named placeholders, substituted by `t("key", { name: value })`. Every language
  must use the same placeholder names as English.
- Plural forms: `tn("vosk.teach", n, vars)` picks `<base>.one` for `n === 1`, else `<base>.other`.
  Russian needs at least `one` and `other`; add `few`/`many` only if `tn()` is extended.
- `*_html` keys hold the few rich paragraphs with inline markup (`<b>`, `<i>`, `<a>`, `<code>`)
  and are applied with `innerHTML`. In translations keep the same tags, attributes and links.
  Every other key is plain text applied with `textContent` — do not put HTML in it.
- Do not translate page/protocol identifiers (`VIT`, `NAV`, `TRADE`, `CMBT`, `OPS`, `WING`,
  `MFD`…), field names, units (`SCU`, `aUEC`, `AU`), key names, code, commands, product or
  game names, or example search terms that are matched against English game data.

Runtime:

- `data-i18n="key"` → `textContent`; `data-i18n-html="key"` → `innerHTML`;
  `data-i18n-placeholder`, `data-i18n-title`, `data-i18n-aria-label`, `data-i18n-alt` → the
  matching attribute. Elements with `data-i18n` must be leaves (no child elements).
- Dynamic strings in the script use `t("key", vars)` / `tn("base", n, vars)`.
  Template-built HTML escapes names and server values with `esc()`; dictionary text is trusted.
- Fallback order for a missing value: active language → English → the key itself.

## Adding a language

1. Copy `bridge/assets/i18n/en.json` to `bridge/assets/i18n/<code>.json` (lower-case code, e.g.
   `de`, `pt-br`) and translate the values, keeping every key, placeholder and `_html` markup.
2. In `bridge/src/app.rs`, add the file to `const I18N`:
   ```rust
   const I18N: &str = concat!(
       "{\"en\":", include_str!("../assets/i18n/en.json"),
       ",\"de\":", include_str!("../assets/i18n/de.json"),
       ",\"ru\":", include_str!("../assets/i18n/ru.json"),
       "}"
   );
   ```
3. In `bridge/assets/app.html`, add `["de", "Deutsch"]` to `LANGS`, and optionally add the code
   to the small map in `locale()` so dates use that locale instead of `en-US`/`ru-RU`.
4. Run `python tools/check_web_i18n.py` (discovers every `*.json` in `bridge/assets/i18n/` and
   also checks that `app.rs` and `LANGS` register it) and `node tools/check_web_scripts.mjs`.
   The runtime smoke test currently exercises `en` and `ru`; extend it when adding a language.

No other code changes are needed. The language list in both switchers is built from `LANGS`.

## Switcher, persistence and fallback

- The language can be changed in the sidebar (**English / Русский** select under the logo) or in
  **Options → Language**. Both selects stay in sync; the page updates immediately without a
  reload (`<html lang>`, `document.title`, every tagged node and the dynamic tables).
- On first load the panel picks, in order: the browser's saved choice
  (`localStorage["starscreen.lang"]`) → the browser language if it is a supported one →
  English. After the first status reply, if this browser has no saved choice, the language saved
  on the PC by the bridge (`settings.ui_lang` in the bridge's `app.json`) is used.
- Choosing a language in either selector stores it in `localStorage` and sends
  `POST /api/lang {"lang": "<code>"}`. The bridge saves only `ui_lang` (no restart, no other
  setting touched). **Save and restart** also sends the current `ui_lang` in `/api/settings`.
- `Settings.ui_lang` is `#[serde(default)]`, so existing `app.json` files load unchanged and
  English/other older clients keep working. `/api/lang` accepts 1–16 characters of `a-z` and `-`;
  anything else is stored as empty ("follow the browser").
- This is a panel-only setting: it is not passed to the firmware, panel protocol or command line.

## Current coverage

Counts from `python tools/check_web_i18n.py`: **646 keys** in `en.json` and `ru.json` (41.7 KB /
64.3 KB, UTF-8). `app.html` tags **429 nodes** — 372 `data-i18n`, 17 `data-i18n-html`,
32 placeholders, 7 `aria-label`, 1 `alt` (409 distinct keys) — and the scripts use **249 keys**
through 242 `t()`/`tn()` calls and lookup tables (12 keys are used both ways). All keys are
present in both languages, no key is unknown or unused, placeholders and `_html` markup match;
the four intentionally identical values are technical tokens (`%`, `SCU` and two Linux device
path examples).

| Screen | State in Russian |
|---|---|
| Status (`#home`): intro, game/telemetry, panels table, patch, update card, flash progress | translated, including dynamic text |
| Navigation: position/destination, search results, favourites, errors | translated |
| Resources: refinery orders, scan-signature helper, harvest search, rock calculator, materials, storage, crafting, Wikelo trades | translated |
| Wall layout: zones, test buttons, desktop-window card, crew note | translated |
| Themes (`#themes`): shared/per-panel cards, automatic theme, picture descriptions, panel state | translated, including text and attributes built in the script; theme names from the bridge stay as provided |
| Page designer (`#mypage`): page name, columns/rows, layout grid, widget kinds, reading/range/action fields, save/remove messages and plural warning | translated, including dynamic labels, accessibility text, confirmations and the count-aware “left out” warning |
| Radio (`#rd-card`): output, station, volume, playback buttons/status, Bars / Fine / 32-band Equaliser picture choices | translated, including the status prefixes; track title, station name and bridge errors pass through |
| Logbook: stats, chart labels/tooltips, records, table headers/rows | translated |
| Flash a panel: steps, ports/board, Waveshare UART hint, buttons, confirmations, job titles | translated |
| Options: Game, Panels, Features (including the theme-coloured quantum tunnel), Your character, Voice/Vosk (including microphone sensitivity), Voice companion (including reactions, quiet chatter, quiet-radio mode, strict records and voice sound), Navigation, Wing, Other tools, Planet maps, Wi-Fi panels, App, Photo credits, **Language** | translated; dynamic status lines built in the script are localized, bridge status text is not |
| Updates: bridge/panel status, progress, confirmations | translated |
| Log | heading, intro translated; log lines are server text |
| Notices/About tab (`#about`) and the footer legal disclaimer | **intentionally English verbatim** (legal notices; `LEGAL.md` unchanged) |

### Not translated in this change

- **Strings produced by the Rust bridge** are passed through as English. Visible examples:
  game link (`Connected`, `Demo`…), ship/place names, patch-check line, update
  `u.msg`/release `u.title` and updater progress text, flash job messages (`j.msg`), model
  download messages, PlanetFab messages/log, Wi-Fi device names, the log contents; Vosk install
  `step`, voice errors, recogniser names; companion errors, spoken answers, the companion log
  and the text of its spoken lines (the new reactions, small talk, archive answers and voice
  effects are bridge/companion behaviour, not web-panel copy); radio track title, station name
  and `r.error`; theme display names from `/api/themes` (brand names such as Drake and the
  theme names themselves); mining `MINE.status`, assessment `verdict`/`notes`,
  `raw_where`/`refined_where`, spawn `kind`, material tier and mining method names; navigation
  `step`/`data`, search place descriptions/types and steps; serial-port descriptions
  (`p.what`) and board names; names of minerals, ships, stations, places, items and other game
  data. The `%`/unit suffixes and the new status prefixes built in the web panel are translated;
  the bridge payloads and identifiers are not.
- **Generated or technical page-designer values**: reading type names and descriptions
  (`f.type`, `f.doc`) come from `protocol/fields.def` and stay English in the reading picker
  and its hint; field ids such as `qt_fuel` and game action names such as
  `v_toggle_landing_system` are identifiers and are not translated. The default page name
  `Custom page` stays English in the script because it is saved and sent to the panels (the
  firmware has the same fallback); names the user types are of course kept verbatim.
- **Spoken phrases quoted in Russian copy** (`let's talk`, `stop listening`, `voice control on`,
  `start listening`, the radio commands, example memory phrases) stay in English so they still
  match what the recognisers expect; the surrounding explanations are Russian.
- **Number formatting** (`fmtN`, `fmtAmt`, `fmtK`) still follows the browser locale, not the
  selected panel language; dates in Logbook use the selected language's locale.
- **Firmware / ESP32 (C, LVGL)** panel pages, **Android** app, **desktop-panel** C window, the
  native window/tray strings and bridge CLI/log output are untouched — see the plan below.

## Plan for firmware and server strings

1. **Bridge (Rust) messages — next phase, highest value.** Replace human-readable output with
   message ids + parameters (e.g. `{"code":"mining.verdict...", "args":{…}}`) and let the web
   panel render them through the same dictionaries, or have the bridge read these JSON files
   and pick `ui_lang`. Start with the most visible: game link, update/flash/model/PlanetFab
   job messages, mining verdict/notes, voice/companion errors. Keep the old string field as a
   fallback for older panels. This is a broader Rust change that should be tested on Windows
   with the real bridge; it was not attempted here.
2. **Firmware (ESP32 C/C++, LVGL).** Add per-language string tables for the panel UI
   (identical key ids), choose the language from a bridge-provided setting or a panel setting
   saved in NVS, and fall back to English. Before Russian ships there, add a Cyrillic subset to
   the embedded LVGL fonts (check flash budget and glyph coverage), and verify with the
   simulator (`sim/`) screenshots. Do not translate protocol field names or page ids. Other
   board firmware folders (`firmware-p4*`) follow the same core string table where they use
   `vmfd_core`.
3. **Android / Wi-Fi panels and desktop-panel.** Use Android resources (`values-ru/strings.xml`)
   or sync the bridge language to the device; the desktop panel C strings get the same table
   approach as firmware. These are separate changes with their own rendering tests.

## Checks

```
python tools/check_web_i18n.py      # dictionaries, parity, placeholders, markup, key usage, registration
node tools/check_web_scripts.mjs    # node --check on the 3 script blocks + i18n runtime/fallback tests
                                    # (including 2.0 page-designer plural, theme, radio and companion keys)
```

`cargo check`/`cargo test` were not run in the localization environment (no Rust toolchain is
installed or on `PATH`); the Rust edit is limited to embedding the files, one
`#[serde(default)]` settings field and a `POST /api/lang` handler mirroring `/api/intro`.
Upstream's Rust changes (page designer, radio, companion, updater, …) are untouched. Run
`cargo test --release` and `cargo build --release` on a machine with Rust 1.88+ before merging.
