package app.omnitill;

import android.content.ContentProvider;
import android.content.ContentResolver;
import android.content.ContentValues;
import android.content.Context;
import android.database.Cursor;
import android.database.MatrixCursor;
import android.net.Uri;
import android.os.ParcelFileDescriptor;
import android.provider.OpenableColumns;

import java.io.File;
import java.io.FileNotFoundException;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;

/**
 * Hands the page a private copy of the photo that was picked.
 *
 * Some WebView versions cannot read what the Android 13 and 14 photo picker returns (the page gets the file's name and
 * size, then "NotFoundError" when it reads it). A copy in the app's own cache, served from here, reads everywhere.
 * Not exported: only this app can open it.
 */
public final class PickedPhoto extends ContentProvider {
    static final String AUTHORITY = "app.omnitill.picked";
    private static final long MAX = 30L * 1024 * 1024; // the app refuses larger photos anyway

    /** Copies the picked photo. Runs off the main thread. Returns null when it cannot be read. */
    static Uri copy(Context c, Uri picked) {
        File dir = new File(c.getCacheDir(), "picked");
        File[] old = dir.listFiles();
        if (old != null) for (File f : old) f.delete(); // only the newest photo is ever needed
        if (!dir.isDirectory() && !dir.mkdirs()) return null;
        String type = c.getContentResolver().getType(picked);
        String ext = "image/png".equals(type) ? "png" : "image/webp".equals(type) ? "webp" : "image/gif".equals(type) ? "gif" : "jpg";
        File out = new File(dir, "photo-" + System.currentTimeMillis() + "." + ext);
        long n = 0;
        try (InputStream in = c.getContentResolver().openInputStream(picked); OutputStream o = new FileOutputStream(out)) {
            if (in == null) return null;
            byte[] part = new byte[64 * 1024];
            for (int r; (r = in.read(part)) > 0; ) {
                n += r;
                if (n > MAX) return null;
                o.write(part, 0, r);
            }
        } catch (IOException | SecurityException e) {
            return null;
        }
        return new Uri.Builder().scheme(ContentResolver.SCHEME_CONTENT).authority(AUTHORITY).appendPath(out.getName()).build();
    }

    private File file(Uri uri) throws FileNotFoundException {
        String name = uri.getLastPathSegment();
        if (name == null || name.contains("/") || name.startsWith(".")) throw new FileNotFoundException();
        File f = new File(new File(getContext().getCacheDir(), "picked"), name);
        if (!f.isFile()) throw new FileNotFoundException();
        return f;
    }

    @Override
    public boolean onCreate() {
        return true;
    }

    @Override
    public ParcelFileDescriptor openFile(Uri uri, String mode) throws FileNotFoundException {
        if (!"r".equals(mode)) throw new FileNotFoundException("read only");
        return ParcelFileDescriptor.open(file(uri), ParcelFileDescriptor.MODE_READ_ONLY);
    }

    @Override
    public String getType(Uri uri) {
        String name = uri.getLastPathSegment();
        if (name == null) return null;
        if (name.endsWith(".png")) return "image/png";
        if (name.endsWith(".webp")) return "image/webp";
        if (name.endsWith(".gif")) return "image/gif";
        return "image/jpeg";
    }

    @Override
    public Cursor query(Uri uri, String[] columns, String selection, String[] args, String order) {
        File f;
        try {
            f = file(uri);
        } catch (FileNotFoundException e) {
            return null;
        }
        String[] cols = columns != null ? columns : new String[] {OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE};
        MatrixCursor c = new MatrixCursor(cols, 1);
        Object[] row = new Object[cols.length];
        for (int i = 0; i < cols.length; i++) {
            if (OpenableColumns.DISPLAY_NAME.equals(cols[i])) row[i] = f.getName();
            else if (OpenableColumns.SIZE.equals(cols[i])) row[i] = f.length();
        }
        c.addRow(row);
        return c;
    }

    @Override
    public Uri insert(Uri uri, ContentValues values) {
        throw new UnsupportedOperationException();
    }

    @Override
    public int delete(Uri uri, String selection, String[] args) {
        throw new UnsupportedOperationException();
    }

    @Override
    public int update(Uri uri, ContentValues values, String selection, String[] args) {
        throw new UnsupportedOperationException();
    }
}
