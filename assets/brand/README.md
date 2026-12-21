# StarScreen brand

| File | Use |
|---|---|
| `starscreen-logo-dark.svg` / `.png` | Logo for dark backgrounds (transparent) |
| `starscreen-logo-light.svg` / `.png` | Logo for light backgrounds (transparent) |
| `starscreen-logo-dark-tagline.svg` / `.png` | Logo and tagline on the dark ground |
| `starscreen-logo-light-tagline.svg` / `.png` | Logo and tagline on the light ground |
| `starscreen-icon.svg`, `starscreen-icon-512/256/64.png` | App icon |

The SVGs have their letters as outlines, so they look the same without the fonts installed.

- **Wordmark:** Orbitron, slanted 12°: "Star" ExtraBold (800), "Screen" Regular (400).
- **Tagline:** Exo Italic 400, all caps, wide letter spacing: "Physical Cockpit Displays For Star Citizen".
- **Mark:** an original swept vector, pointing up and to the right at 45°, in the Screen colour
  (lower blade one shade darker).

| Colour | Dark ground | Light ground |
|---|---|---|
| Ground | `#0A0F1C` | `#F4F7FC` |
| "Star" | `#F2F6FF` | `#0A1630` |
| "Screen" and the mark | `#9FB4D6` | `#3B5378` |
| Lower blade | `#7F96BC` | `#2C4166` |
| Tagline | `#7D8FB0` | `#5A6B88` |

Orbitron and Exo are under the SIL Open Font License 1.1. Regenerate the files with `python3 tools/make_logo.py`
(needs `fonttools` and `cairosvg`, and the two fonts from github.com/google/fonts).
