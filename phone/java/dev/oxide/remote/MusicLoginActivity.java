package dev.oxide.remote;

import android.app.Activity;
import android.content.Intent;
import android.graphics.Color;
import android.os.Build;
import android.os.Bundle;
import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.webkit.CookieManager;
import android.webkit.WebResourceRequest;
import android.webkit.WebSettings;
import android.webkit.WebView;
import android.webkit.WebViewClient;
import android.widget.LinearLayout;
import android.widget.TextView;

/**
 * Google's own sign-in page for YouTube Music, and YouTube's question about cookies. The app does not see the password: the login
 * stays in the app's web storage, where the player page (MusicService, same process) uses it.
 */
public class MusicLoginActivity extends Activity {
    private static final String SIGN_IN = "https://accounts.google.com/ServiceLogin?ltmpl=music&service=youtube&continue=https%3A%2F%2Fwww.youtube.com%2Fsignin%3Faction_handle_signin%3Dtrue%26next%3Dhttps%253A%252F%252Fmusic.youtube.com%252F";
    private WebView web;
    private boolean onlyConsent;
    private boolean done;

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        onlyConsent = getIntent().getBooleanExtra("consent", false);
        LinearLayout col = new LinearLayout(this);
        col.setOrientation(LinearLayout.VERTICAL);
        col.setBackgroundColor(Color.WHITE);
        col.setFitsSystemWindows(true);
        float d = getResources().getDisplayMetrics().density;
        TextView bar = new TextView(this);
        bar.setText(onlyConsent ? "‹   YouTube Music" : "‹   Sign in to YouTube Music");
        bar.setTextSize(18);
        bar.setTextColor(0xff202124);
        bar.setGravity(Gravity.CENTER_VERTICAL);
        bar.setPadding((int) (20 * d), 0, (int) (20 * d), 0);
        bar.setOnClickListener(v -> finish());
        col.addView(bar, new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, (int) (56 * d)));
        web = new WebView(this);
        WebSettings s = web.getSettings();
        s.setJavaScriptEnabled(true);
        s.setDomStorageEnabled(true);
        s.setAllowFileAccess(false);
        if (onlyConsent) s.setUserAgentString(MusicService.agent(s.getUserAgentString()));
        CookieManager.getInstance().setAcceptCookie(true);
        web.setWebViewClient(new WebViewClient() {
            @Override
            public boolean shouldOverrideUrlLoading(WebView v, WebResourceRequest r) {
                return !"https".equals(r.getUrl().getScheme()) || r.isForMainFrame() && !MusicService.ours(r.getUrl().getHost());
            }

            @Override
            public void onPageFinished(WebView v, String url) {
                String host = android.net.Uri.parse(url).getHost();
                String c = CookieManager.getInstance().getCookie("https://music.youtube.com/");
                boolean in = c != null && (c.contains("SAPISID=") || c.contains("__Secure-3PAPISID="));
                if ("music.youtube.com".equals(host) && (in || onlyConsent)) finished();
            }
        });
        col.addView(web, new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1));
        setContentView(col);
        if (Build.VERSION.SDK_INT >= 26) col.setSystemUiVisibility(View.SYSTEM_UI_FLAG_LIGHT_STATUS_BAR | View.SYSTEM_UI_FLAG_LIGHT_NAVIGATION_BAR);
        web.loadUrl(onlyConsent ? MusicService.PAGE : SIGN_IN);
    }

    private void finished() {
        if (done) return;
        done = true;
        CookieManager.getInstance().flush();
        sendBroadcast(new Intent("dev.oxide.remote.MUSIC_LOGIN").setPackage(getPackageName()));
        finish();
    }

    @Override
    public void onBackPressed() {
        if (web.canGoBack()) web.goBack();
        else super.onBackPressed();
    }

    @Override
    protected void onDestroy() {
        if (web != null) web.destroy();
        super.onDestroy();
    }
}
