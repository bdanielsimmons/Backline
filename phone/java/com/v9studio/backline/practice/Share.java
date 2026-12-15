package com.v9studio.backline.practice;

import android.app.Activity;
import android.content.Context;
import android.content.Intent;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.widget.Toast;
import java.io.File;

/**
 * Share > Backline: a YouTube video or an Instagram, TikTok or Facebook post shared from its app goes to Backline on
 * the computer this phone is linked with, which adds it (the Rust side: phone/src/pickup.rs `share`): over Wi-Fi at
 * home, over the relay away from it. Nothing shows but a line saying how it went, and you stay where you were. With no
 * connection the link waits on the phone, and Android tries again once there is one (Retry). The app's own library is
 * loaded here, as the app may not be running.
 */
public class Share extends Activity {
    static {
        System.loadLibrary("backline_phone");
    }

    /** The shared text's link sent, or kept: what to say, "1" in front while a link still waits, else "0". */
    static native String send(String text, String home, String files);

    @Override
    protected void onCreate(Bundle saved) {
        super.onCreate(saved);
        Intent in = getIntent();
        CharSequence t = in == null ? null : in.getCharSequenceExtra(Intent.EXTRA_TEXT);
        if (t == null) {
            finish();
            return;
        }
        final String text = t.toString();
        final Context app = getApplicationContext();
        final String home = getFilesDir().getPath();
        File ext = getExternalFilesDir(null);
        final String files = ext != null ? ext.getPath() : home;
        new Thread(new Runnable() {
            public void run() {
                String r;
                try {
                    r = send(text, home, files);
                } catch (Throwable e) {
                    r = "0Backline couldn't send it";
                }
                final String said = r == null || r.isEmpty() ? "0" : r;
                new Handler(Looper.getMainLooper()).post(new Runnable() {
                    public void run() {
                        Toast.makeText(app, said.substring(1), Toast.LENGTH_LONG).show();
                        if (said.charAt(0) == '1') Retry.schedule(app);
                        finish();
                    }
                });
            }
        }, "share").start();
    }
}
