package com.v9studio.backline.practice;

import android.app.job.JobInfo;
import android.app.job.JobParameters;
import android.app.job.JobScheduler;
import android.app.job.JobService;
import android.content.ComponentName;
import android.content.Context;
import java.io.File;

/**
 * Links shared to Backline with no connection: Android runs this once there is one, and again a while later (each time
 * a little longer) until they've gone, over Wi-Fi or the relay (the Rust side: phone/src/pickup.rs `send_waiting`).
 */
public class Retry extends JobService {
    static final int ID = 4701;

    static {
        System.loadLibrary("backline_phone");
    }

    /** The links waiting sent if the computer's around: true while any still wait. */
    static native boolean send(String home, String files);

    /** A try once there's a connection (one at a time: a second share while one waits changes nothing). */
    static void schedule(Context c) {
        schedule(c, 0);
    }

    /** The same, not before `after` ms (a share's own try may still be going: this one finds nothing waiting then). */
    static void schedule(Context c, long after) {
        try {
            JobScheduler js = (JobScheduler) c.getSystemService(Context.JOB_SCHEDULER_SERVICE);
            if (js == null || js.getPendingJob(ID) != null) return;
            JobInfo job = new JobInfo.Builder(ID, new ComponentName(c, Retry.class))
                    .setRequiredNetworkType(JobInfo.NETWORK_TYPE_ANY)
                    .setBackoffCriteria(15 * 60 * 1000L, JobInfo.BACKOFF_POLICY_LINEAR)
                    .setMinimumLatency(after)
                    .build();
            js.schedule(job);
        } catch (Throwable t) {
            android.util.Log.w("Backline", "retry: " + t);
        }
    }

    @Override
    public boolean onStartJob(final JobParameters params) {
        final String home = getFilesDir().getPath();
        File ext = getExternalFilesDir(null);
        final String files = ext != null ? ext.getPath() : home;
        new Thread(new Runnable() {
            public void run() {
                boolean waiting;
                try {
                    waiting = send(home, files);
                } catch (Throwable e) {
                    waiting = false;
                }
                jobFinished(params, waiting);
            }
        }, "retry").start();
        return true;
    }

    @Override
    public boolean onStopJob(JobParameters params) {
        return true;
    }
}
