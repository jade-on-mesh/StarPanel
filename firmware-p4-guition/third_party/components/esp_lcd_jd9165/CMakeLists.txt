idf_component_register(SRCS "esp_lcd_jd9165.c" INCLUDE_DIRS "include" REQUIRES esp_lcd driver)
target_compile_definitions(${COMPONENT_LIB} PRIVATE ESP_LCD_JD9165_VER_MAJOR=2 ESP_LCD_JD9165_VER_MINOR=0 ESP_LCD_JD9165_VER_PATCH=2)
