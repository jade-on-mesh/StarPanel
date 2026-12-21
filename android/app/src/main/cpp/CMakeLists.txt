# The panel core and LVGL, built for Android. LVGL 9.2 is cloned into android/lvgl:
#   git clone --depth 1 -b release/v9.2 https://github.com/lvgl/lvgl.git android/lvgl
cmake_minimum_required(VERSION 3.18)
project(starscreen C)

get_filename_component(REPO "${CMAKE_CURRENT_SOURCE_DIR}/../../../../.." ABSOLUTE)
set(LVGL_DIR "${REPO}/android/lvgl" CACHE PATH "LVGL source folder")
set(CORE "${REPO}/firmware/lib/vmfd_core/src")
if(NOT EXISTS "${LVGL_DIR}/lvgl.h")
  message(FATAL_ERROR "LVGL not found in ${LVGL_DIR}: git clone --depth 1 -b release/v9.2 https://github.com/lvgl/lvgl.git android/lvgl")
endif()

file(GLOB_RECURSE LVGL_SRC "${LVGL_DIR}/src/*.c")
add_library(lvgl STATIC ${LVGL_SRC})
target_include_directories(lvgl PUBLIC "${LVGL_DIR}" "${REPO}/firmware/include")
target_compile_definitions(lvgl PUBLIC LV_CONF_INCLUDE_SIMPLE)
target_compile_options(lvgl PRIVATE -O2 -w)

file(GLOB_RECURSE CORE_SRC "${CORE}/*.c")
add_library(starscreen SHARED android_board.c ${CORE_SRC})
target_include_directories(starscreen PRIVATE "${CORE}")
target_compile_options(starscreen PRIVATE -O2 -Wall -Wno-unused-parameter -Wno-missing-field-initializers)
target_link_libraries(starscreen lvgl android log aaudio m)
# Redraw only what changed (firmware/lib/vmfd_core/src/vmfd_lvfast.c): every build needs these.
target_link_options(starscreen PRIVATE -Wl,--wrap=lv_obj_set_local_style_prop -Wl,--wrap=lv_obj_add_flag -Wl,--wrap=lv_obj_remove_flag)
