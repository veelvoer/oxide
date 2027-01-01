package dev.oxide.remote;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.Service;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.content.SharedPreferences;
import android.content.pm.ServiceInfo;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.graphics.drawable.Icon;
import android.media.AudioManager;
import android.media.MediaMetadata;
import android.media.session.MediaSession;
import android.media.session.PlaybackState;
import android.os.Build;
import android.os.Bundle;
import android.os.Handler;
import android.os.IBinder;
import android.os.Looper;
import android.os.Message;
import android.os.Messenger;
import android.os.PowerManager;
import android.view.View;
import android.webkit.CookieManager;
import android.webkit.JavascriptInterface;
import android.webkit.RenderProcessGoneDetail;
import android.webkit.WebResourceError;
import android.webkit.WebResourceRequest;
import android.webkit.WebSettings;
import android.webkit.WebView;
import android.webkit.WebViewClient;

import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

import java.io.ByteArrayOutputStream;
import java.io.InputStream;
import java.net.HttpURLConnection;
import java.net.URL;
import java.util.ArrayList;
import java.util.Collections;
import java.util.List;

/**
 * Music on the phone, without a PC. YouTube Music's own web page plays in a WebView that is never shown, signed in with the user's
 * account (MusicLoginActivity); res/raw/music_page.js drives its player. The queue, shuffle, repeat, the sleep timer, the
 * notification and the lock screen controls are here. It runs in a process of its own (":music" in the manifest), because the app's
 * process ends when the app is closed and the music must go on.
 *
 * The app talks to it with messages (bind): CMD with a JSON command, and gets EVENT with a JSON text back.
 */
public class MusicService extends Service {
    static final int HELLO = 1, CMD = 2, EVENT = 3, BYE = 4;
    static final String CHANNEL = "music";
    static final int NOTE = 7;
    static final String PAGE = "https://music.youtube.com/";

    private final Handler ui = new Handler(Looper.getMainLooper());
    private final Messenger inbox = new Messenger(new Handler(Looper.getMainLooper(), this::message));
    private final List<Messenger> clients = new ArrayList<>();
    /** commands for the page from before it was ready */
    private final List<String> waiting = new ArrayList<>();

    private WebView web;
    private boolean pageReady;
    private String page = "loading";
    private boolean login;
    private String error = "";

    /** what plays, in the order it plays; `base`: in the order of the list it came from */
    private final List<JSONObject> queue = new ArrayList<>();
    private final List<JSONObject> base = new ArrayList<>();
    private int index = -1;
    private boolean shuffle;
    /** 0 off, 1 all, 2 one */
    private int repeat;
    /** songs like the last one go on when the queue ends */
    private boolean endless = true;
    /** the user wants it to play (the page may still be loading, or an ad plays) */
    private boolean wanted;
    private boolean playing, buffering, ad, skip, there;
    private double pos, dur;
    private long posAt;
    private long sleepAt;
    private boolean sleepAfterSong;
    private int badInARow;
    private long revision;

    private MediaSession session;
    private PowerManager.WakeLock wake;
    private Bitmap art;
    private String artFor = "";
    private boolean foreground;
    private SharedPreferences prefs;

