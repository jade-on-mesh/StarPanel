package io.github.jade_on_mesh.starscreen;

import android.app.Activity;
import android.app.PendingIntent;
import android.content.Intent;
import android.content.pm.PackageInfo;
import android.content.pm.PackageInstaller;
import android.content.pm.PackageManager;
import android.content.pm.Signature;
import android.net.Uri;
import android.os.Build;
import android.provider.Settings;
import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.HttpURLConnection;
import java.net.URL;
import java.security.MessageDigest;
import java.util.Arrays;
import java.util.HashSet;
import java.util.Set;
import org.json.JSONArray;
import org.json.JSONObject;

/**
 * Updates this app from inside it: looks up StarScreen's newest release on GitHub, downloads its
 * APK, checks it against the checksum GitHub gives, and hands it to Android's installer, which
 * asks before it replaces anything. Only when you press Update app; nothing about you is sent.
 */
final class AppUpdate {
    /** What's going on, for the panel's Settings page (see vmfd_board_update_self_status). */
    static final int NOTHING = 0, LOOKING = 1, NEWEST = 3, DOWNLOADING = 4, INSTALLING = 5, STUCK = 6;
    static final String INSTALLED = "io.github.jade_on_mesh.starscreen.INSTALLED";
    private static final String LATEST = "https://api.github.com/repos/jade-on-mesh/StarScreen/releases/latest";
    private static final String APK = "StarScreen-android.apk";
    private static boolean busy;

    private AppUpdate() {}

