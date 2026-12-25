package dev.oxide.remote;

import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;

/**
 * After a restart of the phone, or an update of this app: the watch connection comes back by itself when it was on. (Both
 * are moments at which Android lets a foreground service start from the background.)
 */
public class BootReceiver extends BroadcastReceiver {
    @Override
    public void onReceive(Context c, Intent i) {
        String act = i == null ? null : i.getAction();
        if (!Intent.ACTION_BOOT_COMPLETED.equals(act) && !Intent.ACTION_MY_PACKAGE_REPLACED.equals(act)) return;
        if (c.getSharedPreferences("bridge", Context.MODE_PRIVATE).getBoolean("on", false)) {
            try {
                Intent s = new Intent(c, BridgeService.class);
                if (android.os.Build.VERSION.SDK_INT >= 26) c.startForegroundService(s);
                else c.startService(s);
            } catch (Exception ignored) {
            }
        }
    }
}
