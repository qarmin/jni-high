package io.github.jni_high.media;

import android.app.Activity;
import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.Service;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.content.pm.ServiceInfo;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.graphics.drawable.Icon;
import android.media.AudioAttributes;
import android.media.AudioFocusRequest;
import android.media.AudioManager;
import android.media.MediaMetadata;
import android.media.session.MediaSession;
import android.media.session.PlaybackState;
import android.os.Build;
import android.os.Handler;
import android.os.IBinder;
import android.os.Looper;
import android.os.SystemClock;
import android.util.Log;

/**
 * A foreground service of type mediaPlayback that holds a MediaSession and its notification while Rust plays the sound
 * in the same process. Rust sends the state with {@link #update} and hears the transport buttons, the audio focus and
 * the unplugging of the headphones through {@link #deliver}. The class lives in the application's own classes.dex
 * because the manifest names it.
 */
public final class MediaService extends Service {
    private static final String LOG_TAG = "jni-high-media";
    private static final String CHANNEL_ID = "jni_high_media";
    private static final String CHANNEL_NAME = "Playback";
    private static final int NOTIFICATION_ID = 0x6a68;
    private static final String ACTION_PREFIX = "io.github.jni_high.media.";
    private static final long SESSION_ACTIONS = PlaybackState.ACTION_PLAY | PlaybackState.ACTION_PAUSE
            | PlaybackState.ACTION_PLAY_PAUSE | PlaybackState.ACTION_SKIP_TO_NEXT
            | PlaybackState.ACTION_SKIP_TO_PREVIOUS | PlaybackState.ACTION_SEEK_TO | PlaybackState.ACTION_STOP;

    // The codes of an event for Rust, the same as `Event::from_code` in android/media.rs.
    private static final int EVENT_PLAY = 1;
    private static final int EVENT_PAUSE = 2;
    private static final int EVENT_NEXT = 3;
    private static final int EVENT_PREVIOUS = 4;
    private static final int EVENT_STOP = 5;
    private static final int EVENT_SEEK = 6;
    private static final int EVENT_FOCUS_LOST = 7;
    private static final int EVENT_FOCUS_GAINED = 8;
    private static final int EVENT_BECOMING_NOISY = 9;
    private static final int FOCUS_LOSS = 0;
    private static final int FOCUS_LOSS_TRANSIENT = 1;
    private static final int FOCUS_LOSS_DUCK = 2;

    private static final String[] ACTIONS = {"play", "pause", "next", "previous", "stop"};
    private static final int[] ACTION_EVENTS = {EVENT_PLAY, EVENT_PAUSE, EVENT_NEXT, EVENT_PREVIOUS, EVENT_STOP};

    // Registered by jni-high: `callback fn deliver`.
    private static native void deliver(int code, long arg);

    private static final Object LOCK = new Object();
    private static MediaService instance;
    private static State state = new State();

    private static final class State {
        String title = "";
        String artist = "";
        String album = "";
        boolean playing;
        long positionMs;
        long durationMs;
        Bitmap artwork;
    }

    private final Handler main = new Handler(Looper.getMainLooper());
    private MediaSession session;
    private AudioManager audio;
    private AudioFocusRequest focusRequest;
    private boolean hasFocus;
    private boolean foreground;
    private final BroadcastReceiver noisy = new BroadcastReceiver() {
        public void onReceive(Context context, Intent intent) {
            deliver(EVENT_BECOMING_NOISY, 0);
        }
    };

    /** Starts the service; call from the UI thread of a running activity. */
    public static void start(Activity activity) {
        activity.startForegroundService(new Intent(activity, MediaService.class));
    }

    public static void stop(Activity activity) {
        activity.stopService(new Intent(activity, MediaService.class));
    }

