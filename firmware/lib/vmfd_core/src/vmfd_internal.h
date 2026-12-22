// Internal interfaces between the core's modules.
#pragma once
#include "vmfd_core.h"

#ifdef __cplusplus
extern "C" {
#endif

#define VMFD_PROTO_VERSION 1
#define VMFD_MAX_FRAME 512
#define VMFD_STR_MAX 64

// protocol
void vmfd_proto_init(uint8_t kind, const char *name, const uint16_t *subs, int sub_count);
void vmfd_proto_tick(void);
bool vmfd_proto_welcomed(void);
uint32_t vmfd_store_generation(void);   // bumps on every applied STATE message

// Encoders/decoders exposed for tests.
uint16_t vmfd_crc16(const uint8_t *data, size_t len);
size_t vmfd_frame_encode(const uint8_t *payload, size_t len, uint8_t *out, size_t out_size);

// UI
void vmfd_ui_init(vmfd_layout_t layout, int w, int h);
void vmfd_ui_set_board_layout(vmfd_layout_t layout);
vmfd_layout_t vmfd_role_layout(uint8_t role, vmfd_layout_t board);
uint8_t vmfd_layout_kind(vmfd_layout_t layout);
void vmfd_proto_set_kind(uint8_t kind, const uint16_t *subs, int sub_count);
void vmfd_ui_tick(void);
const uint16_t *vmfd_ui_subscriptions(vmfd_layout_t layout, int *count);  // NULL = all fields

void vmfd_heap_probe(const char *where);
void vmfd_send_log(const char *t);
extern volatile const char *g_vmfd_step;
#ifdef __cplusplus
}
#endif
