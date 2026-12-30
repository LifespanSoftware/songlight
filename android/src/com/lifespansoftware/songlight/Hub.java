package com.lifespansoftware.songlight;

import android.content.Context;
import android.content.SharedPreferences;
import android.net.ConnectivityManager;
import android.net.Network;
import android.net.NetworkCapabilities;
import android.net.NetworkRequest;
import android.os.Build;
import android.os.Handler;
import android.os.Looper;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.URL;
import java.nio.charset.StandardCharsets;
import java.util.Collection;
import java.util.concurrent.BlockingQueue;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.LinkedBlockingQueue;
import java.util.concurrent.TimeUnit;
import javax.net.ssl.HttpsURLConnection;
import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

/** The app's one connection to the PC. Open while the screen is showing or music is shared. */
final class Hub {
    interface Screen {
        void show(String json);
    }

    private static Hub instance;

    static synchronized Hub get(Context c) {
        if (instance == null) instance = new Hub(c.getApplicationContext());
        return instance;
    }

    final Context context;
    final SharedPreferences saved;
    private final Handler main = new Handler(Looper.getMainLooper());
    private final ExecutorService work = Executors.newCachedThreadPool();
    private final BlockingQueue<String> outbox = new LinkedBlockingQueue<>(200);
    private Screen screen;
    private boolean screenOn;
    private volatile boolean sharing;
    private Thread runner;
    private volatile Link link;

    // What the screen shows besides the PC's own state.
    private volatile String phase = "find", problem = "";
    private volatile String state;
    private volatile Collection<Link.Pc> found = java.util.Collections.emptyList();
    private volatile boolean pairing;
    /** How sending an error report is going: busy, sent or problem. */
    private volatile JSONObject report = new JSONObject();
    /** Tells the music service to send the song again. */
    volatile int connections;

    private Hub(Context c) {
        context = c;
        Errors.start(c.getFilesDir());
        saved = c.getSharedPreferences("songlight", Context.MODE_PRIVATE);
        if (!saved.contains("id")) saved.edit().putString("id", Crypto.hex(Crypto.random(16))).apply();
        if (paired()) phase = "connecting";
        useWifi();
    }

    /**
     * Android sends everything over mobile data when a Wi-Fi has no internet, such as the one a
     * SongLight Box makes. This app only talks to things on the Wi-Fi, so it stays on it.
     */
    private void useWifi() {
        ConnectivityManager net = context.getSystemService(ConnectivityManager.class);
        NetworkRequest wifi = new NetworkRequest.Builder().addTransportType(NetworkCapabilities.TRANSPORT_WIFI).build();
        net.registerNetworkCallback(wifi, new ConnectivityManager.NetworkCallback() {
            @Override
            public void onCapabilitiesChanged(Network n, NetworkCapabilities c) {
                net.bindProcessToNetwork(c.hasCapability(NetworkCapabilities.NET_CAPABILITY_VALIDATED) ? null : n);
            }

            @Override
            public void onLost(Network n) {
                net.bindProcessToNetwork(null);
            }
        });
    }

    boolean paired() {
        return saved.contains("key");
    }

    boolean connected() {
        return phase.equals("connected");
    }

    boolean sharing() {
        return sharing;
    }

    void attach(Screen s) {
        screen = s;
        screenOn = s != null;
        tell();
        wake();
    }

    void setSharing(boolean on) {
        sharing = on;
        if (!on) send("{\"t\":\"quiet\"}");
        tell();
        wake();
    }

    private boolean wanted() {
        return (screenOn || sharing) && !pairing;
    }

    private synchronized void wake() {
        if (runner == null) {
            runner = new Thread(this::run, "songlight-link");
            runner.start();
        }
        notifyAll();
    }

    private synchronized void waitUntilWanted() {
        while (!wanted()) {
            try {
                wait();
            } catch (InterruptedException e) {
                Thread.currentThread().interrupt();
            }
        }
    }

    void send(String json) {
        if (connected()) outbox.offer(json);
    }

