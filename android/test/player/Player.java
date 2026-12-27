package songlight.testplayer;

import android.app.Activity;
import android.content.Intent;
import android.graphics.Bitmap;
import android.media.MediaMetadata;
import android.media.session.MediaSession;
import android.media.session.PlaybackState;
import android.os.Bundle;

/** Claims to play a song with a plain cover: --es title X --ei colour N */
public final class Player extends Activity {
    private MediaSession session;

    @Override
    protected void onCreate(Bundle b) {
        super.onCreate(b);
        session = new MediaSession(this, "test");
        session.setActive(true);
        onNewIntent(getIntent());
    }

    @Override
    protected void onNewIntent(Intent i) {
        String title = i.getStringExtra("title");
        Bitmap cover = Bitmap.createBitmap(400, 400, Bitmap.Config.ARGB_8888);
        cover.eraseColor(i.getIntExtra("colour", 0xFFFF0000));
        session.setMetadata(new MediaMetadata.Builder()
                .putString(MediaMetadata.METADATA_KEY_TITLE, title == null ? "Untitled" : title)
                .putString(MediaMetadata.METADATA_KEY_ARTIST, "Test Artist")
                .putBitmap(MediaMetadata.METADATA_KEY_ALBUM_ART, cover)
                .build());
        session.setPlaybackState(new PlaybackState.Builder().setState(PlaybackState.STATE_PLAYING, 0, 1f).build());
    }
}
