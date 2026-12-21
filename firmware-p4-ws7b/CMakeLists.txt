# StarScreen for the Waveshare ESP32-P4-WIFI6-Touch-LCD-7B (ESP32-P4, 7" 1024x600 MIPI-DSI EK79007
# screen, GT911 touch). Built with ESP-IDF 5.5. The StarScreen core (../firmware/lib/vmfd_core) is shared with the
# other boards; Espressif's EK79007 and GT911 drivers (Apache-2.0) and LVGL are fetched by
# fetch_drivers.sh.
cmake_minimum_required(VERSION 3.16)
set(EXTRA_COMPONENT_DIRS "${CMAKE_CURRENT_LIST_DIR}/third_party/components")
include($ENV{IDF_PATH}/tools/cmake/project.cmake)
project(starscreen-ws7b)