    static synchronized void start(Activity a) {
        if (busy) return;
        // Android lets an app install only once you've allowed that app to: its own switch.
        if (!a.getPackageManager().canRequestPackageInstalls()) {
            Native.updateStatus(STUCK, 0, "Allow StarScreen to install its updates, come back, then press Update app again.");
            a.startActivity(new Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES, Uri.parse("package:" + a.getPackageName())));
            return;
        }
        busy = true;
        new Thread(() -> {
            try {
                run(a);
            } catch (Exception e) {
                Native.updateStatus(STUCK, 0, "The update didn't work: " + (e.getMessage() == null ? e.getClass().getSimpleName() : e.getMessage()));
            } finally {
                synchronized (AppUpdate.class) { busy = false; }
            }
        }, "StarScreen update").start();
    }

    /** "2.0.10" is newer than "2.0.9"; a leading v is let go. */
    static boolean newer(String a, String b) {
        int[] x = parts(a), y = parts(b);
        for (int i = 0; i < 3; i++) if (x[i] != y[i]) return x[i] > y[i];
        return false;
    }
    private static int[] parts(String v) {
        int[] n = new int[3];
        String[] p = v.replaceFirst("^[vV]", "").split("[^0-9]+");
        for (int i = 0; i < 3 && i < p.length; i++) if (!p[i].isEmpty()) n[i] = Integer.parseInt(p[i]);
        return n;
    }

    private static HttpURLConnection open(String url) throws IOException {
        HttpURLConnection c = (HttpURLConnection) new URL(url).openConnection();
        c.setConnectTimeout(10000);
        c.setReadTimeout(20000);
        c.setRequestProperty("User-Agent", "StarScreen-Android");
        if (c.getResponseCode() != 200) throw new IOException("GitHub answered " + c.getResponseCode());
        return c;
    }

    private static void run(Activity a) throws Exception {
        Native.updateStatus(LOOKING, 0, "Looking for the newest version...");
        StringBuilder text = new StringBuilder();
        HttpURLConnection c = open(LATEST);
        try (InputStream in = c.getInputStream()) {
            byte[] b = new byte[8192];
            java.io.ByteArrayOutputStream all = new java.io.ByteArrayOutputStream();
            for (int n; (n = in.read(b)) > 0; ) all.write(b, 0, n);
            text.append(all.toString("UTF-8"));
        }
        JSONObject rel = new JSONObject(text.toString());
        String tag = rel.getString("tag_name").replaceFirst("^v", "");
        if (!newer(tag, Native.version())) {
            Native.updateStatus(NEWEST, 0, "This app is the newest version, " + Native.version() + ".");
            return;
        }
        JSONObject apk = null;
        JSONArray assets = rel.getJSONArray("assets");
        for (int i = 0; i < assets.length(); i++) if (APK.equals(assets.getJSONObject(i).getString("name"))) apk = assets.getJSONObject(i);
        if (apk == null) {
            Native.updateStatus(STUCK, 0, "Version " + tag + " is still being built. Try again in a few minutes.");
            return;
        }
        File f = new File(a.getCacheDir(), "update.apk");
        String sum = download(apk.getString("browser_download_url"), f, apk.optLong("size", 0), tag);
        String want = apk.optString("digest", "");
        if (want.startsWith("sha256:") && !want.substring(7).equalsIgnoreCase(sum)) {
            f.delete();
            throw new IOException("the download was damaged. Try again.");
        }
        if (!sameSigner(a, f)) {
            // Android would turn it down: say what to do about it instead.
            f.delete();
            Native.updateStatus(STUCK, 0, "Version " + tag + " is signed with StarScreen's new key, so Android won't put it over this one. Just this once: uninstall StarScreen, then install it from the releases page.");
            return;
        }
        Native.updateStatus(INSTALLING, 100, "Android is asking whether to install " + tag + ".");
        install(a, f);
    }

    private static String download(String url, File to, long size, String tag) throws Exception {
        MessageDigest sha = MessageDigest.getInstance("SHA-256");
        HttpURLConnection c = open(url);
        long all = c.getContentLengthLong() > 0 ? c.getContentLengthLong() : size, got = 0;
        int told = -1;
        try (InputStream in = c.getInputStream(); OutputStream out = new FileOutputStream(to)) {
            byte[] b = new byte[65536];
            for (int n; (n = in.read(b)) > 0; ) {
                out.write(b, 0, n);
                sha.update(b, 0, n);
                got += n;
                int pct = all > 0 ? (int) (got * 100 / all) : 0;
                if (pct != told) Native.updateStatus(DOWNLOADING, told = pct, "Downloading " + tag + ": " + pct + "%");
            }
        }
        if (all > 0 && got != all) throw new IOException("the download stopped early. Try again.");
        StringBuilder s = new StringBuilder();
        for (byte x : sha.digest()) s.append(String.format("%02x", x));
        return s.toString();
    }

    @SuppressWarnings("deprecation")
    private static Set<Signature> signers(PackageManager pm, PackageInfo p) {
        Signature[] s = Build.VERSION.SDK_INT >= 28 ? (p == null || p.signingInfo == null ? null : p.signingInfo.getApkContentsSigners()) : p == null ? null : p.signatures;
        return s == null ? new HashSet<>() : new HashSet<>(Arrays.asList(s));
    }

    @SuppressWarnings("deprecation")
    private static boolean sameSigner(Activity a, File f) throws Exception {
        PackageManager pm = a.getPackageManager();
        int flag = Build.VERSION.SDK_INT >= 28 ? PackageManager.GET_SIGNING_CERTIFICATES : PackageManager.GET_SIGNATURES;
        Set<Signature> mine = signers(pm, pm.getPackageInfo(a.getPackageName(), flag)), theirs = signers(pm, pm.getPackageArchiveInfo(f.getPath(), flag));
        // (Some versions of Android can't read a file's signers: then the installer decides.)
        return theirs.isEmpty() || mine.equals(theirs);
    }

    private static void install(Activity a, File f) throws Exception {
        PackageInstaller pi = a.getPackageManager().getPackageInstaller();
        PackageInstaller.SessionParams p = new PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL);
        p.setAppPackageName(a.getPackageName());
        int id = pi.createSession(p);
        try (PackageInstaller.Session s = pi.openSession(id)) {
            try (InputStream in = new FileInputStream(f); OutputStream out = s.openWrite("StarScreen", 0, f.length())) {
                byte[] b = new byte[65536];
                for (int n; (n = in.read(b)) > 0; ) out.write(b, 0, n);
                s.fsync(out);
            }
            Intent back = new Intent(a, MainActivity.class).setAction(INSTALLED);
            int flags = PendingIntent.FLAG_UPDATE_CURRENT | (Build.VERSION.SDK_INT >= 31 ? PendingIntent.FLAG_MUTABLE : 0);
            s.commit(PendingIntent.getActivity(a, id, back, flags).getIntentSender());
        }
        f.delete();
    }

    /** Android's answer about the install. */
    @SuppressWarnings("deprecation")
    static void answered(Activity a, Intent i) {
        int st = i.getIntExtra(PackageInstaller.EXTRA_STATUS, PackageInstaller.STATUS_FAILURE);
        if (st == PackageInstaller.STATUS_PENDING_USER_ACTION) {
            Intent ask = i.getParcelableExtra(Intent.EXTRA_INTENT);
            if (ask != null) a.startActivity(ask);
        } else if (st == PackageInstaller.STATUS_SUCCESS) {
            Native.updateStatus(NEWEST, 100, "Updated.");
        } else if (st == PackageInstaller.STATUS_FAILURE_ABORTED) {
            Native.updateStatus(STUCK, 0, "Not installed. Press Update app when you're ready.");
        } else {
            String why = i.getStringExtra(PackageInstaller.EXTRA_STATUS_MESSAGE);
            Native.updateStatus(STUCK, 0, "Android didn't install it" + (why == null ? "." : ": " + why));
        }
    }
}