    /** Sends the app's side of the picture to the screen. */
    void tell() {
        main.post(() -> {
            if (screen == null) return;
            try {
                JSONArray pcs = new JSONArray();
                for (Link.Pc p : found) {
                    pcs.put(new JSONObject().put("id", p.id).put("name", p.name).put("host", p.host).put("port", p.port).put("page", p.page));
                }
                screen.show(new JSONObject()
                        .put("t", "app")
                        .put("phase", phase)
                        .put("problem", problem)
                        .put("busy", pairing)
                        .put("errors", Errors.count())
                        .put("report", report)
                        .put("found", pcs)
                        .put("pc", saved.getString("name", ""))
                        .put("sharing", sharing)
                        .put("mic", saved.getBoolean("mic", true))
                        .put("songAccess", MusicService.hasSongAccess(context))
                        .put("micAccess", MusicService.hasMicrophone(context))
                        .put("version", version())
                        .toString());
            } catch (Exception e) {
                throw new IllegalStateException(e);
            }
        });
    }

    private String version() throws Exception {
        return context.getPackageManager().getPackageInfo(context.getPackageName(), 0).versionName;
    }

    /** Shows what an error report would say. Nothing is sent. */
    void showReport(String doing, String reply) {
        try {
            if (!report.has("busy")) report = new JSONObject();
            tell();
            String text = Errors.report(version(), "Android " + Build.VERSION.RELEASE, doing, reply);
            if (screen != null) screen.show(new JSONObject().put("t", "report").put("text", text).toString());
        } catch (Exception e) {
            throw new IllegalStateException(e);
        }
    }

    void clearErrors() {
        Errors.clear();
        tell();
    }

    /** Sends the report just shown, only ever because the person pressed Send. */
    void sendReport(String text) {
        if (report.has("busy")) return;
        reported("busy", "yes");
        work.execute(() -> {
            HttpsURLConnection c = null;
            try {
                // A SongLight Box's own Wi-Fi has no internet, so this goes whichever way does.
                ConnectivityManager net = context.getSystemService(ConnectivityManager.class);
                Network n = net.getActiveNetwork();
                URL url = new URL("https://songlight.tavvi.app/report");
                c = (HttpsURLConnection) (n == null ? url.openConnection() : n.openConnection(url));
                c.setConnectTimeout(15000);
                c.setReadTimeout(30000);
                c.setInstanceFollowRedirects(false);
                c.setDoOutput(true);
                c.setRequestProperty("Content-Type", "text/plain; charset=utf-8");
                c.setRequestProperty("X-App-Report", "1");
                try (OutputStream o = c.getOutputStream()) {
                    o.write(Crypto.utf8(text));
                }
                int status = c.getResponseCode();
                if (status == 429) {
                    reported("problem", "Several reports have been sent already. Try again in an hour.");
                } else if (status / 100 != 2) {
                    reported("problem", "The report couldn't be sent (error " + status + "). Use Contact us instead.");
                } else {
                    byte[] b = new byte[2000];
                    int got = 0;
                    try (InputStream in = c.getInputStream()) {
                        for (int r; got < b.length && (r = in.read(b, got, b.length - got)) > 0; ) got += r;
                    }
                    reported("sent", new JSONObject(new String(b, 0, got, StandardCharsets.UTF_8)).optString("ref"));
                }
            } catch (IOException | JSONException | RuntimeException e) {
                reported("problem", "The report couldn't be sent. Check this phone is online, then try again.");
            } finally {
                if (c != null) c.disconnect();
            }
        });
    }

    private void reported(String how, String what) {
        try {
            report = new JSONObject().put(how, what);
        } catch (JSONException e) {
            throw new IllegalStateException(e);
        }
        tell();
    }

    private void set(String phase, String problem) {
        this.phase = phase;
        this.problem = problem;
        tell();
    }

    private void pause(long millis) {
        try {
            Thread.sleep(millis);
        } catch (InterruptedException e) {
            Thread.currentThread().interrupt();
        }
    }

