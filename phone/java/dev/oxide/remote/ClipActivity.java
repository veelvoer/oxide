package dev.oxide.remote;

import android.app.Activity;
import android.content.ClipData;
import android.content.ClipDescription;
import android.content.ClipboardManager;
import android.os.Build;
import android.os.Bundle;
import android.os.PersistableBundle;
import android.widget.Toast;

/**
 * Sends the phone's clipboard to the PC's (the Quick Settings tile). Android 10 and newer let only an app in front read the
 * clipboard, so this is an activity: an invisible one, for the moment it takes. It runs in a process of its own: closing
 * the app ends the app's process (see OxideActivity.onDestroy).
 */
public class ClipActivity extends Activity {
    static {
        System.loadLibrary("oxide_remote");
    }

    /** Blocking; what to tell the user. */
    private static native String sendClip(String dir, String text);

    private boolean started = false;

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        // turned while it was busy: it is sending already
        started = state != null;
        if (started) finish();
    }

    @Override
    public void onWindowFocusChanged(boolean focus) {
        super.onWindowFocusChanged(focus);
        // the clipboard can be read from now on
        if (!focus || started) return;
        started = true;
        begin();
    }

    protected void begin() {
        String text = "";
        try {
            ClipboardManager cm = (ClipboardManager) getSystemService(CLIPBOARD_SERVICE);
            ClipData d = cm == null ? null : cm.getPrimaryClip();
            if (d != null && d.getItemCount() > 0) {
                ClipDescription desc = d.getDescription();
                PersistableBundle extras = desc == null ? null : desc.getExtras();
                if (extras != null && extras.getBoolean("android.content.extra.IS_SENSITIVE", false)) {
                    end("The clipboard is marked as private (a password?): not sent");
                    return;
                }
                CharSequence t = d.getItemAt(0).getText();
                if (t != null) text = t.toString();
            }
        } catch (Exception ignored) {
        }
        if (text.trim().isEmpty()) end("There is no text on the clipboard");
        else send(text);
    }

    /**
     * Send it; a message says how it went. The activity stays for a moment (Android lets the process run undisturbed then),
     * but not long: it is invisible and in the way of the app below it.
     */
    protected void send(String text) {
        final String dir = getFilesDir().getPath();
        final android.content.Context app = getApplicationContext();
        final android.os.Handler ui = new android.os.Handler(android.os.Looper.getMainLooper());
        new Thread(() -> {
            String r = sendClip(dir, text);
            ui.post(() -> {
                Toast.makeText(app, r, Toast.LENGTH_SHORT).show();
                finish();
            });
        }, "oxide-clip").start();
        ui.postDelayed(this::finish, 2500);
    }

    protected void end(String why) {
        Toast.makeText(getApplicationContext(), why, Toast.LENGTH_SHORT).show();
        finish();
    }
}
