package io.github.jni_high;

import android.app.Activity;
import android.app.Fragment;
import android.app.FragmentManager;
import android.content.ClipData;
import android.content.ContentResolver;
import android.content.Intent;
import android.database.Cursor;
import android.net.Uri;
import android.provider.OpenableColumns;
import android.os.Handler;
import android.os.Looper;
import android.util.Log;

import java.io.File;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;

/**
 * A fragment without a view that hands the results of started activities and permission dialogs to Rust, for an
 * activity with no Java code of its own (NativeActivity). It exists only while one request is open.
 */
public final class ResultFragment extends Fragment {
    private static final String TAG = "io.github.jni_high.ResultFragment";
    private static final String LOG_TAG = "jni-high";
    private static final String SEPARATOR = "\n";
    private static final int COPY_BUFFER = 64 * 1024;

    // Registered by jni-high: `callback fn deliver_activity` and `callback fn deliver_permissions`.
    private static native void deliverActivity(int requestCode, boolean ok, String uri);

    private static native void deliverPermissions(int requestCode, String answers);

    private static ResultFragment attached(Activity activity) {
        FragmentManager manager = activity.getFragmentManager();
        ResultFragment fragment = (ResultFragment) manager.findFragmentByTag(TAG);
        if (fragment == null) {
            fragment = new ResultFragment();
            manager.beginTransaction().add(fragment, TAG).commitNowAllowingStateLoss();
        }
        return fragment;
    }

    public static void launchAction(final Activity activity, final String action, final int requestCode) {
        new Handler(Looper.getMainLooper()).post(new Runnable() {
            public void run() {
                try {
                    attached(activity).startActivityForResult(new Intent(action), requestCode);
                } catch (RuntimeException error) {
                    Log.e(LOG_TAG, "launch failed", error);
                    deliverActivity(requestCode, false, null);
                }
            }
        });
    }

    public static void launchPick(final Activity activity, final String mimeType, final boolean multiple, final int requestCode) {
        new Handler(Looper.getMainLooper()).post(new Runnable() {
            public void run() {
                try {
                    Intent intent = new Intent(Intent.ACTION_OPEN_DOCUMENT);
                    intent.addCategory(Intent.CATEGORY_OPENABLE);
                    intent.setType(mimeType);
                    intent.putExtra(Intent.EXTRA_ALLOW_MULTIPLE, multiple);
                    attached(activity).startActivityForResult(intent, requestCode);
                } catch (RuntimeException error) {
                    Log.e(LOG_TAG, "pick failed", error);
                    deliverActivity(requestCode, false, null);
                }
            }
        });
    }

    /** Copies the document behind a content address into `directory` under its display name; returns the path. */
    public static String copyToDirectory(Activity activity, String address, String directory) throws IOException {
        Uri uri = Uri.parse(address);
        ContentResolver resolver = activity.getContentResolver();
        File folder = new File(directory);
        if (!folder.isDirectory() && !folder.mkdirs()) {
            throw new IOException("cannot create " + directory);
        }
        File target = uniqueFile(folder, displayName(resolver, uri));
        InputStream input = resolver.openInputStream(uri);
        if (input == null) {
            throw new IOException("no stream for " + address);
        }
        try {
            OutputStream output = new FileOutputStream(target);
            try {
                byte[] buffer = new byte[COPY_BUFFER];
                int read;
                while ((read = input.read(buffer)) > 0) {
                    output.write(buffer, 0, read);
                }
            } finally {
                output.close();
            }
        } finally {
            input.close();
        }
        return target.getAbsolutePath();
    }

    private static String displayName(ContentResolver resolver, Uri uri) {
        String name = null;
        Cursor cursor = resolver.query(uri, new String[] {OpenableColumns.DISPLAY_NAME}, null, null, null);
        if (cursor != null) {
            try {
                if (cursor.moveToFirst() && !cursor.isNull(0)) {
                    name = cursor.getString(0);
                }
            } finally {
                cursor.close();
            }
        }
        if (name == null) {
            name = uri.getLastPathSegment();
        }
        name = name == null ? "" : name.replace('/', '_').replace('\\', '_');
        return name.isEmpty() || name.equals("..") || name.equals(".") ? "document" : name;
    }

    private static File uniqueFile(File folder, String name) {
        File candidate = new File(folder, name);
        int dot = name.lastIndexOf('.');
        String stem = dot > 0 ? name.substring(0, dot) : name;
        String extension = dot > 0 ? name.substring(dot) : "";
        for (int number = 1; candidate.exists(); number++) {
            candidate = new File(folder, stem + " (" + number + ")" + extension);
        }
        return candidate;
    }

    public static void askPermissions(final Activity activity, final String names, final int requestCode) {
        new Handler(Looper.getMainLooper()).post(new Runnable() {
            public void run() {
                try {
                    attached(activity).requestPermissions(names.split(SEPARATOR), requestCode);
                } catch (RuntimeException error) {
                    Log.e(LOG_TAG, "permission request failed", error);
                    deliverPermissions(requestCode, "");
                }
            }
        });
    }

    @Override
    public void onActivityResult(int requestCode, int resultCode, Intent data) {
        String uri = addresses(data);
        deliverActivity(requestCode, resultCode == Activity.RESULT_OK, uri);
        detach();
    }

    // Every chosen document, one address per line: a multiple choice comes as ClipData, a single one as data.
    private static String addresses(Intent data) {
        if (data == null) {
            return null;
        }
        StringBuilder all = new StringBuilder();
        ClipData clip = data.getClipData();
        if (clip != null) {
            for (int index = 0; index < clip.getItemCount(); index++) {
                Uri uri = clip.getItemAt(index).getUri();
                if (uri != null) {
                    all.append(all.length() > 0 ? SEPARATOR : "").append(uri);
                }
            }
        }
        if (all.length() == 0 && data.getData() != null) {
            all.append(data.getData());
        }
        return all.length() == 0 ? null : all.toString();
    }

    @Override
    public void onRequestPermissionsResult(int requestCode, String[] permissions, int[] results) {
        StringBuilder answers = new StringBuilder();
        for (int index = 0; index < permissions.length; index++) {
            if (index > 0) {
                answers.append(SEPARATOR);
            }
            answers.append(permissions[index]).append('=').append(results[index] == 0 ? '1' : '0');
        }
        deliverPermissions(requestCode, answers.toString());
        detach();
    }

    // A fragment that outlived its request could not be recreated by the system after the process died: the loader of the app does not know this class.
    private void detach() {
        getFragmentManager().beginTransaction().remove(this).commitAllowingStateLoss();
    }
}
