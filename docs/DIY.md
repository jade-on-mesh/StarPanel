# Build your own StarScreen panel

StarScreen runs on ready-made ESP32 touchscreen boards (see the README's list), but you can also
wire one yourself from loose parts and flash it with the CYD 2.8" firmware. This guide shows how.
It's for people comfortable with a soldering iron or jumper wires. Nothing here is sold, and
StarScreen stays free: build one for yourself, or for a friend.

## The quick way: an all-in-one board

You can skip the wiring altogether. These boards need no soldering: plug them into USB and flash
them from StarScreen's **Flash a panel** page.

| Screen | Board | What it's good for |
| --- | --- | --- |
| 2.8" 320x240 | ESP32-2432S028R ("Cheap Yellow Display") | A button box or side panel. The cheapest option. |
| 4.3" 480x272 | Guition JC4827W543C | A small MFD |
| 5" 800x480 | Guition JC8048W550C or Sunton ESP32-8048S050C | A full MFD |
| 7" 800x480 | Elecrow CrowPanel Advance 7.0, Sunton ESP32-8048S070C, Waveshare ESP32-S3-Touch-LCD-7 | A full MFD |
| 5" 1280x720 | M5Stack Tab5 (ESP32-P4) | A sharp MFD in a finished case, battery optional |
| 7" 1024x600 | Guition JC1060P470 or Waveshare ESP32-P4-WIFI6-Touch-LCD-7B (ESP32-P4) | A big, fast MFD |
| 2.1" round | Waveshare ESP32-S3-Touch-LCD-2.1 | A round gauge |

No screen at all? **StarScreen Panel** (StarScreen-Panel.exe, in the Windows download) shows a
panel in a window, on any monitor, including small USB or HDMI screens. You can also open one
from the app's **Wall layout** page.

## The DIY way: an ESP32 and an SPI touchscreen

### Parts

- An **ESP32 DevKit** board (the original ESP32, such as an ESP32-WROOM-32 DevKitC; 4 MB of flash
  or more). An ESP32-S3 won't run this firmware: its pins are different.
- A **2.8" ILI9341 SPI touch display module**, 240x320, with an **XPT2046** resistive touch
  controller. These are the common red modules with an SD card slot. The ST7789 version works too;
  see the note under **Flash it**.
- Jumper wires or a small piece of stripboard, and a USB cable for the DevKit.

### Wiring

The screen and the touch controller each get their own SPI pins. These are the same pins the
"Cheap Yellow Display" uses, so the CYD firmware runs unchanged.

| Display module pin | ESP32 GPIO |
| --- | --- |
| VCC | 3V3 (or 5V if your module has a regulator) |
| GND | GND |
| CS | 15 |
| RESET | EN (or 3V3) |
| DC / RS | 2 |
| SDI (MOSI) | 13 |
| SCK | 14 |
| LED (backlight) | 21 (through a 100 Ω resistor or a small transistor if your module has none) |
| SDO (MISO) | 12 |
| T_CLK | 25 |
| T_CS | 33 |
| T_DIN | 32 |
| T_DO | 39 |
| T_IRQ | 36 |

Optional extras:

- **Speaker:** a small amplifier module (such as a PAM8302) on GPIO 26, for the sounds.

GPIO 12 is a strapping pin. If your board won't boot with the display connected, unplug MISO
while flashing; StarScreen doesn't need to read from the screen.

### Flash it

1. Plug the DevKit into your PC and open StarScreen.
2. Go to **Flash a panel**, pick the port, and choose **CYD 2.8" button box (ESP32-2432S028R)**.
3. Click **Flash**. The panel restarts and finds the bridge on its own.

For an **ST7789** module, build the firmware yourself with PlatformIO: add `-DVMFD_CYD28_ST7789`
to the `cyd28` environment in `firmware/platformio.ini`, then run `pio run -e cyd28 -t upload`.

### Touch

The touch range is set for the CYD's own screen (raw 300 to 3900 across, 200 to 3800 down). If
taps land a little off on your module, change `x_min`, `x_max`, `y_min` and `y_max` in
`firmware/include/board_cyd28.h` and build it yourself as described above.

## A bezel

Every panel shows its buttons on the screen, so a bezel only has to hold the screen and hide the
board. A 3D-printed frame with a 2 mm lip over the screen's black border works well. If you design
one, share it with the community under a free licence. Please don't sell kits, though: StarScreen
uses CIG's telemetry under terms that don't allow selling panels, kits or access.

## Several panels

Plug in as many panels as you have USB ports. StarScreen gives each one its own page and moves
pages around when your situation changes. In the app's **Wall layout** page, put each panel where
it sits around your monitor. Hits then flash across the wall from the side they came from.
