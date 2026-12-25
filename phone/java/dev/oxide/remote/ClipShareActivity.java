package dev.oxide.remote;

import android.app.AlertDialog;
import android.content.Intent;

/**
 * "Send clipboard to PC" in the share sheet: the shared text goes to the PC's clipboard without opening the app. Any app
 * can start this, so it asks first: otherwise one could put something on the PC's clipboard unseen.
 */
public class ClipShareActivity extends ClipActivity {
    @Override
    protected void begin() {
        String text = "";
        Intent i = getIntent();
        try {
            CharSequence t = i == null ? null : i.getCharSequenceExtra(Intent.EXTRA_TEXT);
            if (t != null) text = t.toString();
        } catch (Exception ignored) {
        }
        if (text.trim().isEmpty()) {
            end("There is no text in there");
            return;
        }
        final String all = text;
        String shown = text.length() > 200 ? text.substring(0, 200) + "…" : text;
        new AlertDialog.Builder(this, android.R.style.Theme_DeviceDefault_Dialog_Alert)
                .setTitle("Copy to the PC's clipboard?")
                .setMessage(shown)
                .setPositiveButton("Copy", (d, w) -> send(all))
                .setNegativeButton("Cancel", (d, w) -> finish())
                .setOnCancelListener(d -> finish())
                .show();
    }
}
