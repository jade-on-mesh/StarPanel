package io.github.jade_on_mesh.starscreen;

/**
 * The panel thread: keeps the connection to the bridge (reconnecting when it drops) and runs the
 * panel core, passing bytes both ways. Plain Java, so it's the same on a phone and in tests.
 */
public final class PanelLoop implements Runnable {
    /** Where to connect, and how to sign in. */
    public static final class Target {
        public final String host, deviceId, deviceName, code;
        public final int port;
        public volatile String key;
        public Target(String host, int port, String deviceId, String deviceName, String key, String code) {
            this.host = host; this.port = port; this.deviceId = deviceId; this.deviceName = deviceName; this.key = key; this.code = code;
        }
    }

    public interface Events {
        void status(String text, boolean connected);
        void paired(String bridgeName, String key);
        /** Pairing or signing in was refused: the person has to act (new code, pair again). */
        void refused(String why);
        void flags(int flags);
    }

    private final Target target;
    private final Events events;
    private volatile boolean running = true;
    private Thread thread;

    public PanelLoop(Target t, Events e) { target = t; events = e; }

    public void start() {
        thread = new Thread(this, "StarScreen panel");
        thread.start();
    }

    public void stop() {
        running = false;
        if (thread != null) thread.interrupt();
    }

    /** Stops and waits for the thread, so the panel core is never run by two threads at once. */
    public void stopAndWait() {
        stop();
        if (thread != null && thread != Thread.currentThread()) {
            try { thread.join(3000); } catch (InterruptedException ignored) { }
        }
    }

    @Override public void run() {
        byte[] buf = new byte[8192];
        BridgeLink link = null;
        long nextTry = 0, backoff = 1000;
        int lastFlags = 0;
        while (running) {
            long now = System.currentTimeMillis();
            if (link == null && now >= nextTry) {
                events.status("Connecting to " + target.host + "…", false);
                BridgeLink.Result r = BridgeLink.connect(target.host, target.port, target.deviceId, target.deviceName, target.key, target.code);
                if (r.link != null) {
                    link = r.link;
                    backoff = 1000;
                    if (r.newKey != null) {
                        target.key = r.newKey;
                        events.paired(r.bridgeName, r.newKey);
                    }
                    events.status("Connected to " + r.bridgeName, true);
                } else if (r.error != null && r.error.startsWith("Refused")) {
                    events.refused(r.error);
                    running = false;
                    break;
                } else {
                    events.status(r.error, false);
                    nextTry = now + backoff;
                    backoff = Math.min(backoff * 2, 8000);
                }
            }
            if (link != null) {
                try {
                    int n = link.read(buf);  // waits up to 5 ms
                    if (n < 0) throw new java.io.IOException("the bridge closed the connection");
                    if (n > 0) Native.rx(buf, n);
                } catch (java.io.IOException e) {
                    link.close();
                    link = null;
                    events.status("Connection lost: " + e.getMessage(), false);
                    nextTry = System.currentTimeMillis() + 1000;
                }
            } else {
                try { Thread.sleep(5); } catch (InterruptedException ignored) { }
            }
            int f = Native.tick();
            if (f != lastFlags || (f & ~Native.FLAG_HAPTIC) != 0) events.flags(f);
            lastFlags = f & Native.FLAG_HAPTIC;
            byte[] tx = Native.takeTx();
            if (tx != null && link != null) {
                try {
                    link.write(tx);
                } catch (java.io.IOException e) {
                    link.close();
                    link = null;
                    nextTry = System.currentTimeMillis() + 1000;
                }
            }
        }
        if (link != null) link.close();
    }
}
