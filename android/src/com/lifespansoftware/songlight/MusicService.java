package com.lifespansoftware.songlight;

import android.Manifest;
import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.Service;
import android.content.ComponentName;
import android.content.Context;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.content.pm.ServiceInfo;
import android.graphics.Bitmap;
import android.media.AudioFormat;
import android.media.AudioRecord;
import android.media.MediaMetadata;
import android.media.MediaRecorder;
import android.media.session.MediaController;
import android.media.session.MediaSessionManager;
import android.media.session.PlaybackState;
import android.os.Build;
import android.os.IBinder;
import android.os.PowerManager;
import android.provider.Settings;
import android.util.Base64;
import java.io.ByteArrayOutputStream;
import java.util.List;
import java.util.Locale;
import org.json.JSONException;
import org.json.JSONObject;

/** Sends the song playing on this phone, and its beat, to the PC. Keeps going with the screen off. */
public final class MusicService extends Service {
    private static final String CHANNEL = "music";
    private volatile boolean running;
    private volatile boolean listening;
    private PowerManager.WakeLock awake;

    static boolean hasSongAccess(Context c) {
        String on = Settings.Secure.getString(c.getContentResolver(), "enabled_notification_listeners");
        return on != null && on.contains(new ComponentName(c, SongAccess.class).flattenToString());
    }

    static boolean hasMicrophone(Context c) {
        return c.checkSelfPermission(Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED;
    }

    static void start(Context c) {
        c.startForegroundService(new Intent(c, MusicService.class));
    }

    static void stop(Context c) {
        c.stopService(new Intent(c, MusicService.class));
    }

    @Override
    public IBinder onBind(Intent i) {
        return null;
    }

    @Override
    public int onStartCommand(Intent i, int flags, int startId) {
        Hub hub = Hub.get(this);
        if (i != null && "stop".equals(i.getAction())) {
            stopSelf();
            return START_NOT_STICKY;
        }
        boolean mic = hub.saved.getBoolean("mic", true) && hasMicrophone(this);
        NotificationManager nm = getSystemService(NotificationManager.class);
        nm.createNotificationChannel(new NotificationChannel(CHANNEL, "Following your music", NotificationManager.IMPORTANCE_LOW));
        int fixed = PendingIntent.FLAG_IMMUTABLE;
        PendingIntent open = PendingIntent.getActivity(this, 0, new Intent(this, MainActivity.class), fixed);
        PendingIntent stop = PendingIntent.getService(this, 1, new Intent(this, MusicService.class).setAction("stop"), fixed);
        Notification n = new Notification.Builder(this, CHANNEL)
                .setSmallIcon(R.drawable.note)
                .setContentTitle("Lights are following this phone")
                .setContentText(mic ? "Listening for the beat with the microphone" : "Using the song's colours")
                .setContentIntent(open)
                .setOngoing(true)
                .addAction(new Notification.Action.Builder(null, "Stop", stop).build())
                .build();
        try {
            if (Build.VERSION.SDK_INT >= 29) {
                int type = ServiceInfo.FOREGROUND_SERVICE_TYPE_CONNECTED_DEVICE;
                if (mic && Build.VERSION.SDK_INT >= 30) type |= ServiceInfo.FOREGROUND_SERVICE_TYPE_MICROPHONE;
                startForeground(1, n, type);
            } else {
                startForeground(1, n);
            }
        } catch (RuntimeException e) {
            // Android refused, for example because the app was no longer on screen.
            Errors.note("Music", "Android didn't allow sharing (" + Errors.describe(e) + ")", "");
            stopSelf();
            return START_NOT_STICKY;
        }
        listening = mic;
        if (!running) {
            running = true;
            awake = getSystemService(PowerManager.class).newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "SongLight:music");
            awake.acquire(12 * 3600 * 1000L);
            hub.setSharing(true);
            new Thread(this::followSongs, "songlight-songs").start();
            new Thread(this::followBeat, "songlight-beat").start();
        }
        return START_NOT_STICKY;
    }

    @Override
    public void onDestroy() {
        running = false;
        if (awake != null && awake.isHeld()) awake.release();
        Hub.get(this).setSharing(false);
    }

    private void followSongs() {
        Hub hub = Hub.get(this);
        String last = "";
        int lastConnection = -1;
        while (running) {
            try {
                JSONObject song = hasSongAccess(this) ? song() : null;
                String now = song == null ? "" : song.toString();
                if (hub.connected() && (!now.equals(last) || hub.connections != lastConnection)) {
                    hub.send(song == null ? "{\"t\":\"quiet\"}" : now);
                    last = now;
                    lastConnection = hub.connections;
                }
            } catch (JSONException | RuntimeException e) {
                // The player closed halfway through. Look again next time.
                Errors.note("Music", "Couldn't read the song (" + Errors.describe(e) + ")", "");
            }
            sleep(600);
        }
    }

