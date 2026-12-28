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
import java.util.Collection;
import java.util.concurrent.BlockingQueue;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.LinkedBlockingQueue;
import java.util.concurrent.TimeUnit;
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
    /** Tells the music service to send the song again. */
    volatile int connections;

    private Hub(Context c) {
        context = c;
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
                        .put("found", pcs)
                        .put("pc", saved.getString("name", ""))
                        .put("sharing", sharing)
                        .put("mic", saved.getBoolean("mic", true))
                        .put("songAccess", MusicService.hasSongAccess(context))
                        .put("micAccess", MusicService.hasMicrophone(context))
                        .put("version", context.getPackageManager().getPackageInfo(context.getPackageName(), 0).versionName)
                        .toString());
            } catch (Exception e) {
                throw new IllegalStateException(e);
            }
        });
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
        while (true) {
            waitUntilWanted();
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
                if (e.forgotten) {
                    forget(e.getMessage());
                    continue;
                }
            } catch (IOException | RuntimeException e) {
                // Try again below.
            } finally {
                link = null;
            }
            if (connected()) lost = System.currentTimeMillis();
            if (!wanted()) {
                phase = "connecting";
                continue;
            }
            boolean brief = System.currentTimeMillis() - lost < 5000;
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
