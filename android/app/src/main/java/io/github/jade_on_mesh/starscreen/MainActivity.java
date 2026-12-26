package io.github.jade_on_mesh.starscreen;

import android.app.Activity;
import android.content.Context;
import android.content.Intent;
import android.content.SharedPreferences;
import android.content.pm.ActivityInfo;
import android.graphics.Color;
import android.graphics.Typeface;
import android.graphics.drawable.GradientDrawable;
import android.net.wifi.WifiManager;
import android.os.Build;
import android.os.Bundle;
import android.os.VibrationEffect;
import android.os.Vibrator;
import android.text.InputType;
import android.util.TypedValue;
import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.view.WindowInsets;
import android.view.WindowInsetsController;
import android.view.WindowManager;
import android.widget.Button;
import android.widget.EditText;
import android.widget.FrameLayout;
import android.widget.ImageView;
import android.widget.LinearLayout;
import android.widget.RadioButton;
import android.widget.RadioGroup;
import android.widget.ScrollView;
import android.widget.TextView;
import java.util.List;

/**
 * StarScreen for Android: a phone or tablet as a StarScreen MFD over Wi-Fi. The connect screen finds
 * bridges on the network and pairs with one; the panel screen runs the same panel software as the
 * ESP32 panels, full screen.
 */
public final class MainActivity extends Activity {
    // Colors: light text on dark backgrounds only, so everything stays readable.
    private static final int BG = 0xFF0A0F1C, CARD = 0xFF141D31, FIELD = 0xFF1C2842, TEXT = 0xFFE8EFFC, DIM = 0xFF9FB4D6,
            ACCENT = 0xFF9FB4D6, ACCENT_TEXT = 0xFF0A1630, WARN = 0xFFFFB4A0;

    private static int initedLayout;  // the panel core's layout in this process (fixed once started)

    private SharedPreferences prefs;
    private Discovery discovery;
    private WifiManager.MulticastLock mlock;
    private PanelLoop loop;
    private boolean panelShown;
    private TextView status, panelStatus;
    private LinearLayout foundList;
    private EditText hostField, portField, codeField;
    private RadioGroup layoutGroup;
    private boolean hapticOn;

    @Override protected void onCreate(Bundle b) {
        super.onCreate(b);
        prefs = getSharedPreferences("starscreen", MODE_PRIVATE);
        if (!prefs.contains("device_id")) prefs.edit().putString("device_id", "android-" + WifiHandshake.randomHex(8)).apply();
        getWindow().getDecorView().setBackgroundColor(BG);
        String host = prefs.getString("host", "");
        if (!host.isEmpty() && !prefs.getString("key:" + host, "").isEmpty() && prefs.getBoolean("auto", true)) {
            showPanel(null);
        } else {
            showConnect(null);
        }
    }

    // ---- Connect screen -------------------------------------------------------------------
    private int dp(float v) { return (int) TypedValue.applyDimension(TypedValue.COMPLEX_UNIT_DIP, v, getResources().getDisplayMetrics()); }

    private TextView text(String s, float sp, int color, boolean bold) {
        TextView t = new TextView(this);
        t.setText(s);
        t.setTextSize(TypedValue.COMPLEX_UNIT_SP, sp);
        t.setTextColor(color);
        if (bold) t.setTypeface(Typeface.DEFAULT_BOLD);
        t.setPadding(0, dp(4), 0, dp(4));
        return t;
    }

    private GradientDrawable box(int color, float radius) {
        GradientDrawable g = new GradientDrawable();
        g.setColor(color);
        g.setCornerRadius(dp(radius));
        return g;
    }

    private EditText field(String hint, String value, int type) {
        EditText e = new EditText(this);
        e.setHint(hint);
        e.setText(value);
        e.setInputType(type);
        e.setTextColor(TEXT);
        e.setHintTextColor(DIM);
        e.setBackground(box(FIELD, 8));
        e.setPadding(dp(12), dp(10), dp(12), dp(10));
        e.setSingleLine(true);
        return e;
    }

    private Button button(String s, boolean primary) {
        Button bt = new Button(this);
        bt.setText(s);
        bt.setAllCaps(false);
        bt.setTextColor(primary ? ACCENT_TEXT : TEXT);
        bt.setBackground(box(primary ? ACCENT : FIELD, 8));
        return bt;
    }

