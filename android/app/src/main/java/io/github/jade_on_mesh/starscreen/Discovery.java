package io.github.jade_on_mesh.starscreen;

import java.net.DatagramPacket;
import java.net.DatagramSocket;
import java.net.InetAddress;
import java.net.InetSocketAddress;
import java.net.SocketTimeoutException;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;

/** Finds StarScreen bridges on the local network: they announce themselves on UDP port 2963. */
public final class Discovery {
    public static final int PORT = 2963;

    /** A bridge that answered. */
    public static final class Found {
        public final String host, name;
        public final int port;
        public final long seenMs;
        Found(String host, int port, String name, long seenMs) { this.host = host; this.port = port; this.name = name; this.seenMs = seenMs; }
    }

    public interface Listener { void onChange(List<Found> bridges); }

    private final Map<String, Found> found = new LinkedHashMap<>();
    private volatile boolean running;
    private Thread thread;

    /** {@code STARSCREEN-WIFI 1 <port> <name>} from {@code host}, or null. */
    static Found parse(String msg, String host, long now) {
        String[] p = msg.trim().split(" ", 4);
        if (p.length < 3 || !p[0].equals("STARSCREEN-WIFI") || !p[1].equals("1")) return null;
        try {
            int port = Integer.parseInt(p[2]);
            if (port < 1 || port > 65535) return null;
            return new Found(host, port, p.length > 3 ? p[3] : host, now);
        } catch (NumberFormatException e) {
            return null;
        }
    }

    public void start(Listener l) {
        if (running) return;
        running = true;
        thread = new Thread(() -> loop(l), "StarScreen discovery");
        thread.setDaemon(true);
        thread.start();
    }

    public void stop() {
        running = false;
    }

    private void loop(Listener l) {
        try (DatagramSocket s = new DatagramSocket(null)) {
            s.setReuseAddress(true);
            s.setBroadcast(true);
            try {
                s.bind(new InetSocketAddress(PORT));
            } catch (Exception e) {
                s.bind(new InetSocketAddress(0));  // still gets answers to our queries
            }
            s.setSoTimeout(500);
            byte[] q = "STARSCREEN-WIFI? 1".getBytes(StandardCharsets.UTF_8);
            byte[] buf = new byte[256];
            long lastQuery = 0;
            while (running) {
                long now = System.currentTimeMillis();
                if (now - lastQuery > 2000) {
                    lastQuery = now;
                    try { s.send(new DatagramPacket(q, q.length, InetAddress.getByName("255.255.255.255"), PORT)); } catch (Exception ignored) { }
                }
                try {
                    DatagramPacket p = new DatagramPacket(buf, buf.length);
                    s.receive(p);
                    Found f = parse(new String(p.getData(), 0, p.getLength(), StandardCharsets.UTF_8), p.getAddress().getHostAddress(), now);
                    if (f != null) {
                        boolean isNew;
                        synchronized (found) { isNew = found.put(f.host, f) == null; }
                        if (isNew) l.onChange(list());
                    }
                } catch (SocketTimeoutException ignored) {
                }
                // Forget bridges that went quiet.
                boolean dropped = false;
                synchronized (found) {
                    dropped = found.values().removeIf(f -> now - f.seenMs > 10000);
                }
                if (dropped) l.onChange(list());
            }
        } catch (Exception e) {
            // No discovery on this network; addresses can still be typed.
        }
    }

    public List<Found> list() {
        synchronized (found) { return new ArrayList<>(found.values()); }
    }
}