    /** Sets what the session and the notification show; safe to call before the service runs. */
    public static void update(String title, String artist, String album, boolean playing, long positionMs,
            long durationMs) {
        final MediaService service;
        synchronized (LOCK) {
            Bitmap artwork = state.artwork;
            state = new State();
            state.title = title;
            state.artist = artist;
            state.album = album;
            state.playing = playing;
            state.positionMs = positionMs;
            state.durationMs = durationMs;
            state.artwork = artwork;
            service = instance;
        }
        if (service != null) {
            service.main.post(service::refresh);
        }
    }

    /** The picture of the current track, from an image file; an empty path removes it. */
    public static void setArtwork(final String path) {
        new Thread(new Runnable() {
            public void run() {
                Bitmap bitmap = path.isEmpty() ? null : BitmapFactory.decodeFile(path);
                MediaService service;
                synchronized (LOCK) {
                    state.artwork = bitmap;
                    service = instance;
                }
                if (service != null) {
                    service.main.post(service::refresh);
                }
            }
        }).start();
    }

    @Override
    public void onCreate() {
        super.onCreate();
        audio = (AudioManager) getSystemService(Context.AUDIO_SERVICE);
        NotificationManager manager = (NotificationManager) getSystemService(Context.NOTIFICATION_SERVICE);
        manager.createNotificationChannel(
                new NotificationChannel(CHANNEL_ID, CHANNEL_NAME, NotificationManager.IMPORTANCE_LOW));
        session = new MediaSession(this, LOG_TAG);
        session.setCallback(new MediaSession.Callback() {
            public void onPlay() {
                deliver(EVENT_PLAY, 0);
            }

            public void onPause() {
                deliver(EVENT_PAUSE, 0);
            }

            public void onSkipToNext() {
                deliver(EVENT_NEXT, 0);
            }

            public void onSkipToPrevious() {
                deliver(EVENT_PREVIOUS, 0);
            }

            public void onStop() {
                deliver(EVENT_STOP, 0);
            }

            public void onSeekTo(long positionMs) {
                deliver(EVENT_SEEK, positionMs);
            }
        });
        session.setActive(true);
        registerReceiver(noisy, new IntentFilter(AudioManager.ACTION_AUDIO_BECOMING_NOISY),
                Build.VERSION.SDK_INT >= 33 ? Context.RECEIVER_NOT_EXPORTED : 0);
        synchronized (LOCK) {
            instance = this;
        }
    }

    @Override
    public int onStartCommand(Intent intent, int flags, int startId) {
        String action = intent == null ? null : intent.getAction();
        if (action != null && action.startsWith(ACTION_PREFIX)) {
            String name = action.substring(ACTION_PREFIX.length());
            for (int i = 0; i < ACTIONS.length; i++) {
                if (ACTIONS[i].equals(name)) {
                    deliver(ACTION_EVENTS[i], 0);
                }
            }
        }
        refresh();
        return START_NOT_STICKY;
    }

    @Override
    public IBinder onBind(Intent intent) {
        return null;
    }

    @Override
    public void onDestroy() {
        synchronized (LOCK) {
            instance = null;
        }
        unregisterReceiver(noisy);
        abandonFocus();
        session.setActive(false);
        session.release();
        super.onDestroy();
    }

    private void refresh() {
        State now;
        synchronized (LOCK) {
            now = state;
        }
        session.setMetadata(new MediaMetadata.Builder()
                .putString(MediaMetadata.METADATA_KEY_TITLE, now.title)
                .putString(MediaMetadata.METADATA_KEY_ARTIST, now.artist)
                .putString(MediaMetadata.METADATA_KEY_ALBUM, now.album)
                .putLong(MediaMetadata.METADATA_KEY_DURATION, now.durationMs)
                .putBitmap(MediaMetadata.METADATA_KEY_ALBUM_ART, now.artwork)
                .build());
        session.setPlaybackState(new PlaybackState.Builder()
                .setActions(SESSION_ACTIONS)
                .setState(now.playing ? PlaybackState.STATE_PLAYING : PlaybackState.STATE_PAUSED, now.positionMs,
                        now.playing ? 1.0f : 0.0f, SystemClock.elapsedRealtime())
                .build());
        if (now.playing) {
            requestFocus();
        }
        Notification notification = notification(now);
        if (!foreground) {
            if (Build.VERSION.SDK_INT >= 29) {
                startForeground(NOTIFICATION_ID, notification, ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK);
            } else {
                startForeground(NOTIFICATION_ID, notification);
            }
            foreground = true;
        } else {
            ((NotificationManager) getSystemService(Context.NOTIFICATION_SERVICE)).notify(NOTIFICATION_ID,
                    notification);
        }
    }

