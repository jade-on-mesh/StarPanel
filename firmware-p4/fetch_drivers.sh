#!/bin/sh
# Fetches what the T-Display-P4 build needs into third_party/ (not kept in this repository):
#  - LilyGo's T-Display-P4 board drivers (GPL-3.0), at a fixed commit, with the four driver
#    libraries the screen and touch need;
#  - LVGL 9.2.2, the version the rest of StarScreen uses, with a one-line lv_conf.h pointing at
#    StarScreen's own (../firmware/include/lv_conf.h).
set -e
cd "$(dirname "$0")"
LILYGO_COMMIT=56d80c2912f7a09ce6f8398aaabe3a5db46d5d7c
mkdir -p third_party
cd third_party
if [ ! -d T-Display-P4 ]; then
  git clone -q https://github.com/Xinyuan-LilyGO/T-Display-P4.git
  git -C T-Display-P4 checkout -q "$LILYGO_COMMIT"
  git -C T-Display-P4 submodule update --init --recursive --depth 1 \
    libraries/lilygo_device_driver libraries/cpp_bus_driver \
    libraries/usp_cpp_bus_driver libraries/stsw-st25rfal002_cpp_bus_driver
fi
if [ ! -d lvgl ]; then
  git clone -q --depth 1 -b v9.2.2 https://github.com/lvgl/lvgl.git
fi
printf '#include "../../firmware/include/lv_conf.h"\n' > lv_conf.h
echo "third_party ready"
