# StarScreen for the LILYGO T-Display-P4 (ESP32-P4, MIPI-DSI screen). Built with ESP-IDF 5.5, not
# PlatformIO: the P4 needs it. The StarScreen core (../firmware/lib/vmfd_core) is shared with the
# other boards; LilyGo's board drivers are fetched by fetch_drivers.sh (see README.md).
cmake_minimum_required(VERSION 3.16)
include($ENV{IDF_PATH}/tools/cmake/project.cmake)
project(starscreen-tdisplayp4)
