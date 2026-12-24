// StarScreen Panel as a SteamVR overlay (see vr.c).
#pragma once
#include <stdbool.h>
#include <stdint.h>

enum { VR_OFF, VR_LEFT, VR_RIGHT, VR_LOW, VR_WRIST_LEFT, VR_WRIST_RIGHT };

int vr_place_by_name(const char *name);
void vr_set_width(float metres);
void vr_set_pos(float x, float y, float z);
void vr_set_rot(float pitch, float yaw, float roll);
bool vr_start(int place, int w, int h, const char *name);
bool vr_active(void);
void vr_frame(const uint32_t *bgrx, bool changed);
bool vr_poll(int *x, int *y, bool *down, bool *moved);
void vr_stop(void);
const char *vr_status(void);