    private Notification notification(State now) {
        Notification.Builder builder = new Notification.Builder(this, CHANNEL_ID)
                .setSmallIcon(getApplicationInfo().icon != 0 ? getApplicationInfo().icon
                        : android.R.drawable.ic_media_play)
                .setContentTitle(now.title.isEmpty() ? getApplicationInfo().loadLabel(getPackageManager())
                        : now.title)
                .setContentText(now.artist)
                .setSubText(now.album)
                .setLargeIcon(now.artwork)
                .setVisibility(Notification.VISIBILITY_PUBLIC)
                .setOngoing(now.playing)
                .setShowWhen(false)
                .addAction(action("previous", android.R.drawable.ic_media_previous, "Previous"))
                .addAction(now.playing ? action("pause", android.R.drawable.ic_media_pause, "Pause")
                        : action("play", android.R.drawable.ic_media_play, "Play"))
                .addAction(action("next", android.R.drawable.ic_media_next, "Next"))
                .setStyle(new Notification.MediaStyle().setMediaSession(session.getSessionToken())
                        .setShowActionsInCompactView(0, 1, 2));
        Intent launch = getPackageManager().getLaunchIntentForPackage(getPackageName());
        if (launch != null) {
            builder.setContentIntent(PendingIntent.getActivity(this, 0, launch, PendingIntent.FLAG_IMMUTABLE));
        }
        return builder.build();
    }

    private Notification.Action action(String name, int icon, String title) {
        Intent intent = new Intent(this, MediaService.class).setAction(ACTION_PREFIX + name);
        PendingIntent pending = PendingIntent.getService(this, name.hashCode(), intent,
                PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT);
        return new Notification.Action.Builder(Icon.createWithResource("android", icon), title, pending).build();
    }

    private void requestFocus() {
        if (hasFocus) {
            return;
        }
        focusRequest = new AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN)
                .setAudioAttributes(new AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_MEDIA)
                        .setContentType(AudioAttributes.CONTENT_TYPE_MUSIC).build())
                .setOnAudioFocusChangeListener(new AudioManager.OnAudioFocusChangeListener() {
                    public void onAudioFocusChange(int change) {
                        switch (change) {
                            case AudioManager.AUDIOFOCUS_GAIN:
                                hasFocus = true;
                                deliver(EVENT_FOCUS_GAINED, 0);
                                break;
                            case AudioManager.AUDIOFOCUS_LOSS:
                                hasFocus = false;
                                deliver(EVENT_FOCUS_LOST, FOCUS_LOSS);
                                break;
                            case AudioManager.AUDIOFOCUS_LOSS_TRANSIENT:
                                deliver(EVENT_FOCUS_LOST, FOCUS_LOSS_TRANSIENT);
                                break;
                            case AudioManager.AUDIOFOCUS_LOSS_TRANSIENT_CAN_DUCK:
                                deliver(EVENT_FOCUS_LOST, FOCUS_LOSS_DUCK);
                                break;
                            default:
                                Log.w(LOG_TAG, "unknown focus change " + change);
                        }
                    }
                }, main)
                .build();
        hasFocus = audio.requestAudioFocus(focusRequest) == AudioManager.AUDIOFOCUS_REQUEST_GRANTED;
    }

    private void abandonFocus() {
        if (focusRequest != null) {
            audio.abandonAudioFocusRequest(focusRequest);
            focusRequest = null;
        }
        hasFocus = false;
    }
}