    /** Looks for PCs until one is paired, then keeps the connection open while it is wanted. */
    private void run() {
        long lost = 0;
        boolean noted = false;
        while (true) {
            waitUntilWanted();
            String why = "";
            if (!paired()) {
                if (!phase.equals("find")) set("find", problem);
                Collection<Link.Pc> now = Link.find(1500, "");
                if (!paired()) {
                    found = now;
                    tell();
                }
                continue;
            }
            try (Link l = Link.open(saved.getString("host", ""), saved.getInt("port", Link.PORT), saved.getString("id", ""), Crypto.unhex(saved.getString("key", "")))) {
                link = l;
                talk(l);
            } catch (Link.Problem e) {
                why = e.getMessage();
                if (e.forgotten) {
                    Errors.note("Connection", why, "");
                    forget(e.getMessage());
                    continue;
                }
            } catch (IOException | RuntimeException e) {
                // Try again below.
                why = Errors.describe(e);
            } finally {
                link = null;
            }
            if (connected()) {
                lost = System.currentTimeMillis();
                noted = false;
            }
            if (!wanted()) {
                phase = "connecting";
                continue;
            }
            boolean brief = System.currentTimeMillis() - lost < 5000;
            // Once each time it goes, not every time it tries again.
            if (!brief && !noted) {
                noted = true;
                Errors.note("Connection", "Can't reach the PC or box (" + why + ")", saved.getString("name", ""));
            }
            set("connecting", brief ? "" : "Can't reach " + saved.getString("name", "the PC") + ". Check it's on, with SongLight running, and this phone is on the same Wi-Fi.");
            // The router may have given the PC a new address.
            for (Link.Pc p : Link.find(1200, saved.getString("host", ""))) {
                if (p.id.equals(saved.getString("pc", ""))) {
                    saved.edit().putString("host", p.host).putInt("port", p.port).putString("name", p.name).apply();
                }
            }
            pause(500);
        }
    }

    private void talk(Link l) throws IOException {
        outbox.clear();
        try {
            l.send(new JSONObject().put("t", "hi").put("name", Build.MODEL).toString());
        } catch (JSONException e) {
            throw new IOException(e);
        }
        show(l.receive());
        connections++;
        set("connected", "");
        Thread sender = new Thread(() -> {
            try {
                while (link == l && wanted()) {
                    String m = outbox.poll(2, TimeUnit.SECONDS);
                    l.send(m == null ? "{\"t\":\"ping\"}" : m);
                }
            } catch (IOException | InterruptedException e) {
                // The reader notices and starts again.
            }
            l.close();
        }, "songlight-send");
        sender.start();
        while (wanted()) show(l.receive());
    }

    private void show(String json) {
        state = json;
        main.post(() -> {
            if (screen != null && json.equals(state)) screen.show(json);
        });
    }

    void pair(String host, int port, String code) {
        if (pairing) return;
        pairing = true;
        problem = "";
        tell();
        work.execute(() -> {
            String wrong = "";
            try {
                Link.Pairing p = Link.pair(host, port, saved.getString("id", ""), code);
                saved.edit().putString("pc", p.pc.id).putString("name", p.pc.name).putString("host", host).putInt("port", port)
                        .putString("key", Crypto.hex(p.key)).apply();
                phase = "connecting";
            } catch (Link.Problem e) {
                wrong = e.getMessage();
            } catch (Exception e) {
                Errors.note("Pairing", "Can't reach it to pair (" + Errors.describe(e) + ")", "");
                wrong = "Can't reach it. On a PC, check SongLight is open, its Phone page is switched on, and Windows allows it on private networks.";
            }
            problem = wrong;
            pairing = false;
            tell();
            wake();
        });
    }

    void forget(String why) {
        saved.edit().remove("key").remove("pc").remove("name").remove("host").apply();
        sharing = false;
        MusicService.stop(context);
        Link l = link;
        if (l != null) work.execute(l::close);
        state = null;
        found = java.util.Collections.emptyList();
        set("find", why);
        wake();
    }
}
