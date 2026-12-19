# Fonts

LVGL bitmap fonts converted with [lv_font_conv](https://github.com/lvgl/lv_font_conv) from
open-licence (SIL OFL 1.1) typefaces. Symbols fall back to LVGL's built-in Montserrat.

| Files | Typeface | Used by |
|---|---|---|
| `vmfd_barlow_ci_*.c` | Barlow Condensed SemiBold Italic (The Barlow Project Authors), OFL 1.1, see `OFL-Barlow.txt` | Origin |

Regenerate a size:

```
node lv_font_conv.js --font BarlowCondensed-SemiBoldItalic.ttf -r 0x20-0x7E,0xB0,0xB7 --size 16 --bpp 4 \
  --format lvgl --no-compress --lv-include lvgl.h --lv-font-name vmfd_barlow_ci_16 \
  --lv-fallback lv_font_montserrat_16 -o vmfd_barlow_ci_16.c
```