    private LinearLayout.LayoutParams gap(int top) {
        LinearLayout.LayoutParams p = new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        p.topMargin = dp(top);
        return p;
    }

    private void showConnect(String message) {
        panelShown = false;
        stopLoop();
        Native.audio(false);
        setRequestedOrientation(ActivityInfo.SCREEN_ORIENTATION_UNSPECIFIED);
        showSystemBars();
        getWindow().clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);

        LinearLayout col = new LinearLayout(this);
        col.setOrientation(LinearLayout.VERTICAL);
        col.setPadding(dp(20), dp(24), dp(20), dp(24));

        LinearLayout head = new LinearLayout(this);
        head.setGravity(Gravity.CENTER_VERTICAL);
        ImageView logo = new ImageView(this);
        logo.setImageResource(R.mipmap.ic_launcher);
        head.addView(logo, new LinearLayout.LayoutParams(dp(56), dp(56)));
        LinearLayout titles = new LinearLayout(this);
        titles.setOrientation(LinearLayout.VERTICAL);
        titles.setPadding(dp(12), 0, 0, 0);
        titles.addView(text("StarScreen", 26, TEXT, true));
        titles.addView(text("Physical Cockpit Displays For Star Citizen", 13, DIM, false));
        head.addView(titles);
        col.addView(head);

        col.addView(text("Use this device as a StarScreen display over Wi-Fi. On your PC, open StarScreen and turn on "
                + "Options > Wi-Fi panels. It shows a 6-digit code for pairing.", 15, TEXT, false), gap(16));

        status = text(message == null ? "" : message, 14, message == null ? DIM : WARN, false);
        col.addView(status, gap(8));

        col.addView(text("Bridges on this network", 16, TEXT, true), gap(16));
        foundList = new LinearLayout(this);
        foundList.setOrientation(LinearLayout.VERTICAL);
        col.addView(foundList);
        TextView searching = text("Looking…", 14, DIM, false);
        foundList.addView(searching);

