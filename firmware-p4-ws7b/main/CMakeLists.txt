# The board glue plus the StarScreen core shared with every other panel.
file(GLOB CORE_SRCS "${CMAKE_CURRENT_LIST_DIR}/../../firmware/lib/vmfd_core/src/*.c"
                    "${CMAKE_CURRENT_LIST_DIR}/../../firmware/lib/vmfd_core/src/fonts/*.c")
idf_component_register(
    SRCS "main.cpp" ${CORE_SRCS}
    INCLUDE_DIRS "." "../../firmware/lib/vmfd_core/src"
    REQUIRES lvgl esp_lcd esp_lcd_ek79007 esp_lcd_touch esp_lcd_touch_gt911 esp_driver_usb_serial_jtag esp_driver_uart
             esp_driver_i2c esp_driver_ledc esp_driver_gpio nvs_flash esp_timer esp_hw_support
)
target_link_options(${COMPONENT_LIB} INTERFACE
    "-Wl,--wrap=lv_obj_set_local_style_prop" "-Wl,--wrap=lv_obj_add_flag" "-Wl,--wrap=lv_obj_remove_flag")
target_compile_options(${COMPONENT_LIB} PRIVATE -Wno-unused-function -Wno-unused-variable -Wno-format-truncation)
