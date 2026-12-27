package com.lifespansoftware.songlight;

import android.service.notification.NotificationListenerService;

/** Exists so the person can allow SongLight to see the current song. It reads no notifications. */
public final class SongAccess extends NotificationListenerService {}
