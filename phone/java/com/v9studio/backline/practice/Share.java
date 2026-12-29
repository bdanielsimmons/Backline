package com.v9studio.backline.practice;

import android.app.Activity;
import android.content.ClipData;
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
 * home, over the relay away from it. Nothing shows but a line saying how it went, and you stay where you were: this
 * screen goes once it's sent, or after 2 seconds with the sending going on behind. With no connection the link waits on the phone, and Android tries
 * again once there is one (Retry). It runs in a process of its own (":share", build_apk.sh), so the app itself being
 * busy or stuck never holds a share up; the app's library is loaded here.
 */
public class Share extends Activity {
    static {
        System.loadLibrary("backline_phone");
    }

    /** The shared text's link sent, or kept: what to say, "1" in front while a link still waits, else "0". */
    static native String send(String text, String home, String files);

    /** What was shared: its text, else the text or address of what came with it (apps put a link in either). */
    static String sharedText(Intent in) {
        if (in == null) return null;
        CharSequence t = in.getCharSequenceExtra(Intent.EXTRA_TEXT);
        if (t != null && t.length() > 0) return t.toString();
        ClipData clip = in.getClipData();
        if (clip != null) {
            for (int i = 0; i < clip.getItemCount(); i++) {
                ClipData.Item it = clip.getItemAt(i);
                if (it.getText() != null && it.getText().length() > 0) return it.getText().toString();
                if (it.getUri() != null && it.getUri().toString().startsWith("http")) return it.getUri().toString();
            }
        }
        if (in.getDataString() != null && in.getDataString().startsWith("http")) return in.getDataString();
        CharSequence s = in.getCharSequenceExtra(Intent.EXTRA_SUBJECT);
        return s != null && s.toString().contains("http") ? s.toString() : null;
    }

    @Override
    protected void onCreate(Bundle saved) {
        super.onCreate(saved);
        final Context app = getApplicationContext();
        final String text = sharedText(getIntent());
        if (text == null) {
            Toast.makeText(app, "Backline didn't get a link from that app", Toast.LENGTH_LONG).show();
            finish();
            return;
        }
        final String home = getFilesDir().getPath();
        File ext = getExternalFilesDir(null);
        final String files = ext != null ? ext.getPath() : home;
        // (a try of Android's own half a minute on, in case this one is held up: Android pauses a process with nothing
        // on screen after a few seconds; it finds nothing waiting once this one has gone)
        Retry.schedule(app, 30 * 1000L);
        final Handler main = new Handler(Looper.getMainLooper());
        new Thread(new Runnable() {
            public void run() {
                String r;
                try {
                    r = send(text, home, files);
                } catch (Throwable e) {
                    r = "0Backline couldn't send it";
                }
                final String said = r == null || r.isEmpty() ? "0" : r;
                main.post(new Runnable() {
                    public void run() {
                        if (said.length() > 1) Toast.makeText(app, said.substring(1), Toast.LENGTH_LONG).show();
                        if (said.charAt(0) == '1') Retry.schedule(app);
                        if (!isFinishing()) finish();
                    }
                });
            }
        }, "share").start();
        // (the app you shared from is yours again within 2 seconds whatever happens: a slow send goes on behind, and
        // the line saying how it went comes when it's sent)
        main.postDelayed(new Runnable() {
            public void run() {
                if (!isFinishing()) finish();
            }
        }, 2000);
    }
}
