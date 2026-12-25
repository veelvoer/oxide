package dev.oxide.remote;

import android.app.Activity;
import android.content.Intent;
import android.os.Bundle;

/**
 * Opens the app again after it had to end its process (see OxideActivity.onDestroy). It is invisible and lives in a process of its
 * own, so it is still there when the app's process is gone.
 */
public class RestartActivity extends Activity {
    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        int old = getIntent().getIntExtra("pid", 0);
        if (old > 0) android.os.Process.killProcess(old);
        Intent i = getPackageManager().getLaunchIntentForPackage(getPackageName());
        if (i != null) startActivity(i.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_CLEAR_TASK));
        finish();
        Runtime.getRuntime().exit(0);
    }
}
