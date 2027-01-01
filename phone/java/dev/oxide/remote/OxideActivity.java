package dev.oxide.remote;

import android.app.NativeActivity;
import android.app.PendingIntent;
import android.content.Intent;
import android.content.pm.ActivityInfo;
import android.content.pm.PackageInstaller;
import android.content.res.Configuration;
import android.graphics.Color;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.provider.Settings;
import android.view.HapticFeedbackConstants;
import android.view.View;
import android.view.Window;
import android.view.WindowInsets;
import android.view.WindowInsetsController;
import android.view.WindowManager;

import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.HttpURLConnection;
import java.net.URL;

/**
 * The app is written in Rust (a NativeActivity); this class only does what has to happen on Android's UI thread or
 * through Java APIs: system bar insets, the system colors (Material You), full screen, haptics, small HTTP requests
 * and installing an update. The Rust side calls these methods through JNI and polls the results.
 */
public class OxideActivity extends NativeActivity {
    // system bars and keyboard, in pixels: top, bottom, left, right, keyboard
    private volatile int[] insets = new int[5];
    // update: 0 idle, 1 downloading, 2 waiting for the user, 3 failed; progress 0..100
    private static volatile int updateState = 0;
    private static volatile int updateProgress = 0;
    private static volatile String updateError = "";

    static void updateFailed(String why) {
        updateError = why;
        updateState = 3;
    }

