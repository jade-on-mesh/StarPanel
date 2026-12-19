cmake_minimum_required(VERSION 3.16)
project(vmfd_sim C)

# LVGL 9.2 checkout: pass -DLVGL_DIR=/path/to/lvgl (git clone -b release/v9.2 https://github.com/lvgl/lvgl)
set(LVGL_DIR "${CMAKE_CURRENT_SOURCE_DIR}/../../deps/lvgl" CACHE PATH "LVGL source folder")
set(CORE "${CMAKE_CURRENT_SOURCE_DIR}/../firmware/lib/vmfd_core/src")

file(GLOB_RECURSE LVGL_SRC "${LVGL_DIR}/src/*.c")
add_library(lvgl STATIC ${LVGL_SRC})
target_include_directories(lvgl PUBLIC "${LVGL_DIR}" "${CMAKE_CURRENT_SOURCE_DIR}/../firmware/include")
target_compile_definitions(lvgl PUBLIC LV_CONF_INCLUDE_SIMPLE)
target_compile_options(lvgl PRIVATE -O2 -w)

file(GLOB_RECURSE CORE_SRC "${CORE}/*.c")
add_executable(vmfd_sim main.c ${CORE_SRC})
target_include_directories(vmfd_sim PRIVATE "${CORE}")
target_compile_options(vmfd_sim PRIVATE -O1 -g -Wall -Wextra -Wno-unused-parameter -Wno-missing-field-initializers)
target_link_libraries(vmfd_sim lvgl m)
# --perf names the functions that ask for redraws: wrap LVGL's invalidation, keep frames and
# addresses fixed (no PIE) so addr2line can read the stacks.
target_link_options(vmfd_sim PRIVATE -no-pie -Wl,--wrap=lv_inv_area)
# Redraw only what changed (firmware/lib/vmfd_core/src/vmfd_lvfast.c): every build needs these.
target_link_options(vmfd_sim PRIVATE -Wl,--wrap=lv_obj_set_local_style_prop -Wl,--wrap=lv_obj_add_flag -Wl,--wrap=lv_obj_remove_flag)
set_target_properties(vmfd_sim lvgl PROPERTIES POSITION_INDEPENDENT_CODE OFF)
target_compile_options(vmfd_sim PRIVATE -fno-omit-frame-pointer -fno-pie)
target_compile_options(lvgl PRIVATE -fno-omit-frame-pointer -fno-pie -g)
