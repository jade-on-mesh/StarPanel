# StarScreen for the M5Stack Tab5 (ESP32-P4, 5" 1280x720 MIPI-DSI screen: ILI9881C + GT911 on the
# first units, ST7123 or ST7121 with built-in touch on later ones, found at start-up). Built with
# ESP-IDF 5.5. The StarScreen core (../firmware/lib/vmfd_core) is shared with the other boards;
# Espressif's GT911 driver (Apache-2.0) and LVGL are fetched by fetch_drivers.sh.
cmake_minimum_required(VERSION 3.16)
set(EXTRA_COMPONENT_DIRS "${CMAKE_CURRENT_LIST_DIR}/third_party/components")
include($ENV{IDF_PATH}/tools/cmake/project.cmake)
project(starscreen-tab5)
