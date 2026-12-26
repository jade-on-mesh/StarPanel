package io.github.jade_on_mesh.starscreen;

import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertTrue;

import org.junit.Test;

public class AppUpdateTest {
    @Test public void newerVersions() {
        assertTrue(AppUpdate.newer("2.0.10", "2.0.9"));
        assertTrue(AppUpdate.newer("v2.1.0", "2.0.9"));
        assertTrue(AppUpdate.newer("3.0", "2.9.9"));
        assertFalse(AppUpdate.newer("2.0.4", "2.0.4"));
        assertFalse(AppUpdate.newer("2.0.3", "2.0.4"));
    }
}