    static void updateInstalled() {
        updateState = 4;
    }

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        Window w = getWindow();
        // draw behind the system bars; the app keeps its content out of them with the insets
        w.setStatusBarColor(Color.TRANSPARENT);
        w.setNavigationBarColor(Color.TRANSPARENT);
        if (Build.VERSION.SDK_INT >= 29) {
            w.setNavigationBarContrastEnforced(false);
            w.setStatusBarContrastEnforced(false);
        }
        if (Build.VERSION.SDK_INT >= 30) {
            w.setDecorFitsSystemWindows(false);
        } else {
            w.getDecorView().setSystemUiVisibility(View.SYSTEM_UI_FLAG_LAYOUT_STABLE | View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION | View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN);
        }
        if (Build.VERSION.SDK_INT >= 28) {
            w.getAttributes().layoutInDisplayCutoutMode = WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES;
        }
        w.getDecorView().setOnApplyWindowInsetsListener((v, in) -> {
            int[] n = new int[5];
            if (Build.VERSION.SDK_INT >= 30) {
                android.graphics.Insets bars = in.getInsets(WindowInsets.Type.systemBars() | WindowInsets.Type.displayCutout());
                android.graphics.Insets ime = in.getInsets(WindowInsets.Type.ime());
                n[0] = bars.top; n[1] = bars.bottom; n[2] = bars.left; n[3] = bars.right; n[4] = ime.bottom;
            } else {
                n[0] = in.getSystemWindowInsetTop(); n[1] = in.getSystemWindowInsetBottom();
                n[2] = in.getSystemWindowInsetLeft(); n[3] = in.getSystemWindowInsetRight();
            }
            insets = n;
            return v.onApplyWindowInsets(in);
        });
        lightBars(!isDark());
        handleInstallIntent(getIntent());
        // a restored activity gets its old intent again: that link was handled already
        if (state == null) {
            handlePairLink(getIntent());
            handleShare(getIntent());
        }
        if (getSharedPreferences("bridge", MODE_PRIVATE).getBoolean("on", false)) applyBridge();
    }

    @Override
    protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        handleInstallIntent(intent);
        handlePairLink(intent);
        handleShare(intent);
    }

    /**
     * The app is closed (swiped away, or finished). NativeActivity.onDestroy waits on the UI thread until the Rust thread
     * has ended, but its event loop (winit) does not end on this event: Android then reported "Oxide Remote isn't
     * responding" and killed the app, each time it was closed. An event loop can also be started only once per process. So
     * this process ends here, and the next start gets a new one. The watch connection has its own process (BridgeService,
     * see the manifest) and goes on.
     */
    @Override
    protected void onDestroy() {
        // Android makes the window anew for a change the manifest cannot name (the colors of a new wallpaper): the user did not
        // close the app, so it comes back at once
        if (isChangingConfigurations()) {
            try {
                startActivity(new Intent(this, RestartActivity.class).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK).putExtra("pid", android.os.Process.myPid()));
            } catch (Exception e) {
                android.util.Log.w("oxide-remote", "restart: " + e);
            }
        }
        android.os.Process.killProcess(android.os.Process.myPid());
        super.onDestroy();
    }

    // ------------------------------------------------------------------ pairing links (the QR code on the PC)

    private String pairLink = "";

    private synchronized void handlePairLink(Intent intent) {
        if (intent != null && "dev.oxide.remote.MUSIC".equals(intent.getAction())) openMusic = true;
        if (intent == null || !Intent.ACTION_VIEW.equals(intent.getAction())) return;
        String d = intent.getDataString();
        if (d != null && d.startsWith("oxide-pair:") && d.length() < 512) pairLink = d;
    }

    /** The pairing link the app was opened with, once ("" = none). */
    public synchronized String takePairLink() {
        String l = pairLink;
        pairLink = "";
        return l;
    }

    // ------------------------------------------------------------------ shared by another app (files, photos, text)

    /** What was shared, as JSON for Rust (share.rs); "wait" while the names are looked up. */
    private String share = "";

    private synchronized void setShare(String s) {
        share = s;
    }

    private void handleShare(Intent intent) {
        if (intent == null) return;
        String act = intent.getAction();
        if (!Intent.ACTION_SEND.equals(act) && !Intent.ACTION_SEND_MULTIPLE.equals(act)) return;
        java.util.ArrayList<Uri> uris = new java.util.ArrayList<>();
        String text = "";
        try {
            if (Intent.ACTION_SEND_MULTIPLE.equals(act)) {
                java.util.ArrayList<Uri> l = intent.getParcelableArrayListExtra(Intent.EXTRA_STREAM);
                if (l != null) uris.addAll(l);
            } else {
                Uri u = intent.getParcelableExtra(Intent.EXTRA_STREAM);
                if (u != null) uris.add(u);
            }
            CharSequence t = intent.getCharSequenceExtra(Intent.EXTRA_TEXT);
            if (t != null) text = t.toString();
        } catch (Exception e) {
            // an intent made to break this
            uris.clear();
        }
        final String shared = text;
        setShare("wait");
        // asking the other app for names can take a while (a cloud drive)
        new Thread(() -> {
            String out = "{}";
            try {
                org.json.JSONArray files = new org.json.JSONArray();
                for (Uri u : uris) {
                    // only what another app offers; never a path, that could be one of this app's own files
                    if (u == null || !"content".equals(u.getScheme())) continue;
                    files.put(describe(u));
                }
                org.json.JSONObject o = new org.json.JSONObject().put("files", files);
                if (uris.isEmpty()) o.put("text", shared);
                out = o.toString();
            } catch (Throwable ignored) {
            }
            setShare(out);
        }, "oxide-share").start();
    }

    private org.json.JSONObject describe(Uri u) throws org.json.JSONException {
        String name = null;
        long size = 0;
        String[] want = {android.provider.OpenableColumns.DISPLAY_NAME, android.provider.OpenableColumns.SIZE};
        try (android.database.Cursor c = getContentResolver().query(u, want, null, null, null)) {
            if (c != null && c.moveToFirst()) {
                int n = c.getColumnIndex(want[0]), s = c.getColumnIndex(want[1]);
                if (n >= 0 && !c.isNull(n)) name = c.getString(n);
                if (s >= 0 && !c.isNull(s)) size = Math.max(0, c.getLong(s));
            }
        } catch (Exception ignored) {
        }
        if (name == null || name.isEmpty()) {
            name = "file";
            try {
                String ext = android.webkit.MimeTypeMap.getSingleton().getExtensionFromMimeType(getContentResolver().getType(u));
                if (ext != null) name += "." + ext;
            } catch (Exception ignored) {
            }
        }
        return new org.json.JSONObject().put("name", name).put("uri", u.toString()).put("size", size);
    }

    /** What was shared, once ("" = nothing; "wait" = ask again). */
    public synchronized String takeShare() {
        String s = share;
        if (!s.equals("wait")) share = "";
        return s;
    }

    /** Open a shared file: "fd\nsize" (no size when it is not certain), or "!why not". Rust closes the fd. */
    public String openShared(String uri, long unused) {
        try (android.os.ParcelFileDescriptor p = getContentResolver().openFileDescriptor(Uri.parse(uri), "r")) {
            if (p == null) return "!the app that shared it does not give it any more";
            long size = p.getStatSize();
            return p.detachFd() + "\n" + (size >= 0 ? String.valueOf(size) : "");
        } catch (Exception e) {
            return "!the app that shared it does not give it any more";
        }
    }

    // ------------------------------------------------------------------ files from the PC, into Downloads

    /** Begin a file in Downloads: "fd\nuri", or "!why not". It is not shown before saveEnd. */
    public String saveBegin(String name, long size) {
        if (Build.VERSION.SDK_INT < 29) return "!This phone needs Android 10 or newer for files from the PC.";
        Uri uri = null;
        try {
            long free = new android.os.StatFs(android.os.Environment.getExternalStorageDirectory().getPath()).getAvailableBytes();
            if (free < Math.max(size, 0) + 100L * 1024 * 1024) return "!Not enough space on the phone.";
            int dot = name.lastIndexOf('.');
            String type = dot < 0 ? null : android.webkit.MimeTypeMap.getSingleton().getMimeTypeFromExtension(name.substring(dot + 1).toLowerCase(java.util.Locale.ROOT));
            android.content.ContentValues v = new android.content.ContentValues();
            v.put(android.provider.MediaStore.MediaColumns.DISPLAY_NAME, name);
            v.put(android.provider.MediaStore.MediaColumns.MIME_TYPE, type == null ? "application/octet-stream" : type);
            v.put(android.provider.MediaStore.MediaColumns.IS_PENDING, 1);
            uri = getContentResolver().insert(android.provider.MediaStore.Downloads.EXTERNAL_CONTENT_URI, v);
            if (uri == null) return "!Android did not make the file.";
            try (android.os.ParcelFileDescriptor p = getContentResolver().openFileDescriptor(uri, "w")) {
                return p.detachFd() + "\n" + uri;
            }
        } catch (Exception e) {
            if (uri != null) saveEnd(uri.toString(), false);
            return "!Android did not make the file (" + e.getMessage() + ").";
        }
    }

    /** Show the finished file (its name; "" when that failed), or throw it away. */
    public String saveEnd(String uri, boolean keep) {
        Uri u = Uri.parse(uri);
        try {
            if (keep) {
                android.content.ContentValues v = new android.content.ContentValues();
                v.put(android.provider.MediaStore.MediaColumns.IS_PENDING, 0);
                getContentResolver().update(u, v, null, null);
                try (android.database.Cursor c = getContentResolver().query(u, new String[] {android.provider.MediaStore.MediaColumns.DISPLAY_NAME}, null, null, null)) {
                    if (c != null && c.moveToFirst()) return c.getString(0);
                }
                return "";
            }
        } catch (Exception ignored) {
        }
        try {
            getContentResolver().delete(u, null, null);
        } catch (Exception ignored) {
        }
        return "";
    }

    /** Back on the first screen: to the home screen, the app stays ready in the background. */
    public void toBackground() {
        runOnUiThread(() -> moveTaskToBack(true));
    }

    // ------------------------------------------------------------------ for Rust

    public int[] getInsets() {
        return insets;
    }

    /** The phone's name as the user set it, else its model. */
    public String deviceName() {
        String n = null;
        try {
            n = Settings.Global.getString(getContentResolver(), Settings.Global.DEVICE_NAME);
        } catch (Exception ignored) {
        }
        if (n == null || n.isEmpty()) n = Build.MODEL;
        return n == null ? "" : n;
    }

    /** May this app switch wireless debugging on? (granted once from the PC: oxide-ctl phone setup) */
    public boolean canShowOnPc() {
        return checkSelfPermission("android.permission.WRITE_SECURE_SETTINGS") == android.content.pm.PackageManager.PERMISSION_GRANTED;
    }

    /** Wireless debugging on or off: with it on, the PC can show this phone's screen (scrcpy) over Wi-Fi. */
    public boolean setShowOnPc(boolean on) {
        try {
            Settings.Global.putInt(getContentResolver(), "adb_wifi_enabled", on ? 1 : 0);
            return true;
        } catch (Exception e) {
            return false;
        }
    }

    public boolean isDark() {
        return (getResources().getConfiguration().uiMode & Configuration.UI_MODE_NIGHT_MASK) == Configuration.UI_MODE_NIGHT_YES;
    }

    /** Material You colors (Android 12+): accent1 tones 100 200 500 600 800, neutral1 10 50 100 800 900, accent2 100 700. Empty before 12. */
    public int[] systemColors() {
        if (Build.VERSION.SDK_INT < 31) return new int[0];
        int[] ids = {
            android.R.color.system_accent1_100, android.R.color.system_accent1_200, android.R.color.system_accent1_500,
            android.R.color.system_accent1_600, android.R.color.system_accent1_800,
            android.R.color.system_neutral1_10, android.R.color.system_neutral1_50, android.R.color.system_neutral1_100,
            android.R.color.system_neutral1_800, android.R.color.system_neutral1_900,
            android.R.color.system_accent2_100, android.R.color.system_accent2_700,
            android.R.color.system_neutral2_200, android.R.color.system_neutral2_700,
        };
        int[] out = new int[ids.length];
        for (int i = 0; i < ids.length; i++) out[i] = getResources().getColor(ids[i], getTheme());
        return out;
    }

    /** Dark icons on light bars (and the other way round). */
    public void lightBars(boolean light) {
        runOnUiThread(() -> {
            if (Build.VERSION.SDK_INT >= 30) {
                WindowInsetsController c = getWindow().getInsetsController();
                if (c == null) return;
                int mask = WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS | WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS;
                c.setSystemBarsAppearance(light ? mask : 0, mask);
            } else {
                View d = getWindow().getDecorView();
                int f = d.getSystemUiVisibility();
                f = light ? (f | View.SYSTEM_UI_FLAG_LIGHT_STATUS_BAR | View.SYSTEM_UI_FLAG_LIGHT_NAVIGATION_BAR)
                          : (f & ~View.SYSTEM_UI_FLAG_LIGHT_STATUS_BAR & ~View.SYSTEM_UI_FLAG_LIGHT_NAVIGATION_BAR);
                d.setSystemUiVisibility(f);
            }
        });
    }

    /** Full screen: no system bars (a swipe from the edge shows them for a moment), landscape, screen stays on. */
    public void setFullscreen(boolean on) {
        runOnUiThread(() -> {
            Window w = getWindow();
            if (Build.VERSION.SDK_INT >= 30) {
                WindowInsetsController c = w.getInsetsController();
                if (c != null) {
                    if (on) {
                        c.setSystemBarsBehavior(WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE);
                        c.hide(WindowInsets.Type.systemBars());
                    } else {
                        c.show(WindowInsets.Type.systemBars());
                    }
                }
            } else {
                w.getDecorView().setSystemUiVisibility(on
                    ? (View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY | View.SYSTEM_UI_FLAG_FULLSCREEN | View.SYSTEM_UI_FLAG_HIDE_NAVIGATION
                       | View.SYSTEM_UI_FLAG_LAYOUT_STABLE | View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION | View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN)
                    : (View.SYSTEM_UI_FLAG_LAYOUT_STABLE | View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION | View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN));
            }
            setRequestedOrientation(on ? ActivityInfo.SCREEN_ORIENTATION_SENSOR_LANDSCAPE : ActivityInfo.SCREEN_ORIENTATION_UNSPECIFIED);
        });
    }

    public void keepScreenOn(boolean on) {
        runOnUiThread(() -> {
            if (on) getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
            else getWindow().clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        });
    }

    public void haptic(int kind) {
        runOnUiThread(() -> {
            // 0 tap, 1 long press, 2 confirm
            int c = HapticFeedbackConstants.VIRTUAL_KEY;
            if (kind == 1) c = HapticFeedbackConstants.LONG_PRESS;
            if (kind == 2 && Build.VERSION.SDK_INT >= 30) c = HapticFeedbackConstants.CONFIRM;
            getWindow().getDecorView().performHapticFeedback(c);
        });
    }

    public void openUrl(String url) {
        runOnUiThread(() -> {
            try {
                startActivity(new Intent(Intent.ACTION_VIEW, Uri.parse(url)).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
            } catch (Exception ignored) {
            }
        });
    }

    /** A small GET (blocking; call it from a background thread). Empty on any error. */
    public String httpGet(String url) {
        try {
            HttpURLConnection c = (HttpURLConnection) new URL(url).openConnection();
            c.setConnectTimeout(8000);
            c.setReadTimeout(10000);
            c.setRequestProperty("User-Agent", "OxideRemote");
            c.setRequestProperty("Accept", "application/json");
            if (c.getResponseCode() / 100 != 2) return "";
            try (InputStream in = c.getInputStream()) {
                ByteArrayOutputStream out = new ByteArrayOutputStream();
                byte[] b = new byte[16384];
                int n;
                while ((n = in.read(b)) > 0 && out.size() < 4 * 1024 * 1024) out.write(b, 0, n);
                return out.toString("UTF-8");
            }
        } catch (Exception e) {
            return "";
        }
    }

    // ------------------------------------------------------------------ music (MusicService, in a process of its own)

    private android.os.Messenger music;
    private boolean musicBound;
    private final java.util.ArrayList<String> musicWaiting = new java.util.ArrayList<>();
    private final StringBuilder musicEvents = new StringBuilder();
    private final StringBuilder musicPart = new StringBuilder();
    private volatile boolean openMusic;
    private final android.os.Messenger musicInbox = new android.os.Messenger(new android.os.Handler(android.os.Looper.getMainLooper(), m -> {
        if (m.what == MusicService.EVENT) {
            if (m.arg1 == 0) musicPart.setLength(0);
            musicPart.append(m.getData().getString("j", ""));
            if (m.arg1 == m.arg2 - 1) synchronized (musicEvents) {
                // nobody looks (the app is in the background): only what came last matters
                if (musicEvents.length() > 4_000_000) musicEvents.setLength(0);
                musicEvents.append(musicPart).append('\n');
            }
        }
        return true;
    }));

    private final android.content.ServiceConnection musicLink = new android.content.ServiceConnection() {
        @Override
        public void onServiceConnected(android.content.ComponentName n, android.os.IBinder b) {
            music = new android.os.Messenger(b);
            android.os.Message hello = android.os.Message.obtain(null, MusicService.HELLO);
            hello.replyTo = musicInbox;
            try {
                music.send(hello);
            } catch (android.os.RemoteException e) {
                music = null;
                return;
            }
            java.util.ArrayList<String> w = new java.util.ArrayList<>(musicWaiting);
            musicWaiting.clear();
            for (String s : w) musicSendNow(s);
        }

        @Override
        public void onServiceDisconnected(android.content.ComponentName n) {
            music = null;
        }
    };

    private void musicSendNow(String json) {
        if (!musicBound) {
            try {
                musicBound = bindService(new Intent(this, MusicService.class), musicLink, BIND_AUTO_CREATE);
            } catch (Exception e) {
                android.util.Log.w("oxide-remote", "music: " + e);
            }
        }
        if (music == null) {
            if (musicWaiting.size() < 50) musicWaiting.add(json);
            return;
        }
        android.os.Message m = android.os.Message.obtain(null, MusicService.CMD);
        Bundle d = new Bundle();
        d.putString("j", json);
        m.setData(d);
        try {
            music.send(m);
        } catch (android.os.RemoteException e) {
            music = null;
        }
    }

    /** A command for the music player (JSON, see MusicService.command); the first one starts it. */
    public void musicSend(String json) {
        runOnUiThread(() -> musicSendNow(json));
    }

    /** What the player said since the last call: one JSON text per line. */
    public String musicPoll() {
        synchronized (musicEvents) {
            if (musicEvents.length() == 0) return "";
            String s = musicEvents.toString();
            musicEvents.setLength(0);
            return s;
        }
    }

    public void musicLogin(boolean consent) {
        runOnUiThread(() -> {
            askNotifications();
            startActivity(new Intent(this, MusicLoginActivity.class).putExtra("consent", consent));
        });
    }

    private void askNotifications() {
        if (Build.VERSION.SDK_INT >= 33 && checkSelfPermission("android.permission.POST_NOTIFICATIONS") != android.content.pm.PackageManager.PERMISSION_GRANTED) {
            requestPermissions(new String[] { "android.permission.POST_NOTIFICATIONS" }, 41);
        }
    }

    /** Asked once, when music starts: without it there are no controls on the lock screen. */
    public void musicPermission() {
        runOnUiThread(this::askNotifications);
    }

    public int hour() {
        return java.util.Calendar.getInstance().get(java.util.Calendar.HOUR_OF_DAY);
    }

    /** The app was opened from the music notification, once. */
    public boolean takeOpenMusic() {
        boolean o = openMusic;
        openMusic = false;
        return o;
    }

    /** A cover (Google's picture servers only), for Rust. */
    public byte[] fetchPicture(String url) {
        byte[] b = MusicService.fetch(url);
        return b == null ? new byte[0] : b;
    }

    public int[] updateStatus() {
        return new int[] { updateState, updateProgress };
    }

    public String updateError() {
        return updateError;
    }

    /** Download the APK at `url` and hand it to the system installer (it asks the user to confirm). */
    public void installUpdate(String url) {
        if (updateState == 1) return;
        if (Build.VERSION.SDK_INT >= 26 && !getPackageManager().canRequestPackageInstalls()) {
            // the user allows this app to install updates once, then presses Update again
            runOnUiThread(() -> {
                try {
                    startActivity(new Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES, Uri.parse("package:" + getPackageName())));
                } catch (Exception ignored) {
                }
            });
            updateError = "Allow Oxide Remote to install updates, then press Update again.";
            updateState = 3;
            return;
        }
        updateState = 1;
        updateProgress = 0;
        updateError = "";
        new Thread(() -> {
            try {
                File apk = new File(getCacheDir(), "update.apk");
                HttpURLConnection c = (HttpURLConnection) new URL(url).openConnection();
                c.setInstanceFollowRedirects(true);
                c.setConnectTimeout(10000);
                c.setReadTimeout(20000);
                c.setRequestProperty("User-Agent", "OxideRemote");
                long total = c.getContentLengthLong();
                try (InputStream in = c.getInputStream(); OutputStream out = new FileOutputStream(apk)) {
                    byte[] b = new byte[65536];
                    long got = 0;
                    int n;
                    while ((n = in.read(b)) > 0) {
                        out.write(b, 0, n);
                        got += n;
                        if (total > 0) updateProgress = (int) (got * 100 / total);
                    }
                }
                PackageInstaller pi = getPackageManager().getPackageInstaller();
                PackageInstaller.SessionParams p = new PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL);
                p.setAppPackageName(getPackageName());
                if (Build.VERSION.SDK_INT >= 31) p.setRequireUserAction(PackageInstaller.SessionParams.USER_ACTION_NOT_REQUIRED);
                int id = pi.createSession(p);
                try (PackageInstaller.Session s = pi.openSession(id)) {
                    try (OutputStream out = s.openWrite("base.apk", 0, apk.length()); InputStream in = new FileInputStream(apk)) {
                        byte[] b = new byte[65536];
                        int n;
                        while ((n = in.read(b)) > 0) out.write(b, 0, n);
                        s.fsync(out);
                    }
                    Intent back = new Intent(this, InstallReceiver.class).setPackage(getPackageName());
                    int flags = PendingIntent.FLAG_UPDATE_CURRENT | (Build.VERSION.SDK_INT >= 31 ? PendingIntent.FLAG_MUTABLE : 0);
                    PendingIntent pend = PendingIntent.getBroadcast(this, 7, back, flags);
                    s.commit(pend.getIntentSender());
                }
                updateState = 2; // handed to Android; the installer answers through InstallReceiver
            } catch (Exception e) {
                updateError = String.valueOf(e.getMessage());
                updateState = 3;
            }
        }).start();
    }

    /**
     * The watch connection: 0 off, 1 on, 2 waiting for the Bluetooth permission (the system asks), 3 no Bluetooth.
     * With `enable` null-less: call watchBridge(true/false) to switch, watchBridgeState() to look.
     */
    public int watchBridge(boolean enable) {
        android.content.SharedPreferences p = getSharedPreferences("bridge", MODE_PRIVATE);
        p.edit().putBoolean("on", enable).apply();
        return applyBridge();
    }

    public int watchBridgeState() {
        boolean on = getSharedPreferences("bridge", MODE_PRIVATE).getBoolean("on", false);
        if (!on) return 0;
        if (android.bluetooth.BluetoothAdapter.getDefaultAdapter() == null) return 3;
        if (Build.VERSION.SDK_INT >= 31 && checkSelfPermission("android.permission.BLUETOOTH_CONNECT") != android.content.pm.PackageManager.PERMISSION_GRANTED) return 2;
        return 1;
    }

    private int applyBridge() {
        boolean on = getSharedPreferences("bridge", MODE_PRIVATE).getBoolean("on", false);
        Intent svc = new Intent(this, BridgeService.class);
        if (!on) {
            stopService(svc);
            return 0;
        }
        if (android.bluetooth.BluetoothAdapter.getDefaultAdapter() == null) return 3;
        java.util.ArrayList<String> need = new java.util.ArrayList<>();
        if (Build.VERSION.SDK_INT >= 31 && checkSelfPermission("android.permission.BLUETOOTH_CONNECT") != android.content.pm.PackageManager.PERMISSION_GRANTED) need.add("android.permission.BLUETOOTH_CONNECT");
        if (Build.VERSION.SDK_INT >= 33 && checkSelfPermission("android.permission.POST_NOTIFICATIONS") != android.content.pm.PackageManager.PERMISSION_GRANTED) need.add("android.permission.POST_NOTIFICATIONS");
        if (!need.isEmpty()) {
            final String[] perms = need.toArray(new String[0]);
            runOnUiThread(() -> requestPermissions(perms, 77));
        }
        if (need.contains("android.permission.BLUETOOTH_CONNECT")) return 2;
        try {
            if (Build.VERSION.SDK_INT >= 26) startForegroundService(svc);
            else startService(svc);
        } catch (Exception e) {
            return 2;
        }
        return 1;
    }

    @Override
    public void onRequestPermissionsResult(int code, String[] perms, int[] results) {
        super.onRequestPermissionsResult(code, perms, results);
        if (code == 77) applyBridge();
    }

    // ------------------------------------------------------------------ clipboard (sync with the PCs)

    /** ClipDescription.EXTRA_IS_SENSITIVE (API 33), as text so older SDKs compile it. */
    private static final String EXTRA_IS_SENSITIVE = "android.content.extra.IS_SENSITIVE";

    /**
     * The text on the clipboard ("" when empty, when Android does not let a background app look, or when a password
     * manager marked it as sensitive: that never goes to a PC).
     */
    public String clipboardText() {
        try {
            android.content.ClipboardManager cm = (android.content.ClipboardManager) getSystemService(CLIPBOARD_SERVICE);
            android.content.ClipData d = cm == null ? null : cm.getPrimaryClip();
            if (d == null || d.getItemCount() == 0) return "";
            android.content.ClipDescription desc = d.getDescription();
            if (desc != null && android.os.Build.VERSION.SDK_INT >= 24) {
                android.os.PersistableBundle extras = desc.getExtras();
                if (extras != null && extras.getBoolean(EXTRA_IS_SENSITIVE, false)) return "";
            }
            CharSequence t = d.getItemAt(0).coerceToText(this);
            return t == null ? "" : t.toString();
        } catch (Throwable e) {
            return "";
        }
    }

    public void setClipboardText(String text) {
        runOnUiThread(() -> {
            try {
                android.content.ClipboardManager cm = (android.content.ClipboardManager) getSystemService(CLIPBOARD_SERVICE);
                if (cm == null) return;
                android.content.ClipData clip = android.content.ClipData.newPlainText("Oxide", text);
                // text from the PC can be a password: keep it out of the clipboard preview and history
                if (android.os.Build.VERSION.SDK_INT >= 24) {
                    android.os.PersistableBundle extras = new android.os.PersistableBundle();
                    extras.putBoolean(EXTRA_IS_SENSITIVE, true);
                    clip.getDescription().setExtras(extras);
                }
                cm.setPrimaryClip(clip);
            } catch (Throwable ignored) {
            }
        });
    }

    // ------------------------------------------------------------------ identity check (unlock the PC)

    private volatile int authState = 0; // 0 idle, 1 asking, 2 passed, 3 failed or cancelled

    /** Ask for the fingerprint, face, PIN or pattern of this phone. The answer comes through authResult(). */
    public void authenticate(String title, String text) {
        if (authState == 1) return;
        authState = 1;
        runOnUiThread(() -> {
            try {
                if (Build.VERSION.SDK_INT >= 29) {
                    android.hardware.biometrics.BiometricPrompt.Builder b = new android.hardware.biometrics.BiometricPrompt.Builder(this)
                            .setTitle(title).setDescription(text);
                    if (Build.VERSION.SDK_INT >= 30) {
                        b.setAllowedAuthenticators(android.hardware.biometrics.BiometricManager.Authenticators.BIOMETRIC_STRONG
                                | android.hardware.biometrics.BiometricManager.Authenticators.DEVICE_CREDENTIAL);
                    } else {
                        b.setDeviceCredentialAllowed(true);
                    }
                    android.os.CancellationSignal cancel = new android.os.CancellationSignal();
                    b.build().authenticate(cancel, getMainExecutor(), new android.hardware.biometrics.BiometricPrompt.AuthenticationCallback() {
                        @Override
                        public void onAuthenticationSucceeded(android.hardware.biometrics.BiometricPrompt.AuthenticationResult r) {
                            authState = 2;
                        }

                        @Override
                        public void onAuthenticationError(int code, CharSequence msg) {
                            authState = 3;
                        }
                    });
                } else {
                    // older Android: the screen-lock check
                    android.app.KeyguardManager km = (android.app.KeyguardManager) getSystemService(KEYGUARD_SERVICE);
                    Intent i = km == null ? null : km.createConfirmDeviceCredentialIntent(title, text);
                    if (i == null) authState = 3;
                    else startActivityForResult(i, 78);
                }
            } catch (Throwable t) {
                authState = 3;
            }
        });
    }

    /** 0 nothing new, 1 still asking, 2 passed (reported once), 3 failed or cancelled (reported once). */
    public int authResult() {
        int s = authState;
        if (s >= 2) authState = 0;
        return s;
    }

    @Override
    protected void onActivityResult(int code, int result, Intent data) {
        super.onActivityResult(code, result, data);
        if (code == 78) authState = result == RESULT_OK ? 2 : 3;
    }

    private void handleInstallIntent(Intent intent) {
        if (intent == null || !"dev.oxide.remote.INSTALL".equals(intent.getAction())) return;
        int status = intent.getIntExtra(PackageInstaller.EXTRA_STATUS, -999);
        if (status == PackageInstaller.STATUS_PENDING_USER_ACTION) {
            Intent confirm = intent.getParcelableExtra(Intent.EXTRA_INTENT);
            if (confirm != null) startActivity(confirm.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
        } else if (status != PackageInstaller.STATUS_SUCCESS && status != -999) {
            String m = intent.getStringExtra(PackageInstaller.EXTRA_STATUS_MESSAGE);
            updateError = m == null ? "The update was not installed." : m;
            updateState = 3;
        }
    }
}
