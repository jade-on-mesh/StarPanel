# Fonts

LVGL bitmap fonts converted with [lv_font_conv](https://github.com/lvgl/lv_font_conv) from
open-licence (SIL OFL 1.1) typefaces. Symbols fall back to LVGL's built-in Montserrat.

| Files | Typeface | Used by |
|---|---|---|
| `vmfd_barlow_ci_*.c` | Barlow Condensed SemiBold Italic (The Barlow Project Authors), OFL 1.1, see `OFL-Barlow.txt` | Origin |
| `vmfd_sq_*.c` | Converted from Saira Semi Condensed SemiBold (The Saira Project Authors), OFL 1.1, see `OFL-Saira.txt`. "Saira" is a Reserved Font Name, so the converted bitmaps carry a name of their own. | Aegis, Anvil |
| `vmfd_barlow_c_*.c` | Barlow Condensed SemiBold (The Barlow Project Authors), OFL 1.1, see `OFL-Barlow.txt` | Argo |
| `vmfd_wide_*.c` | Converted from Michroma (The Michroma Project Authors), OFL 1.1, see `OFL-Michroma.txt` | Banu |
| `vmfd_kode_*.c` | Kode Mono SemiBold (The Kode Mono Project Authors), OFL 1.1, see `OFL-KodeMono.txt` | Grey's Market |
| `vmfd_sofia_*.c` | Sofia Sans Condensed SemiBold Italic (The Sofia Sans Project Authors), OFL 1.1, see `OFL-SofiaSans.txt` | Crusader |
| `vmfd_aw_*.c` | Converted from Audiowide (Astigmatic), OFL 1.1, see `OFL-Audiowide.txt`. "Audiowide" is a Reserved Font Name, so the converted bitmaps carry a name of their own. | Esperia |
| `vmfd_tit_*.c` | Titillium Web SemiBold Italic (Accademia di Belle Arti di Urbino), OFL 1.1, see `OFL-TitilliumWeb.txt` | Aopoa |
| `vmfd_ant_*.c` | Antonio SemiBold (The Antonio Project Authors), OFL 1.1, see `OFL-Antonio.txt` | StarTrip |

Regenerate a size:

```
node lv_font_conv.js --font BarlowCondensed-SemiBoldItalic.ttf -r 0x20-0x7E,0xB0,0xB7 --size 16 --bpp 4 \
  --format lvgl --no-compress --lv-include lvgl.h --lv-font-name vmfd_barlow_ci_16 \
  --lv-fallback lv_font_montserrat_16 -o vmfd_barlow_ci_16.c
```