    /** The player on this phone that the lights follow. */
    private static MediaController player(Context context) {
        MediaSessionManager m = context.getSystemService(MediaSessionManager.class);
        List<MediaController> all = m.getActiveSessions(new ComponentName(context, SongAccess.class));
        MediaController best = null;
        for (MediaController c : all) {
            if (c.getMetadata() == null || text(c.getMetadata(), MediaMetadata.METADATA_KEY_TITLE).isEmpty()) continue;
            if (best == null || (playing(c) && !playing(best))) best = c;
        }
        return best;
    }

    /** Presses a button on that player. */
    static void press(Context context, String button) {
        try {
            MediaController c = hasSongAccess(context) ? player(context) : null;
            if (c == null) return;
            MediaController.TransportControls t = c.getTransportControls();
            if (button.equals("Next")) t.skipToNext();
            else if (button.equals("Back")) t.skipToPrevious();
            else if (playing(c)) t.pause();
            else t.play();
        } catch (RuntimeException e) {
            // The player closed just then.
        }
    }

    private JSONObject song() throws JSONException {
        MediaController best = player(this);
        if (best == null) return null;
        MediaMetadata d = best.getMetadata();
        String artist = text(d, MediaMetadata.METADATA_KEY_ARTIST);
        if (artist.isEmpty()) artist = text(d, MediaMetadata.METADATA_KEY_ALBUM_ARTIST);
        JSONObject o = new JSONObject().put("t", "song")
                .put("title", text(d, MediaMetadata.METADATA_KEY_TITLE))
                .put("artist", artist)
                .put("player", name(best.getPackageName()))
                .put("playing", playing(best));
        Bitmap b = d.getBitmap(MediaMetadata.METADATA_KEY_ALBUM_ART);
        if (b == null) b = d.getBitmap(MediaMetadata.METADATA_KEY_ART);
        if (b == null) b = d.getBitmap(MediaMetadata.METADATA_KEY_DISPLAY_ICON);
        if (b != null) o.put("cover", small(b));
        return o;
    }

    private static boolean playing(MediaController c) {
        PlaybackState s = c.getPlaybackState();
        return s != null && s.getState() == PlaybackState.STATE_PLAYING;
    }

    private static String text(MediaMetadata d, String key) {
        CharSequence s = d.getText(key);
        return s == null ? "" : s.toString();
    }

    private String name(String app) {
        try {
            PackageManager p = getPackageManager();
            return p.getApplicationLabel(p.getApplicationInfo(app, 0)).toString();
        } catch (PackageManager.NameNotFoundException e) {
            return "Music";
        }
    }

    private static String small(Bitmap b) {
        Bitmap s = Bitmap.createScaledBitmap(b, 160, 160, true);
        ByteArrayOutputStream out = new ByteArrayOutputStream();
        s.compress(Bitmap.CompressFormat.JPEG, 80, out);
        return Base64.encodeToString(out.toByteArray(), Base64.NO_WRAP);
    }

    /** The sound is turned into loudness numbers here and thrown away. */
    private void followBeat() {
        Hub hub = Hub.get(this);
        while (running) {
            if (!listening) {
                sleep(500);
                continue;
            }
            AudioRecord r = null;
            try {
                int size = Math.max(6400, AudioRecord.getMinBufferSize(Envelope.RATE, AudioFormat.CHANNEL_IN_MONO, AudioFormat.ENCODING_PCM_16BIT));
                // This source leaves the loudness alone, which the beat needs.
                r = new AudioRecord(MediaRecorder.AudioSource.VOICE_RECOGNITION, Envelope.RATE, AudioFormat.CHANNEL_IN_MONO, AudioFormat.ENCODING_PCM_16BIT, size);
                if (r.getState() != AudioRecord.STATE_INITIALIZED) throw new IllegalStateException("No microphone");
                r.startRecording();
                StringBuilder v = new StringBuilder();
                Envelope e = new Envelope((low, all) -> v.append(v.length() == 0 ? "" : ",").append(String.format(Locale.ROOT, "[%.5f,%.5f]", low, all)));
                short[] b = new short[Envelope.RATE / 50];
                while (running && listening) {
                    int n = r.read(b, 0, b.length);
                    if (n < 0) throw new IllegalStateException("Microphone stopped");
                    e.push(b, n);
                    if (v.length() > 0) hub.send("{\"t\":\"beat\",\"v\":[" + v + "]}");
                    v.setLength(0);
                }
            } catch (RuntimeException e) {
                // Another app may have the microphone. Try again shortly.
                Errors.note("Microphone", Errors.describe(e), "");
                sleep(3000);
            } finally {
                if (r != null) r.release();
            }
        }
    }

    private static void sleep(long ms) {
        try {
            Thread.sleep(ms);
        } catch (InterruptedException e) {
            Thread.currentThread().interrupt();
        }
    }
}
