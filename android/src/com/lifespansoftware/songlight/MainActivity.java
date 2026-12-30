package com.lifespansoftware.songlight;

import android.Manifest;
import android.annotation.SuppressLint;
import android.app.Activity;
import android.content.ActivityNotFoundException;
import android.content.Intent;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.provider.Settings;
import android.view.View;
import android.view.WindowInsets;
import android.webkit.JavascriptInterface;
import android.webkit.WebResourceRequest;
import android.webkit.WebView;
import android.webkit.WebViewClient;
import java.util.ArrayList;
import java.util.List;
import org.json.JSONException;
import org.json.JSONObject;

/** Shows assets/index.html, which is the whole interface, and does what it asks. */
public final class MainActivity extends Activity implements Hub.Screen {
    private static final String PAGE = "file:///android_asset/index.html";
    private WebView web;
    private Hub hub;
    private boolean ready;
    private boolean startAfterAsking;

    @Override
    @SuppressLint("SetJavaScriptEnabled")
    protected void onCreate(Bundle b) {
        super.onCreate(b);
        hub = Hub.get(this);
        web = new WebView(this);
        web.setBackgroundColor(getColor(R.color.room));
        web.getSettings().setJavaScriptEnabled(true);
        web.setOverScrollMode(View.OVER_SCROLL_NEVER);
        web.addJavascriptInterface(new Bridge(), "Phone");
        web.setWebViewClient(new WebViewClient() {
            @Override
            public boolean shouldOverrideUrlLoading(WebView v, WebResourceRequest r) {
                // Only the built-in page runs here. Links open in the browser.
                if (r.hasGesture() && "https".equals(r.getUrl().getScheme())) open(new Intent(Intent.ACTION_VIEW, r.getUrl()));
                return true;
            }

            @Override
            public void onPageFinished(WebView v, String url) {
                ready = true;
                hub.tell();
            }
        });
        web.setOnApplyWindowInsetsListener((v, in) -> {
            if (Build.VERSION.SDK_INT >= 30) {
                android.graphics.Insets i = in.getInsets(WindowInsets.Type.systemBars() | WindowInsets.Type.displayCutout() | WindowInsets.Type.ime());
                ((View) v.getParent()).setPadding(i.left, i.top, i.right, i.bottom);
                return WindowInsets.CONSUMED;
            }
            return v.onApplyWindowInsets(in);
        });
        setContentView(web);
        web.loadUrl(PAGE);
    }

    @Override
    protected void onStart() {
        super.onStart();
        hub.attach(this);
    }

    @Override
    protected void onResume() {
        super.onResume();
        web.onResume();
    }

    /** Nothing is drawn while another app is in front. */
    @Override
    protected void onPause() {
        web.onPause();
        super.onPause();
    }

    @Override
    protected void onStop() {
        super.onStop();
        hub.attach(null);
    }

    @Override
    protected void onDestroy() {
        web.destroy();
        super.onDestroy();
    }

    @Override
    public void show(String json) {
        if (ready) web.evaluateJavascript("show(" + json.replace("\u2028", " ").replace("\u2029", " ") + ")", null);
    }

    private void open(Intent i) {
        try {
            startActivity(i);
        } catch (ActivityNotFoundException e) {
            // Nothing on this phone can show it.
        }
    }

    private void share(boolean on) {
        if (!on) {
            MusicService.stop(this);
            return;
        }
        List<String> ask = new ArrayList<>();
        if (Build.VERSION.SDK_INT >= 33 && checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) != 0) ask.add(Manifest.permission.POST_NOTIFICATIONS);
        if (hub.saved.getBoolean("mic", true) && !MusicService.hasMicrophone(this)) ask.add(Manifest.permission.RECORD_AUDIO);
        if (ask.isEmpty()) {
            MusicService.start(this);
        } else {
            startAfterAsking = true;
            requestPermissions(ask.toArray(new String[0]), 1);
        }
    }

    @Override
    public void onRequestPermissionsResult(int code, String[] what, int[] answers) {
        // Without the microphone the lights still follow the song's colours.
        if (startAfterAsking && what.length > 0) MusicService.start(this);
        startAfterAsking = false;
        hub.tell();
    }

    private final class Bridge {
        @JavascriptInterface
        public void ask(String json) {
            runOnUiThread(() -> {
                try {
                    act(new JSONObject(json));
                } catch (JSONException e) {
                    throw new IllegalStateException(e);
                }
            });
        }
    }

    private void act(JSONObject m) throws JSONException {
        switch (m.getString("do")) {
            case "send":
                hub.send(m.getJSONObject("what").toString());
                break;
            case "pair":
                hub.pair(m.getString("host"), m.optInt("port", Link.PORT), m.getString("code"));
                break;
            case "forget":
                hub.forget("");
                break;
            case "share":
                share(m.getBoolean("on"));
                break;
            case "mic":
                hub.saved.edit().putBoolean("mic", m.getBoolean("on")).apply();
                hub.tell();
                if (hub.sharing()) share(true);
                break;
            case "player":
                MusicService.press(this, m.getString("button"));
                break;
            case "page":
                // Only ever a box on the home network, which can't have a certificate.
                if (m.getString("url").matches("http://[0-9.]+(:\\d+)?/")) open(new Intent(Intent.ACTION_VIEW, Uri.parse(m.getString("url"))));
                break;
            case "report":
                hub.showReport(m.getString("doing"), m.getString("reply"));
                break;
            case "sendReport":
                hub.sendReport(m.getString("text"));
                break;
            case "clearErrors":
                hub.clearErrors();
                break;
            case "error":
                Errors.note("Screen", m.getString("what"), "");
                break;
            case "songAccess":
                open(new Intent(Settings.ACTION_NOTIFICATION_LISTENER_SETTINGS));
                break;
            case "appSettings":
                open(new Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", getPackageName(), null)));
                break;
            default:
                break;
        }
    }
}
