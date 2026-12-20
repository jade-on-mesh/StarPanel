package io.github.jade_on_mesh.starpanel;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertNotNull;
import static org.junit.Assert.assertNull;
import static org.junit.Assert.assertTrue;

import org.junit.Test;

public class WifiHandshakeTest {
    // The same value is pinned in the bridge's test (bridge/src/wifi.rs, pairs_then_signs_in).
    @Test public void pairMacMatchesTheBridge() {
        String line = WifiHandshake.pairLine("123456", "00112233445566778899aabbccddeeff", "ffeeddccbbaa99887766554433221100", "phone-1234abcd", "Pixel 8");
        assertEquals("PAIR phone-1234abcd ffeeddccbbaa99887766554433221100 223b3c238c640e7f584a8e1b22c78add8f30d4abceb2c82b730ca011e44d9494 Pixel 8\n", line);
    }

    @Test public void greetingAndBeacon() {
        WifiHandshake.Greeting g = WifiHandshake.parseGreeting("STARPANEL-WIFI 1 00112233445566778899aabbccddeeff GAMING-PC\n");
        assertNotNull(g);
        assertEquals("GAMING-PC", g.bridgeName);
        assertNull(WifiHandshake.parseGreeting("HTTP/1.1 400 Bad Request"));
        Discovery.Found f = Discovery.parse("STARPANEL-WIFI 1 2962 Gaming PC", "192.168.1.20", 5);
        assertNotNull(f);
        assertEquals(2962, f.port);
        assertEquals("Gaming PC", f.name);
        assertNull(Discovery.parse("STARPANEL-WIFI 1 notaport x", "1.2.3.4", 0));
        assertTrue(WifiHandshake.clean("\u0007Pixel\n").equals("Pixel"));
    }
}
