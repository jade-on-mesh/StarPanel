package io.github.jade_on_mesh.starscreen;

import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.InetSocketAddress;
import java.net.Socket;
import java.net.SocketTimeoutException;
import java.nio.charset.StandardCharsets;

/** One connection to the bridge: the handshake, then panel bytes both ways. */
public final class BridgeLink {
    /** What happened when connecting. */
    public static final class Result {
        public final BridgeLink link;    // null when refused or unreachable
        public final String newKey;      // set when this connection paired the device
        public final String bridgeName;
        public final String error;       // why it failed, for the person
        Result(BridgeLink link, String newKey, String bridgeName, String error) {
            this.link = link; this.newKey = newKey; this.bridgeName = bridgeName; this.error = error;
        }
    }

    private final Socket socket;
    private final InputStream in;
    private final OutputStream out;
    private final byte[] leftover;

    private BridgeLink(Socket s, InputStream in, OutputStream out, byte[] leftover) {
        this.socket = s; this.in = in; this.out = out; this.leftover = leftover;
    }

    /**
     * Connects and signs in: with {@code key} if the device paired with this bridge before,
     * otherwise with the 6-digit {@code code}.
     */
    public static Result connect(String host, int port, String deviceId, String deviceName, String key, String code) {
        Socket s = new Socket();
        try {
            s.connect(new InetSocketAddress(host, port), 4000);
            s.setTcpNoDelay(true);
            s.setSoTimeout(6000);
            InputStream in = s.getInputStream();
            OutputStream out = s.getOutputStream();
            WifiHandshake.Greeting g = WifiHandshake.parseGreeting(readLine(in));
            if (g == null) { s.close(); return new Result(null, null, null, "That isn't a StarScreen bridge."); }
            String dn = WifiHandshake.randomHex(16);
            boolean pairing = key == null || key.isEmpty();
            if (pairing && (code == null || !code.matches("\\d{6}"))) {
                s.close();
                return new Result(null, null, g.bridgeName, "Enter the 6-digit code shown in StarScreen on " + g.bridgeName + ".");
            }
            String line = pairing ? WifiHandshake.pairLine(code, g.nonce, dn, deviceId, deviceName)
                                  : WifiHandshake.authLine(key, g.nonce, dn, deviceId, deviceName);
            out.write(line.getBytes(StandardCharsets.UTF_8));
            out.flush();
            String reply = readLine(in);
            if (reply == null) { s.close(); return new Result(null, null, g.bridgeName, "The bridge closed the connection."); }
            if (reply.startsWith("NO")) {
                s.close();
                String why = reply.length() > 3 ? reply.substring(3) : "refused";
                return new Result(null, null, g.bridgeName, "Refused: " + why + ".");
            }
            if (!reply.startsWith("OK")) { s.close(); return new Result(null, null, g.bridgeName, "Unexpected answer from the bridge."); }
            String newKey = pairing && reply.length() > 3 ? reply.substring(3).trim() : null;
            s.setSoTimeout(5);
            return new Result(new BridgeLink(s, in, out, new byte[0]), newKey, g.bridgeName, null);
        } catch (IOException e) {
            try { s.close(); } catch (IOException ignored) { }
            return new Result(null, null, null, "Can't reach " + host + ":" + port + " (" + e.getMessage() + "). "
                    + "Is Wi-Fi panels on in StarScreen, and is this device on the same network?");
        }
    }

    /** Reads a line byte by byte so no panel bytes after it are lost. */
    static String readLine(InputStream in) throws IOException {
        ByteArrayOutputStream b = new ByteArrayOutputStream();
        while (b.size() < 512) {
            int c = in.read();
            if (c < 0) return b.size() == 0 ? null : b.toString("UTF-8");
            if (c == '\n') return b.toString("UTF-8");
            b.write(c);
        }
        throw new IOException("line too long");
    }

    /** Reads what has arrived, waiting a few milliseconds at most. 0 = nothing yet; -1 = closed. */
    public int read(byte[] buf) throws IOException {
        try {
            int n = in.read(buf);
            return n < 0 ? -1 : n;
        } catch (SocketTimeoutException e) {
            return 0;
        }
    }

    public void write(byte[] data) throws IOException {
        out.write(data);
        out.flush();
    }

    public void close() {
        try { socket.close(); } catch (IOException ignored) { }
    }
}
