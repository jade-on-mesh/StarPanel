// LVGL 9.2 configuration shared by every StarScreen board and the desktop simulator.
#ifndef LV_CONF_H
#define LV_CONF_H

#define LV_COLOR_DEPTH 16

// Memory: boards with PSRAM use the C library allocator (Arduino routes big blocks to PSRAM);
// the classic-ESP32 CYD uses LVGL's own pool in internal RAM.
#ifdef VMFD_LV_BUILTIN_MEM
  #define LV_USE_STDLIB_MALLOC LV_STDLIB_BUILTIN
  #ifndef LV_MEM_SIZE
    #define LV_MEM_SIZE (72U * 1024U)
  #endif
#else
  #define LV_USE_STDLIB_MALLOC LV_STDLIB_CLIB
#endif
#define LV_USE_STDLIB_STRING LV_STDLIB_CLIB
#define LV_USE_STDLIB_SPRINTF LV_STDLIB_CLIB

#define LV_DEF_REFR_PERIOD 16  // also how often touch is read
#define LV_DPI_DEF 130

// Drawing on both cores (ESP32-S3 boards, which have the RAM for it): a page is cut into
// pieces and two drawing tasks share them. The CYDs and the simulator draw on one.
#if defined(VMFD_LV_THREADS) && !defined(VMFD_LV_BUILTIN_MEM)
  #define LV_USE_OS LV_OS_FREERTOS
  #define LV_DRAW_SW_DRAW_UNIT_CNT 2
  #define LV_DRAW_THREAD_STACK_SIZE (10 * 1024)
  #define LV_DRAW_THREAD_PRIO LV_THREAD_PRIO_MID   // under the serial reader and the screen copy
#else
  #define LV_USE_OS LV_OS_NONE
#endif
#define LV_DRAW_BUF_STRIDE_ALIGN 1
#define LV_DRAW_BUF_ALIGN 4
#define LV_DRAW_LAYER_SIMPLE_BUF_SIZE (24 * 1024)
#define LV_USE_DRAW_SW 1
#define LV_DRAW_SW_COMPLEX 1
#define LV_DRAW_SW_SHADOW_CACHE_SIZE 0
#define LV_DRAW_SW_CIRCLE_CACHE_SIZE 8
#define LV_GRADIENT_MAX_STOPS 3

#define LV_USE_LOG 0
#define LV_USE_ASSERT_NULL 1
#define LV_USE_ASSERT_MALLOC 1
#define LV_USE_ASSERT_STYLE 0
#define LV_USE_ASSERT_MEM_INTEGRITY 0
#define LV_USE_ASSERT_OBJ 0

#define LV_USE_FLOAT 1
#define LV_USE_MATRIX 0
#define LV_USE_PERF_MONITOR 0
#define LV_USE_MEM_MONITOR 0
#define LV_USE_SYSMON 0

// Fonts.
#define LV_FONT_MONTSERRAT_10 1
#define LV_FONT_MONTSERRAT_12 1
#define LV_FONT_MONTSERRAT_14 1
#define LV_FONT_MONTSERRAT_16 1
#define LV_FONT_MONTSERRAT_20 1
#define LV_FONT_MONTSERRAT_24 1
#define LV_FONT_MONTSERRAT_28 1
#define LV_FONT_MONTSERRAT_32 1
#ifdef VMFD_SMALL_FONTS
#define LV_FONT_MONTSERRAT_40 0
#define LV_FONT_MONTSERRAT_48 0
#else
#define LV_FONT_MONTSERRAT_40 1
#define LV_FONT_MONTSERRAT_48 1
#endif
#define LV_FONT_UNSCII_8 0
#define LV_FONT_UNSCII_16 1
#define LV_FONT_DEFAULT &lv_font_montserrat_14

#define LV_USE_FONT_PLACEHOLDER 1
#define LV_TXT_ENC LV_TXT_ENC_UTF8

// Widgets in use.
#define LV_USE_ARC 1
#define LV_USE_BAR 1
#define LV_USE_BUTTON 1
#define LV_USE_LABEL 1
#define LV_LABEL_TEXT_SELECTION 0
#define LV_LABEL_LONG_TXT_HINT 1
#define LV_USE_LINE 1
#define LV_USE_SCALE 1
#define LV_USE_SLIDER 1
#define LV_USE_SWITCH 1
#define LV_USE_IMAGE 1
#define LV_USE_ANIMIMG 0
#define LV_USE_BUTTONMATRIX 1
#define LV_USE_CALENDAR 0
#define LV_USE_CANVAS 1
#define LV_USE_CHART 0
#define LV_USE_CHECKBOX 0
#define LV_USE_DROPDOWN 1
#define LV_USE_IMAGEBUTTON 0
#define LV_USE_KEYBOARD 1
#define LV_USE_LED 0
#define LV_USE_LIST 0
#define LV_USE_MENU 0
#define LV_USE_MSGBOX 0
#define LV_USE_ROLLER 0
#define LV_USE_SPAN 0
#define LV_USE_SPINBOX 0
#define LV_USE_SPINNER 0
#define LV_USE_TABLE 0
#define LV_USE_TABVIEW 0
#define LV_USE_TEXTAREA 1
#define LV_USE_TILEVIEW 0
#define LV_USE_WIN 0

#define LV_USE_FLEX 1
#define LV_USE_QRCODE 1
#define LV_USE_GRID 0

#define LV_USE_THEME_DEFAULT 1
#define LV_THEME_DEFAULT_DARK 1
#define LV_THEME_DEFAULT_GROW 0
#define LV_USE_THEME_SIMPLE 0
#define LV_USE_THEME_MONO 0

#define LV_BUILD_EXAMPLES 0
#define LV_USE_DEMO_WIDGETS 0

#endif
