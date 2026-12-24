#!/bin/sh
# Builds StarScreen-Panel.exe (Windows) with MinGW: LVGL 9.2.2, the panel core and the window.
#   LVGL=path/to/lvgl ./build.sh   (default: ../firmware-p4/third_party/lvgl, or fetched)
set -e
cd "$(dirname "$0")"
CC=${CC:-x86_64-w64-mingw32-gcc}
WINDRES=${WINDRES:-x86_64-w64-mingw32-windres}
LVGL=${LVGL:-third_party/lvgl}
if [ ! -d "$LVGL/src" ]; then
  mkdir -p third_party
  git clone -q --depth 1 -b v9.2.2 https://github.com/lvgl/lvgl.git third_party/lvgl
  LVGL=third_party/lvgl
fi
mkdir -p build/obj
CFLAGS="-O2 -DLV_CONF_INCLUDE_SIMPLE -DVMFD_DESKTOP -I../firmware/include -I$LVGL -I../firmware/lib/vmfd_core/src -Wno-format-truncation"
SRCS="$(find "$LVGL/src" -name '*.c') $(ls ../firmware/lib/vmfd_core/src/*.c ../firmware/lib/vmfd_core/src/fonts/*.c) main.c vr.c"
OBJS=""
pids=""
for f in $SRCS; do
  o="build/obj/$(echo "$f" | tr '/.' '__').o"
  OBJS="$OBJS $o"
  if [ ! -f "$o" ] || [ "$f" -nt "$o" ]; then
    $CC $CFLAGS -c "$f" -o "$o" &
    pids="$pids $!"
    if [ $(echo $pids | wc -w) -ge ${JOBS:-4} ]; then wait $pids; pids=""; fi
  fi
done
wait $pids
$WINDRES panel.rc -O coff -o build/panel_res.o
$CC -O2 -mwindows -o build/StarScreen-Panel.exe $OBJS build/panel_res.o -Wl,--wrap=lv_obj_set_local_style_prop -Wl,--wrap=lv_obj_add_flag -Wl,--wrap=lv_obj_remove_flag -lws2_32 -lgdi32 -luser32 -lshell32 -static
ls -la build/StarScreen-Panel.exe
