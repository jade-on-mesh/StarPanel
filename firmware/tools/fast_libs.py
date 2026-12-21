# Compile the drawing library and the panel core for speed (-O2); everything else stays -Os so the
# firmware still fits. Runs after PlatformIO has set up its library builders.
Import("env")

FAST = ("lvgl", "vmfd_core")

for lb in env.GetLibBuilders():
    if lb.name in FAST:
        lb.env.Append(CCFLAGS=["-O2"])
        print("StarScreen: building %s with -O2" % lb.name)
