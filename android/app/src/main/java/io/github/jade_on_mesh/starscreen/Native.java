package io.github.jade_on_mesh.starscreen;

/** The panel core (C, the same code the ESP32 panels run). Every call but setSurface and touch must come from the panel thread. */
public final class Native {
    static { System.loadLibrary("starscreen"); }
    private Native() {}

    public static final int LAYOUT_MFD = 1, LAYOUT_PANEL = 2;
    public static final int FLAG_HAPTIC = 1, FLAG_BRIGHTNESS = 2, FLAG_UPDATE = 4;

    public static native void init(String filesDir, int layout, int width, int height, String panelName);
    public static native void setSurface(Object surface);
    public static native void touch(int x, int y, boolean down);
    public static native void rx(byte[] data, int len);
    public static native int tick();
    public static native byte[] takeTx();
    public static native int brightness();
    public static native void audio(boolean on);
    public static native String version();
    /** How this app's own update is going (AppUpdate), for the Settings page. From any thread. */
    public static native void updateStatus(int state, int pct, String msg);
}
