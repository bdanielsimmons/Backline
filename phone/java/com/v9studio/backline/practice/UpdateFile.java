package com.v9studio.backline.practice;

import android.content.ContentProvider;
import android.content.ContentValues;
import android.database.Cursor;
import android.database.MatrixCursor;
import android.net.Uri;
import android.os.ParcelFileDescriptor;
import android.provider.OpenableColumns;

import java.io.File;
import java.io.FileNotFoundException;

/**
 * A new version of the app, handed to Android's installer: the app downloads it to its own files (update.apk, see
 * phone/src/updates.rs) and the installer reads it from here (content://com.v9studio.backline.practice.update/update.apk),
 * since Android lets no app read another's files by their path. Read-only, the one file, and only for whoever the app
 * hands it to (not exported; Bridge.install grants the installer a read).
 */
public class UpdateFile extends ContentProvider {
    static final String NAME = "update.apk";
    static final String TYPE = "application/vnd.android.package-archive";

    @Override
    public boolean onCreate() {
        return true;
    }

    File file() {
        return new File(getContext().getFilesDir(), NAME);
    }

    @Override
    public String getType(Uri uri) {
        return TYPE;
    }

    @Override
    public ParcelFileDescriptor openFile(Uri uri, String mode) throws FileNotFoundException {
        if (!NAME.equals(uri.getLastPathSegment()) || !"r".equals(mode)) throw new FileNotFoundException(uri.toString());
        return ParcelFileDescriptor.open(file(), ParcelFileDescriptor.MODE_READ_ONLY);
    }

    /** Its name and size (what the installer may ask before it reads it). */
    @Override
    public Cursor query(Uri uri, String[] projection, String selection, String[] args, String sort) {
        MatrixCursor c = new MatrixCursor(new String[]{OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE});
        File f = file();
        if (NAME.equals(uri.getLastPathSegment()) && f.exists()) c.addRow(new Object[]{"backline-phone.apk", f.length()});
        return c;
    }

    @Override
    public Uri insert(Uri uri, ContentValues values) {
        return null;
    }

    @Override
    public int delete(Uri uri, String selection, String[] args) {
        return 0;
    }

    @Override
    public int update(Uri uri, ContentValues values, String selection, String[] args) {
        return 0;
    }
}
