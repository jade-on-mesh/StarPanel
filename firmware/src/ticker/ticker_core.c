// The panel protocol and field table, built into the LED ticker (it has no LVGL screen, so the
// rest of the panel core stays out). Only in the "ticker" environments.
#ifdef VMFD_TICKER
#include "../../lib/vmfd_core/src/vmfd_fields.c"
#include "../../lib/vmfd_core/src/vmfd_proto.c"
#endif
