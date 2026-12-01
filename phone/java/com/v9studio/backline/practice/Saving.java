package com.v9studio.backline.practice;

import android.app.Service;
import android.content.Intent;
import android.content.pm.ServiceInfo;
import android.os.Build;
import android.os.IBinder;

/**
 * Keeps Backline's downloads going when it's out of sight (a song from YouTube, songs copied from the computer): Android
 * cuts an app's network soon after it leaves the screen unless a service of it is in front, with a notification
 * (Bridge.working). It ends itself (end()), never stopped from outside before it's in front: that crashes the app.
 */
public class Saving extends Service {
    static final int ID = 8;
    /** The service while it runs (only touched on the main thread). */
    static Saving on;

    @Override
    public int onStartCommand(Intent intent, int flags, int startId) {
        try {
            if (Build.VERSION.SDK_INT >= 29) {
                startForeground(ID, Bridge.workNote(this), ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC);
            } else {
                startForeground(ID, Bridge.workNote(this));
            }
        } catch (Throwable t) {
            android.util.Log.w("Backline", "saving: " + t);
        }
        on = this;
        // (the downloads were over before it got here)
        if (!Bridge.workOn) end();
        return START_NOT_STICKY;
    }

    void end() {
        on = null;
        stopForeground(STOP_FOREGROUND_REMOVE);
        stopSelf();
    }

    /** Android 15's daily limit for this kind of service (hours): ended, the download goes on while it can. */
    public void onTimeout(int startId, int type) {
        end();
    }

    @Override
    public void onTaskRemoved(Intent rootIntent) {
        end();
    }

    @Override
    public IBinder onBind(Intent intent) {
        return null;
    }
}