    @Override
    public void onCreate() {
        super.onCreate();
        prefs = getSharedPreferences("music", MODE_PRIVATE);
        NotificationManager nm = getSystemService(NotificationManager.class);
        NotificationChannel ch = new NotificationChannel(CHANNEL, "Music", NotificationManager.IMPORTANCE_LOW);
        ch.setShowBadge(false);
        nm.createNotificationChannel(ch);
        wake = getSystemService(PowerManager.class).newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "oxide:music");
        wake.setReferenceCounted(false);
        session = new MediaSession(this, "Oxide");
        session.setCallback(new MediaSession.Callback() {
            @Override public void onPlay() { resume(); }
            @Override public void onPause() { pause(); }
            @Override public void onSkipToNext() { next(true); }
            @Override public void onSkipToPrevious() { prev(); }
            @Override public void onSeekTo(long ms) { seek(ms / 1000.0); }
            @Override public void onStop() { stop(); }
            @Override public void onCustomAction(String a, Bundle b) { if ("like".equals(a)) like(current(), !liked()); }
        });
        IntentFilter f = new IntentFilter(AudioManager.ACTION_AUDIO_BECOMING_NOISY);
        registerReceiver(unplugged, f);
        IntentFilter in = new IntentFilter("dev.oxide.remote.MUSIC_LOGIN");
        if (Build.VERSION.SDK_INT >= 33) registerReceiver(signedIn, in, Context.RECEIVER_NOT_EXPORTED);
        else registerReceiver(signedIn, in);
        load();
        startWeb();
        ui.postDelayed(this::everySecond, 1000);
    }

    private final BroadcastReceiver unplugged = new BroadcastReceiver() {
        @Override
        public void onReceive(Context c, Intent i) {
            // the headphones were pulled out: do not go on over the speaker
            pause();
        }
    };

    private final BroadcastReceiver signedIn = new BroadcastReceiver() {
        @Override
        public void onReceive(Context c, Intent i) {
            command("{\"do\":\"reload\"}");
        }
    };

    // ------------------------------------------------------------------ the page

    private void startWeb() {
        pageReady = false;
        page = "loading";
        web = new WebView(this);
        WebSettings s = web.getSettings();
        s.setJavaScriptEnabled(true);
        s.setDomStorageEnabled(true);
        s.setMediaPlaybackRequiresUserGesture(false);
        s.setUserAgentString(agent(s.getUserAgentString()));
        s.setAllowFileAccess(false);
        s.setAllowContentAccess(false);
        CookieManager.getInstance().setAcceptCookie(true);
        web.addJavascriptInterface(new Bridge(), "OxideMusic");
        web.setWebViewClient(new WebViewClient() {
            @Override
            public boolean shouldOverrideUrlLoading(WebView v, WebResourceRequest r) {
                // it stays on YouTube and Google
                return !ours(r.getUrl().getHost()) && !r.getUrl().toString().startsWith(home);
            }

            @Override
            public void onPageFinished(WebView v, String url) {
                String host = android.net.Uri.parse(url).getHost();
                if (host == null) return;
                if (host.startsWith("consent.")) {
                    page = "consent";
                    state();
                    return;
                }
                android.util.Log.i("oxide-music", "loaded " + host);
                if (host.equals("music.youtube.com") || url.startsWith(home) && !PAGE.equals(home)) v.evaluateJavascript(script(), null);
            }

            @Override
            public void onReceivedError(WebView v, WebResourceRequest r, WebResourceError e) {
                if (!r.isForMainFrame()) return;
                page = "offline";
                state();
                ui.postDelayed(MusicService.this::reload, 8000);
            }

            @Override
            public boolean onRenderProcessGone(WebView v, RenderProcessGoneDetail d) {
                // the page's process ended (low memory): a new one, and the song goes on where it was
                destroyWeb();
                startWeb();
                if (wanted) start(pos);
                return true;
            }
        });
        // it is never on the screen, but the page wants to know how big it is
        web.measure(View.MeasureSpec.makeMeasureSpec(1000, View.MeasureSpec.EXACTLY), View.MeasureSpec.makeMeasureSpec(700, View.MeasureSpec.EXACTLY));
        web.layout(0, 0, 1000, 700);
        web.loadUrl(home);
    }

    /** The page with the player; another one only in a test build (scripts/emulator-test.sh). */
    private String home = PAGE;

    /** The desktop site: the one for phones wants to open the YouTube Music app. */
    static String agent(String own) {
        java.util.regex.Matcher m = java.util.regex.Pattern.compile("Chrome/(\\d+)").matcher(own == null ? "" : own);
        return "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/" + (m.find() ? m.group(1) : "140") + ".0.0.0 Safari/537.36";
    }

    static boolean ours(String host) {
        if (host == null) return false;
        return host.equals("youtube.com") || host.endsWith(".youtube.com") || host.equals("google.com") || host.endsWith(".google.com") || host.matches("accounts\\.google\\.[a-z.]{2,6}") || host.matches("consent\\.google\\.[a-z.]{2,6}");
    }

    private String script() {
        try (InputStream in = getResources().openRawResource(R.raw("music_page", this))) {
            ByteArrayOutputStream o = new ByteArrayOutputStream();
            byte[] b = new byte[16384];
            int n;
            while ((n = in.read(b)) > 0) o.write(b, 0, n);
            return o.toString("UTF-8");
        } catch (Exception e) {
            return "";
        }
    }

    /** There is no generated R class in this build. */
    static final class R {
        static int raw(String name, Context c) {
            return c.getResources().getIdentifier(name, "raw", c.getPackageName());
        }
    }

    private void reload() {
        if (web == null || pageReady && "ready".equals(page)) return;
        web.loadUrl(home);
    }

    private void destroyWeb() {
        if (web == null) return;
        WebView w = web;
        web = null;
        pageReady = false;
        w.removeJavascriptInterface("OxideMusic");
        w.stopLoading();
        w.destroy();
    }

    private void js(String code) {
        if (web != null && pageReady) web.evaluateJavascript(code, null);
        else if (waiting.size() < 50) waiting.add(code);
    }

    private static String q(String s) {
        return JSONObject.quote(s == null ? "" : s);
    }

    private final class Bridge {
        @JavascriptInterface
        public void post(String json) {
            if (json == null || json.length() > 2_000_000) return;
            ui.post(() -> fromPage(json));
        }
    }

    private void fromPage(String json) {
        JSONObject o;
        try {
            o = new JSONObject(json);
        } catch (JSONException e) {
            return;
        }
        switch (o.optString("t")) {
            case "hello":
                break;
            case "tick":
                tick(o);
                break;
            case "ended":
                if (o.optString("id").equals(currentId())) next(false);
                break;
            case "error":
                if (o.optString("id").equals(currentId())) cannotPlay(o);
                break;
            case "liked":
                for (List<JSONObject> l : java.util.Arrays.asList(queue, base)) for (JSONObject s : l) if (s.optString("id").equals(o.optString("id"))) put(s, "like", o.optBoolean("on"));
                save();
                state();
                show();
                break;
            case "list":
                if ("radio".equals(o.optString("key")) && o.optInt("req") == -1) {
                    moreSongs(o.optJSONArray("items"), o.optString("arg"));
                    break;
                }
                android.util.Log.i("oxide-music", "list " + o.optString("key") + ": " + json.length());
                send(json);
                break;
            default:
                if ("fail".equals(o.optString("t"))) android.util.Log.i("oxide-music", "no " + o.optString("key") + ": " + o.optString("text"));
                send(json);
        }
    }

    private void tick(JSONObject o) {
        String was = page + playing + ad;
        page = o.optString("page", "loading");
        login = o.optBoolean("login");
        if (!pageReady && "ready".equals(page)) {
            pageReady = true;
            error = "";
            List<String> w = new ArrayList<>(waiting);
            waiting.clear();
            for (String c : w) js(c);
        }
        if (o.has("id") && o.optString("id").equals(currentId())) {
            boolean before = playing || buffering;
            playing = o.optBoolean("playing");
            buffering = o.optBoolean("buffering");
            ad = o.optBoolean("ad");
            skip = o.optBoolean("skip");
            there = o.optBoolean("there");
            pos = o.optDouble("pos", 0);
            dur = o.optDouble("dur", 0);
            posAt = System.currentTimeMillis();
            if (playing && !ad) {
                badInARow = 0;
                error = "";
                needLogin = false;
            }
            if (!wanted && playing) js("ox.pause()");
            else if (wanted && before && !playing && !buffering && !ad && pos > 0 && dur > 0 && pos < dur - 2) {
                // paused by somebody else: a phone call or another app that plays
                wanted = false;
            }
            show();
        }
        if (!was.equals(page + playing + ad)) android.util.Log.i("oxide-music", "page=" + page + " playing=" + playing + " ad=" + ad + " pos=" + (int) pos);
        state();
    }

    private void cannotPlay(JSONObject o) {
        error = o.optString("text", "This song cannot be played");
        android.util.Log.i("oxide-music", "cannot play " + o.optString("id") + ": " + o.optString("status") + " " + error);
        badInARow++;
        JSONObject e = new JSONObject();
        put(e, "t", "say");
        put(e, "text", (current() == null ? "" : current().optString("title") + ": ") + error);
        send(e.toString());
        // one song that is not available is skipped; when nothing plays it stops instead of running through the whole list
        if (wanted && badInARow < 4 && !"LOGIN_REQUIRED".equals(o.optString("status"))) ui.postDelayed(() -> next(false), 800);
        else {
            wanted = false;
            playing = buffering = false;
            if ("LOGIN_REQUIRED".equals(o.optString("status")) && !login) {
                needLogin = true;
                error = "Sign in to play this";
            }
        }
        state();
        show();
    }

    private boolean needLogin;

    // ------------------------------------------------------------------ the queue

    private JSONObject current() {
        return index >= 0 && index < queue.size() ? queue.get(index) : null;
    }

    private String currentId() {
        JSONObject c = current();
        return c == null ? "" : c.optString("id");
    }

    private boolean liked() {
        JSONObject c = current();
        return c != null && c.optBoolean("like");
    }

    private static void put(JSONObject o, String k, Object v) {
        try {
            o.put(k, v);
        } catch (JSONException e) {
            // cannot happen with these values
        }
    }

    private static List<JSONObject> songs(JSONArray a) {
        List<JSONObject> l = new ArrayList<>();
        for (int i = 0; a != null && i < a.length() && l.size() < 1000; i++) {
            JSONObject s = a.optJSONObject(i);
            if (s != null && s.optString("id").matches("[A-Za-z0-9_-]{5,20}") && "song".equals(s.optString("kind", "song"))) l.add(s);
        }
        return l;
    }

    private void play(JSONArray items, String id, double at, Boolean mix) {
        List<JSONObject> l = songs(items);
        if (l.isEmpty()) return;
        if (mix != null) shuffle = mix;
        base.clear();
        base.addAll(l);
        queue.clear();
        queue.addAll(l);
        index = 0;
        for (int i = 0; i < l.size(); i++) if (l.get(i).optString("id").equals(id)) {
            index = i;
            break;
        }
        if (shuffle) {
            // nothing chosen: any song may be the first
            if (id == null || id.isEmpty()) index = (int) (Math.random() * queue.size());
            mixRest();
        }
        revision++;
        start(at);
    }

    private void mixRest() {
        JSONObject now = current();
        List<JSONObject> rest = new ArrayList<>(queue);
        if (now != null) rest.remove(index);
        Collections.shuffle(rest);
        queue.clear();
        if (now != null) queue.add(now);
        queue.addAll(rest);
        index = 0;
    }

    private void setShuffle(boolean on) {
        if (shuffle == on) return;
        shuffle = on;
        JSONObject now = current();
        if (on) mixRest();
        else {
            queue.clear();
            queue.addAll(base);
            index = now == null ? -1 : queue.indexOf(now);
            if (index < 0 && !queue.isEmpty()) index = 0;
        }
        revision++;
        save();
        state();
    }

    private void start(double at) {
        JSONObject c = current();
        if (c == null) return;
        wanted = true;
        error = "";
        needLogin = false;
        loadedHere = false;
        playing = false;
        buffering = true;
        ad = skip = false;
        pos = at;
        dur = 0;
        posAt = System.currentTimeMillis();
        js("ox.load(" + q(c.optString("id")) + "," + at + ")");
        toFront();
        show();
        save();
        state();
        if (index >= queue.size() - 2 && endless && repeat == 0) js("ox.list(-1,'radio'," + q(queue.get(queue.size() - 1).optString("id")) + ")");
    }

    /** The queue is nearly at its end: songs like the last one. */
    private void moreSongs(JSONArray items, String like) {
        if (queue.isEmpty() || !queue.get(queue.size() - 1).optString("id").equals(like) || repeat != 0) return;
        java.util.Set<String> have = new java.util.HashSet<>();
        for (JSONObject s : queue) have.add(s.optString("id"));
        int n = 0;
        for (JSONObject s : songs(items)) if (n < 25 && have.add(s.optString("id"))) {
            put(s, "auto", true);
            queue.add(s);
            base.add(s);
            n++;
        }
        revision++;
        save();
        state();
    }

    private void next(boolean byUser) {
        if (queue.isEmpty()) return;
        if (!byUser && sleepAfterSong) {
            sleepAfterSong = false;
            pauseNow();
            return;
        }
        if (!byUser && repeat == 2) {
            start(0);
            return;
        }
        if (index + 1 < queue.size()) index++;
        else if (repeat == 1) index = 0;
        else {
            pauseNow();
            return;
        }
        start(0);
    }

    private void prev() {
        // like every player: back to the start first, the song before after that
        if (pos > 4 || index <= 0) seek(0);
        else {
            index--;
            start(0);
        }
    }

    private void resume() {
        if (current() == null) return;
        if (pageReady && dur > 0 && !currentId().isEmpty() && loadedHere) {
            wanted = true;
            js("ox.play()");
            toFront();
            show();
            state();
        } else start(pos);
    }

    /** the song was given to the page in this run of the service (after a restart it has to be loaded first) */
    private boolean loadedHere;

    private void pause() {
        if (!wanted) return;
        pauseNow();
    }

    private void pauseNow() {
        wanted = false;
        playing = buffering = false;
        js("ox.pause()");
        save();
        show();
        state();
    }

    private void seek(double s) {
        if (ad) return;
        pos = Math.max(0, s);
        posAt = System.currentTimeMillis();
        js("ox.seek(" + pos + ")");
        state();
        show();
    }

    private void stop() {
        wanted = false;
        playing = buffering = false;
        js("ox.stop()");
        save();
        loadedHere = false;
        background(true);
        state();
        if (clients.isEmpty()) stopSelf();
    }

    private void like(JSONObject s, boolean on) {
        if (s != null) js("ox.like(" + q(s.optString("id")) + "," + on + ")");
    }

    // ------------------------------------------------------------------ remembered: the queue and where it was

    private void save() {
        JSONObject o = new JSONObject();
        put(o, "queue", new JSONArray(queue));
        put(o, "base", new JSONArray(base));
        put(o, "index", index);
        put(o, "pos", ad ? 0 : pos);
        put(o, "dur", ad ? 0 : dur);
        put(o, "shuffle", shuffle);
        put(o, "repeat", repeat);
        put(o, "endless", endless);
        prefs.edit().putString("state", o.toString()).apply();
        lastSave = System.currentTimeMillis();
    }

    private long lastSave;

    private void load() {
        try {
            JSONObject o = new JSONObject(prefs.getString("state", "{}"));
            queue.addAll(songs(o.optJSONArray("queue")));
            base.addAll(songs(o.optJSONArray("base")));
            index = Math.min(o.optInt("index", -1), queue.size() - 1);
            pos = o.optDouble("pos", 0);
            dur = o.optDouble("dur", 0);
            shuffle = o.optBoolean("shuffle");
            repeat = o.optInt("repeat");
            endless = o.optBoolean("endless", true);
        } catch (JSONException e) {
            // starts empty
        }
    }

    private void everySecond() {
        long now = System.currentTimeMillis();
        if (wanted && pageReady) loadedHere = true;
        if (sleepAt > 0 && now >= sleepAt) {
            sleepAt = 0;
            pauseNow();
        }
        // a call comes in
        int mode = getSystemService(AudioManager.class).getMode();
        if (wanted && (mode == AudioManager.MODE_IN_CALL || mode == AudioManager.MODE_RINGTONE || mode == AudioManager.MODE_IN_COMMUNICATION)) pauseNow();
        if (playing && now - lastSave > 5000) save();
        if (!wanted && foreground) idle++;
        else idle = 0;
        // paused for ten minutes: it does not have to stay in memory
        if (idle > 600) {
            background(true);
            if (clients.isEmpty()) stopSelf();
        }
        ui.postDelayed(this::everySecond, 1000);
    }

    private int idle;

    // ------------------------------------------------------------------ notification and lock screen

    private void toFront() {
        if (!wake.isHeld()) wake.acquire(6 * 3600 * 1000L);
        if (foreground) return;
        try {
            startForegroundService(new Intent(this, MusicService.class));
            Notification n = note();
            if (Build.VERSION.SDK_INT >= 29) startForeground(NOTE, n, ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK);
            else startForeground(NOTE, n);
            foreground = true;
        } catch (Exception e) {
            android.util.Log.w("oxide-music", "foreground: " + e);
        }
    }

    private void background(boolean remove) {
        if (wake.isHeld()) wake.release();
        session.setActive(false);
        if (foreground) stopForeground(remove ? STOP_FOREGROUND_REMOVE : STOP_FOREGROUND_DETACH);
        foreground = false;
        if (remove) getSystemService(NotificationManager.class).cancel(NOTE);
    }

    private PendingIntent act(String a) {
        return PendingIntent.getService(this, a.hashCode(), new Intent(this, MusicService.class).setAction(a), PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT);
    }

    private Notification.Action action(int icon, String title, String a) {
        return new Notification.Action.Builder(Icon.createWithResource(this, icon), title, act(a)).build();
    }

    private Notification note() {
        JSONObject c = current();
        Intent open = new Intent(this, OxideActivity.class).setAction("dev.oxide.remote.MUSIC").addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
        Notification.Builder b = new Notification.Builder(this, CHANNEL)
            .setSmallIcon(android.R.drawable.ic_media_play)
            .setContentTitle(c == null ? "Music" : c.optString("title"))
            .setContentText(ad ? "Advertisement" : c == null ? "" : c.optString("sub"))
            .setContentIntent(PendingIntent.getActivity(this, 1, open, PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT))
            .setDeleteIntent(act("stop"))
            .setVisibility(Notification.VISIBILITY_PUBLIC)
            .setOngoing(wanted)
            .setShowWhen(false)
            .addAction(action(android.R.drawable.ic_media_previous, "Previous", "prev"))
            .addAction(wanted ? action(android.R.drawable.ic_media_pause, "Pause", "pause") : action(android.R.drawable.ic_media_play, "Play", "play"))
            .addAction(action(android.R.drawable.ic_media_next, "Next", "next"))
            .setStyle(new Notification.MediaStyle().setMediaSession(session.getSessionToken()).setShowActionsInCompactView(0, 1, 2));
        if (art != null) b.setLargeIcon(art);
        return b.build();
    }

    private String shown = "";

    /** The lock screen, the notification and headset buttons. */
    private void show() {
        JSONObject c = current();
        if (c == null || (!foreground && !wanted)) return;
        session.setActive(true);
        long acts = PlaybackState.ACTION_PLAY | PlaybackState.ACTION_PAUSE | PlaybackState.ACTION_PLAY_PAUSE | PlaybackState.ACTION_SKIP_TO_NEXT | PlaybackState.ACTION_SKIP_TO_PREVIOUS | PlaybackState.ACTION_STOP | (ad ? 0 : PlaybackState.ACTION_SEEK_TO);
        int st = playing ? PlaybackState.STATE_PLAYING : wanted ? PlaybackState.STATE_BUFFERING : PlaybackState.STATE_PAUSED;
        session.setPlaybackState(new PlaybackState.Builder().setActions(acts).setState(st, (long) (pos * 1000), playing ? 1f : 0f)
            .addCustomAction("like", liked() ? "Unlike" : "Like", liked() ? android.R.drawable.btn_star_big_on : android.R.drawable.btn_star_big_off).build());
        String key = c.optString("id") + wanted + ad + liked() + (art != null) + (long) dur;
        if (key.equals(shown)) return;
        shown = key;
        MediaMetadata.Builder m = new MediaMetadata.Builder().putString(MediaMetadata.METADATA_KEY_TITLE, c.optString("title")).putString(MediaMetadata.METADATA_KEY_ARTIST, ad ? "Advertisement" : c.optString("sub")).putLong(MediaMetadata.METADATA_KEY_DURATION, (long) (dur * 1000));
        if (art != null) m.putBitmap(MediaMetadata.METADATA_KEY_ALBUM_ART, art);
        session.setMetadata(m.build());
        if (foreground) getSystemService(NotificationManager.class).notify(NOTE, note());
        String url = c.optString("art");
        if (!url.equals(artFor)) {
            artFor = url;
            art = null;
            new Thread(() -> {
                byte[] b = fetch(big(url));
                Bitmap bm = b == null ? null : BitmapFactory.decodeByteArray(b, 0, b.length);
                ui.post(() -> {
                    if (!url.equals(artFor)) return;
                    art = bm;
                    show();
                });
            }).start();
        }
    }

    static String big(String url) {
        return url.replaceAll("=w\\d+-h\\d+", "=w544-h544");
    }

    /** A cover: from Google's picture servers only. */
    static byte[] fetch(String url) {
        try {
            URL u = new URL(url);
            String h = u.getHost();
            if (!"https".equals(u.getProtocol()) || !(h.endsWith(".googleusercontent.com") || h.endsWith(".ytimg.com") || h.endsWith(".ggpht.com"))) return null;
            HttpURLConnection c = (HttpURLConnection) u.openConnection();
            c.setConnectTimeout(8000);
            c.setReadTimeout(10000);
            c.setRequestProperty("Accept", "image/jpeg");
            if (c.getResponseCode() != 200) return null;
            try (InputStream in = c.getInputStream()) {
                ByteArrayOutputStream o = new ByteArrayOutputStream();
                byte[] b = new byte[16384];
                int n;
                while ((n = in.read(b)) > 0 && o.size() < 4 * 1024 * 1024) o.write(b, 0, n);
                return o.toByteArray();
            }
        } catch (Exception e) {
            return null;
        }
    }

    // ------------------------------------------------------------------ the app

    private void send(String json) {
        for (Messenger m : new ArrayList<>(clients)) {
            // a long list in pieces: one message between processes is limited to about a megabyte for all that are under way
            int size = 120_000, parts = json.length() / size + 1;
            try {
                for (int i = 0; i < parts; i++) {
                    Message p = Message.obtain(null, EVENT, i, parts);
                    Bundle d = new Bundle();
                    d.putString("j", json.substring(i * size, Math.min(json.length(), (i + 1) * size)));
                    p.setData(d);
                    m.send(p);
                }
            } catch (android.os.RemoteException e) {
                clients.remove(m);
            }
        }
    }

    private long sentRevision = -1;

    private void state() {
        if (clients.isEmpty()) return;
        JSONObject o = new JSONObject();
        put(o, "t", "state");
        put(o, "page", page);
        put(o, "login", login);
        put(o, "error", error);
        put(o, "need_login", needLogin);
        put(o, "wanted", wanted);
        put(o, "playing", playing);
        put(o, "buffering", buffering);
        put(o, "ad", ad);
        put(o, "skip", skip);
        put(o, "there", there);
        put(o, "pos", pos);
        put(o, "dur", dur);
        put(o, "at", posAt);
        put(o, "index", index);
        put(o, "count", queue.size());
        put(o, "shuffle", shuffle);
        put(o, "repeat", repeat);
        put(o, "endless", endless);
        put(o, "sleep", sleepAfterSong ? -1 : sleepAt);
        put(o, "rev", revision);
        JSONObject c = current();
        if (c != null) put(o, "song", c);
        if (sentRevision != revision) {
            sentRevision = revision;
            JSONObject l = new JSONObject();
            put(l, "t", "queue");
            put(l, "rev", revision);
            put(l, "items", new JSONArray(queue));
            send(l.toString());
        }
        send(o.toString());
    }

    private boolean message(Message m) {
        if (m.what == HELLO && m.replyTo != null) {
            clients.add(m.replyTo);
            sentRevision = -1;
            state();
        } else if (m.what == BYE) {
            clients.remove(m.replyTo);
        } else if (m.what == CMD) {
            command(m.getData().getString("j", ""));
        }
        return true;
    }

    private void command(String json) {
        JSONObject o;
        try {
            o = new JSONObject(json);
        } catch (JSONException e) {
            return;
        }
        switch (o.optString("do")) {
            case "list": js("ox.list(" + o.optInt("req") + "," + q(o.optString("key")) + "," + q(o.optString("arg")) + "," + q(o.optString("arg2")) + ")"); break;
            case "play": play(o.optJSONArray("items"), o.optString("id"), o.optDouble("at", 0), o.has("shuffle") ? o.optBoolean("shuffle") : null); break;
            case "jump": if (o.optInt("index", -1) >= 0 && o.optInt("index") < queue.size()) { index = o.optInt("index"); start(0); } break;
            case "toggle": if (wanted) pause(); else resume(); break;
            case "pause": pause(); break;
            case "resume": resume(); break;
            case "next": next(true); break;
            case "prev": prev(); break;
            case "seek": seek(o.optDouble("to", 0)); break;
            case "skip": js("ox.skip()"); break;
            case "stop": stop(); break;
            case "shuffle": setShuffle(o.optBoolean("on")); break;
            case "repeat": repeat = Math.floorMod(o.optInt("mode"), 3); save(); state(); break;
            case "endless": endless = o.optBoolean("on"); save(); state(); break;
            case "sleep":
                sleepAfterSong = o.optInt("minutes") < 0;
                sleepAt = o.optInt("minutes") > 0 ? System.currentTimeMillis() + o.optInt("minutes") * 60_000L : 0;
                state();
                break;
            case "add": {
                // next: right after this song; otherwise before the songs that were added by themselves
                List<JSONObject> l = songs(o.optJSONArray("items"));
                if (l.isEmpty()) break;
                if (queue.isEmpty()) { play(o.optJSONArray("items"), "", 0, null); break; }
                int at = index + 1;
                if (!o.optBoolean("next")) while (at < queue.size() && !queue.get(at).optBoolean("auto")) at++;
                queue.addAll(at, l);
                base.addAll(Math.min(at, base.size()), l);
                revision++;
                save();
                state();
                break;
            }
            case "remove": {
                int i = o.optInt("index", -1);
                if (i < 0 || i >= queue.size() || i == index) break;
                base.remove(queue.remove(i));
                if (i < index) index--;
                revision++;
                save();
                state();
                break;
            }
            case "like": js("ox.like(" + q(o.optString("id")) + "," + o.optBoolean("on") + ")"); break;
            case "add_to": js("ox.add(" + q(o.optString("list")) + "," + q(o.optString("id")) + "," + q(o.optString("name")) + ")"); break;
            case "create": js("ox.create(" + q(o.optString("name")) + "," + q(o.optString("id")) + ")"); break;
            // after signing in or out: the page has to start again
            case "reload":
                pageReady = false;
                page = "loading";
                if (web != null) web.loadUrl(home);
                state();
                break;
            case "logout":
                CookieManager.getInstance().removeAllCookies(ok -> ui.post(() -> command("{\"do\":\"reload\"}")));
                break;
            case "state": sentRevision = -1; state(); break;
            case "test_page":
                if ((getApplicationInfo().flags & android.content.pm.ApplicationInfo.FLAG_DEBUGGABLE) == 0) break;
                home = o.optString("url", PAGE);
                command("{\"do\":\"reload\"}");
                break;
            default:
        }
    }

    @Override
    public int onStartCommand(Intent i, int flags, int id) {
        String a = i == null ? null : i.getAction();
        if (!foreground) {
            // Android wants the notification within seconds of every start
            try {
                if (Build.VERSION.SDK_INT >= 29) startForeground(NOTE, note(), ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK);
                else startForeground(NOTE, note());
                foreground = true;
            } catch (Exception e) {
                android.util.Log.w("oxide-music", "start: " + e);
            }
        }
        if (a != null) switch (a) {
            case "play": resume(); break;
            case "pause": pause(); break;
            case "next": next(true); break;
            case "prev": prev(); break;
            case "stop": stop(); break;
            case "reload": command("{\"do\":\"reload\"}"); break;
            case "cmd": command(i.getStringExtra("j") == null ? "" : i.getStringExtra("j")); break;
            default:
        }
        return START_NOT_STICKY;
    }

    @Override
    public IBinder onBind(Intent i) {
        return inbox.getBinder();
    }

    @Override
    public void onDestroy() {
        save();
        ui.removeCallbacksAndMessages(null);
        unregisterReceiver(unplugged);
        unregisterReceiver(signedIn);
        background(true);
        session.release();
        destroyWeb();
        super.onDestroy();
    }
}
