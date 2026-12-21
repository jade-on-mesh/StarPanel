#!/bin/sh
# Fetches what the M5Stack Tab5 build needs into third_party/ (not kept in this repository):
#  - Espressif's GT911 touch driver (esp-bsp, Apache-2.0) for the first Tab5s, as plain components
#    (the screens' start-up tables are in main/tab5_init.h);
#  - LVGL 9.2.2, with a one-line lv_conf.h pointing at StarScreen's own.
set -e
cd "$(dirname "$0")"
BSP_COMMIT=850ee485e9b03c32bc2a2bbc433dbfe98c132a6d
mkdir -p third_party/components
cd third_party
if [ ! -d esp-bsp ]; then
  git clone -q --depth 1 --filter=blob:none --sparse https://github.com/espressif/esp-bsp.git
  git -C esp-bsp sparse-checkout set components/lcd_touch/esp_lcd_touch components/lcd_touch/esp_lcd_touch_gt911
  git -C esp-bsp fetch -q --depth 1 --filter=blob:none origin "$BSP_COMMIT" && git -C esp-bsp checkout -q "$BSP_COMMIT"
fi
# Plain components: the sources and headers, with build files of our own (no component manager).
mk() { # name, source dir
  rm -rf "components/$1"; mkdir -p "components/$1"
  cp -r "$2"/*.c "$2"/include "components/$1/"
  [ -d "$2/priv_include" ] && cp -r "$2/priv_include" "components/$1/" || true
  for k in "$2"/Kconfig*; do [ -f "$k" ] && cp "$k" "components/$1/"; done; true
}
mk esp_lcd_touch esp-bsp/components/lcd_touch/esp_lcd_touch
mk esp_lcd_touch_gt911 esp-bsp/components/lcd_touch/esp_lcd_touch_gt911
cat > components/esp_lcd_touch/CMakeLists.txt <<'X'
idf_component_register(SRCS "esp_lcd_touch.c" INCLUDE_DIRS "include" REQUIRES esp_lcd driver)
X
cat > components/esp_lcd_touch_gt911/CMakeLists.txt <<'X'
idf_component_register(SRCS "esp_lcd_touch_gt911.c" INCLUDE_DIRS "include" PRIV_INCLUDE_DIRS "priv_include" REQUIRES esp_lcd esp_lcd_touch driver)
X
[ -d components/esp_lcd_touch_gt911/priv_include ] || mkdir -p components/esp_lcd_touch_gt911/priv_include
if [ ! -d lvgl ]; then
  git clone -q --depth 1 -b v9.2.2 https://github.com/lvgl/lvgl.git
fi
printf '#include "../../firmware/include/lv_conf.h"\n' > lv_conf.h
echo "third_party ready"