        col.addView(text("Or type its address", 16, TEXT, true), gap(16));
        LinearLayout addr = new LinearLayout(this);
        hostField = field("192.168.1.20", prefs.getString("host", ""), InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_URI);
        portField = field("2962", String.valueOf(prefs.getInt("port", 2962)), InputType.TYPE_CLASS_NUMBER);
        addr.addView(hostField, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 3));
        LinearLayout.LayoutParams pp = new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1);
        pp.leftMargin = dp(8);
        addr.addView(portField, pp);
        col.addView(addr, gap(4));

        col.addView(text("Pairing code (first time only)", 16, TEXT, true), gap(16));
        codeField = field("6 digits from StarScreen on your PC", "", InputType.TYPE_CLASS_NUMBER);
        col.addView(codeField, gap(4));

        col.addView(text("Show as", 16, TEXT, true), gap(16));
        layoutGroup = new RadioGroup(this);
        RadioButton mfd = new RadioButton(this), side = new RadioButton(this);
        mfd.setText("Multifunction display (landscape)");
        side.setText("Side panel: caution lamps and switches (portrait)");
        for (RadioButton r : new RadioButton[] {mfd, side}) {
            r.setTextColor(TEXT);
            r.setButtonTintList(android.content.res.ColorStateList.valueOf(ACCENT));
            layoutGroup.addView(r);
        }
        mfd.setId(View.generateViewId());
        side.setId(View.generateViewId());
        layoutGroup.check(prefs.getInt("layout", Native.LAYOUT_MFD) == Native.LAYOUT_PANEL ? side.getId() : mfd.getId());
        final int sideId = side.getId();
        col.addView(layoutGroup);

        Button go = button("Connect", true);
        go.setOnClickListener(v -> {
            String h = hostField.getText().toString().trim();
            int port;
            try { port = Integer.parseInt(portField.getText().toString().trim()); } catch (NumberFormatException e) { port = 2962; }
            if (h.isEmpty()) { status.setTextColor(WARN); status.setText("Pick a bridge or type its address."); return; }
            int layout = layoutGroup.getCheckedRadioButtonId() == sideId ? Native.LAYOUT_PANEL : Native.LAYOUT_MFD;
            prefs.edit().putString("host", h).putInt("port", port).putInt("layout", layout).putBoolean("auto", true).apply();
            showPanel(codeField.getText().toString().trim());
        });
        col.addView(go, gap(20));

        TextView notice = text("StarScreen is an unofficial Star Citizen fan project, not affiliated with the Cloud Imperium group "
                + "of companies, and neither endorsed nor supported by Roberts Space Industries or Cloud Imperium Games. "
                + "This app talks only to StarScreen on your own computer, on your local network, and to GitHub when you press Update app. Version " + appVersion()
                + " · github.com/jade-on-mesh/StarScreen", 12, DIM, false);
        col.addView(notice, gap(24));

        ScrollView sv = new ScrollView(this);
        sv.setBackgroundColor(BG);
        sv.addView(col);
        setContentView(sv);
        startDiscovery();
    }

    private String appVersion() {
        try { return getPackageManager().getPackageInfo(getPackageName(), 0).versionName; } catch (Exception e) { return "?"; }
    }

    private void startDiscovery() {
        if (discovery != null) return;
        WifiManager wm = (WifiManager) getApplicationContext().getSystemService(Context.WIFI_SERVICE);
        if (wm != null) {
            mlock = wm.createMulticastLock("starscreen");
            mlock.setReferenceCounted(false);
            mlock.acquire();
        }
        discovery = new Discovery();
        discovery.start(list -> runOnUiThread(() -> showFound(list)));
    }

    private void stopDiscovery() {
        if (discovery != null) discovery.stop();
        discovery = null;
        if (mlock != null) mlock.release();
        mlock = null;
    }

    private void showFound(List<Discovery.Found> list) {
        if (foundList == null || panelShown) return;
        foundList.removeAllViews();
        if (list.isEmpty()) {
            foundList.addView(text("None found yet. Check Wi-Fi panels is on in StarScreen, and that this device is on the same Wi-Fi.", 14, DIM, false));
            return;
        }
        for (Discovery.Found f : list) {
            boolean known = !prefs.getString("key:" + f.host, "").isEmpty();
            Button bt = button(f.name + "  ·  " + f.host + (known ? "  ·  paired" : ""), false);
            bt.setGravity(Gravity.START | Gravity.CENTER_VERTICAL);
            bt.setOnClickListener(v -> {
                hostField.setText(f.host);
                portField.setText(String.valueOf(f.port));
                if (!known) codeField.requestFocus();
            });
            foundList.addView(bt, gap(6));
        }
    }

    // ---- Panel screen ---------------------------------------------------------------------
    private void showPanel(String code) {
        int layout = prefs.getInt("layout", Native.LAYOUT_MFD);
        if (initedLayout != 0 && initedLayout != layout) {
            // The panel software starts once per process: start the app again for the other layout.
            prefs.edit().putBoolean("auto", true).apply();
            startActivity(Intent.makeRestartActivityTask(getComponentName()));
            Runtime.getRuntime().exit(0);
            return;
        }
        stopDiscovery();
        panelShown = true;
        int w = layout == Native.LAYOUT_PANEL ? 320 : 800, h = 480;
        if (initedLayout == 0) {
            Native.init(getFilesDir().getAbsolutePath(), layout, w, h, deviceName() + (layout == Native.LAYOUT_PANEL ? " side panel" : " MFD"));
            initedLayout = layout;
        }
        setRequestedOrientation(layout == Native.LAYOUT_PANEL ? ActivityInfo.SCREEN_ORIENTATION_SENSOR_PORTRAIT : ActivityInfo.SCREEN_ORIENTATION_SENSOR_LANDSCAPE);
        getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        hideSystemBars();

        FrameLayout root = new FrameLayout(this);
        root.setBackgroundColor(Color.BLACK);
        root.addView(new PanelView(this, w, h), new FrameLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT, Gravity.CENTER));
        panelStatus = text("", 13, TEXT, false);
        panelStatus.setBackground(box(0xCC0A0F1C, 6));
        panelStatus.setPadding(dp(10), dp(6), dp(10), dp(6));
        FrameLayout.LayoutParams sp = new FrameLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT, Gravity.BOTTOM | Gravity.CENTER_HORIZONTAL);
        sp.bottomMargin = dp(12);
        root.addView(panelStatus, sp);
        setContentView(root);

        String host = prefs.getString("host", "");
        PanelLoop.Target t = new PanelLoop.Target(host, prefs.getInt("port", 2962), prefs.getString("device_id", "android"), deviceName(),
                prefs.getString("key:" + host, ""), code);
        startLoop(t);
        Native.audio(true);
    }

    private String deviceName() {
        String m = Build.MODEL == null ? "Android" : Build.MODEL;
        return m.length() > 30 ? m.substring(0, 30) : m;
    }

    private void startLoop(PanelLoop.Target t) {
        stopLoop();
        loop = new PanelLoop(t, new PanelLoop.Events() {
            @Override public void status(String s, boolean connected) {
                runOnUiThread(() -> {
                    if (panelStatus == null) return;
                    panelStatus.setText(s);
                    panelStatus.setVisibility(connected ? View.GONE : View.VISIBLE);
                });
            }
            @Override public void paired(String bridge, String key) {
                prefs.edit().putString("key:" + t.host, key).apply();
            }
            @Override public void refused(String why) {
                prefs.edit().remove("key:" + t.host).apply();
                runOnUiThread(() -> showConnect(why));
            }
            @Override public void flags(int f) { runOnUiThread(() -> onFlags(f)); }
        });
        loop.start();
    }

    private void stopLoop() {
        if (loop != null) loop.stopAndWait();
        loop = null;
    }

    private void onFlags(int f) {
        boolean h = (f & Native.FLAG_HAPTIC) != 0;
        if (h && !hapticOn) {
            Vibrator v = (Vibrator) getSystemService(Context.VIBRATOR_SERVICE);
            if (v != null && v.hasVibrator()) v.vibrate(VibrationEffect.createOneShot(40, VibrationEffect.DEFAULT_AMPLITUDE));
        }
        hapticOn = h;
        if ((f & Native.FLAG_BRIGHTNESS) != 0) {
            WindowManager.LayoutParams lp = getWindow().getAttributes();
            lp.screenBrightness = Math.max(0.02f, Native.brightness() / 100f);
            getWindow().setAttributes(lp);
        }
        if ((f & Native.FLAG_UPDATE) != 0) {
            AppUpdate.start(this);
        }
    }

    private void hideSystemBars() {
        if (Build.VERSION.SDK_INT >= 28) {
            WindowManager.LayoutParams lp = getWindow().getAttributes();
            lp.layoutInDisplayCutoutMode = WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES;
            getWindow().setAttributes(lp);
        }
        if (Build.VERSION.SDK_INT >= 30) {
            getWindow().setDecorFitsSystemWindows(false);
            WindowInsetsController c = getWindow().getInsetsController();
            if (c != null) {
                c.hide(WindowInsets.Type.systemBars());
                c.setSystemBarsBehavior(WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE);
            }
        } else {
            getWindow().getDecorView().setSystemUiVisibility(View.SYSTEM_UI_FLAG_FULLSCREEN | View.SYSTEM_UI_FLAG_HIDE_NAVIGATION
                    | View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY | View.SYSTEM_UI_FLAG_LAYOUT_STABLE);
        }
    }

    private void showSystemBars() {
        if (Build.VERSION.SDK_INT >= 30) {
            getWindow().setDecorFitsSystemWindows(true);
            WindowInsetsController c = getWindow().getInsetsController();
            if (c != null) c.show(WindowInsets.Type.systemBars());
        } else {
            getWindow().getDecorView().setSystemUiVisibility(0);
        }
    }

    @Override public void onBackPressed() {
        if (panelShown) {
            prefs.edit().putBoolean("auto", false).apply();
            showConnect(null);
        } else {
            super.onBackPressed();
        }
    }

    @Override protected void onNewIntent(Intent i) {
        super.onNewIntent(i);
        if (AppUpdate.INSTALLED.equals(i.getAction())) AppUpdate.answered(this, i);
    }

    @Override protected void onResume() {
        super.onResume();
        if (panelShown && loop == null) {
            String host = prefs.getString("host", "");
            startLoop(new PanelLoop.Target(host, prefs.getInt("port", 2962), prefs.getString("device_id", "android"), deviceName(),
                    prefs.getString("key:" + host, ""), null));
            Native.audio(true);
            hideSystemBars();
        } else if (!panelShown) {
            startDiscovery();
        }
    }

    @Override protected void onPause() {
        super.onPause();
        // Off screen: disconnect and go quiet; it reconnects when shown again.
        stopLoop();
        Native.audio(false);
        stopDiscovery();
    }
}
