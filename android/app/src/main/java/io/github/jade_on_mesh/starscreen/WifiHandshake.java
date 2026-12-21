package io.github.jade_on_mesh.starscreen;

import java.nio.charset.StandardCharsets;
import java.security.SecureRandom;
import javax.crypto.Mac;
import javax.crypto.spec.SecretKeySpec;

/**
 * The Wi-Fi panel handshake with the StarScreen bridge (bridge/src/wifi.rs). The bridge sends
 * {@code STARSCREEN-WIFI 1 <nonce> <name>}; the device answers with PAIR (proving it knows the
 * 6-digit code) or AUTH (with the key it was given when it paired).
 */
public final class WifiHandshake {
    private WifiHandshake() {}

    /** The bridge's greeting, parsed. */
    public static final class Greeting {
        public final String nonce, bridgeName;
        Greeting(String nonce, String bridgeName) { this.nonce = nonce; this.bridgeName = bridgeName; }
    }

    public static Greeting parseGreeting(String line) {
        if (line == null) return null;
        String[] p = line.trim().split(" ", 4);
        if (p.length < 3 || !p[0].equals("STARSCREEN-WIFI") || !p[1].equals("1")) return null;
        if (!p[2].matches("[0-9a-f]{16,64}")) return null;
        return new Greeting(p[2], p.length > 3 ? p[3] : "StarScreen");
    }

    public static String hmacHex(String key, String msg) {
        try {
            Mac m = Mac.getInstance("HmacSHA256");
            m.init(new SecretKeySpec(key.getBytes(StandardCharsets.UTF_8), "HmacSHA256"));
            byte[] r = m.doFinal(msg.getBytes(StandardCharsets.UTF_8));
            StringBuilder sb = new StringBuilder();
            for (byte b : r) sb.append(String.format("%02x", b & 0xff));
            return sb.toString();
        } catch (Exception e) {
            throw new IllegalStateException(e);
        }
    }

    public static String randomHex(int bytes) {
        byte[] b = new byte[bytes];
        new SecureRandom().nextBytes(b);
        StringBuilder sb = new StringBuilder();
        for (byte x : b) sb.append(String.format("%02x", x & 0xff));
        return sb.toString();
    }

    public static String pairLine(String code, String bridgeNonce, String deviceNonce, String id, String name) {
        String mac = hmacHex(code, "starscreen pair\n" + bridgeNonce + "\n" + deviceNonce + "\n" + id);
        return "PAIR " + id + " " + deviceNonce + " " + mac + " " + clean(name) + "\n";
    }

    public static String authLine(String key, String bridgeNonce, String deviceNonce, String id, String name) {
        String mac = hmacHex(key, "starscreen auth\n" + bridgeNonce + "\n" + deviceNonce + "\n" + id);
        return "AUTH " + id + " " + deviceNonce + " " + mac + " " + clean(name) + "\n";
    }

    static String clean(String name) {
        String s = name == null ? "" : name.replaceAll("[\\p{Cntrl}]", "").trim();
        if (s.length() > 40) s = s.substring(0, 40);
        return s.isEmpty() ? "Android" : s;
    }
}
