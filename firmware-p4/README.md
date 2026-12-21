# StarScreen for the LILYGO T-Display-P4

The T-Display-P4 (ESP32-P4, MIPI-DSI screen) runs the full StarScreen MFD in landscape on either
of its screens: the 4.05" TFT (1168×540) or the 4.1" AMOLED (1232×568). The board's driver works
out which one is fitted. Connect it to the PC with the **P4.U** USB-C port (the right-hand one); the
left port only charges.

The P4 needs ESP-IDF, so this firmware is built here rather than with PlatformIO like the other
boards. It shares StarScreen's panel core (`../firmware/lib/vmfd_core`) and settings for LVGL
(`../firmware/include/lv_conf.h`).

## Building

With ESP-IDF 5.5.4 or newer:

```sh
./fetch_drivers.sh        # LilyGo's board drivers and LVGL 9.2.2, into third_party/
idf.py build
cd build && python -m esptool --chip esp32p4 merge_bin -o StarScreen-tdisplayp4.bin @flash_args
```

`StarScreen-tdisplayp4.bin` flashes at 0x0 (StarScreen's **Flash a panel** does this). GitHub Actions
builds it for every release (`.github/workflows/build.yml`, job `firmware-p4`).

## Licence

StarScreen's own code is MIT. The screen, touch and power-up drivers come from LilyGo's
[T-Display-P4](https://github.com/Xinyuan-LilyGO/T-Display-P4) project (lilygo_device_driver,
cpp_bus_driver and their libraries), which are **GPL-3.0**. They aren't kept in this repository:
`fetch_drivers.sh` downloads them at a fixed commit when you build. Because the firmware file links
them in, **`StarScreen-tdisplayp4.bin` as a whole is distributed under the GPL-3.0**, with its
complete source being this repository plus those projects at the commits `fetch_drivers.sh` names.

## Not done yet

- Updates over Wi-Fi: the P4 has no Wi-Fi of its own (the ESP32-C6 beside it would need ESP-Hosted).
  This board updates through the PC.
- Sound: the ES8311 audio chip isn't used yet.
