package io.github.jni_high;

import android.app.Activity;
import android.app.Fragment;
import android.app.FragmentManager;
import android.content.Intent;
import android.os.Handler;
import android.os.Looper;
import android.util.Log;

/**
 * A fragment without a view that hands the results of started activities and permission dialogs to Rust, for an
 * activity with no Java code of its own (NativeActivity). It exists only while one request is open.
 */
public final class ResultFragment extends Fragment {
    private static final String TAG = "io.github.jni_high.ResultFragment";
    private static final String LOG_TAG = "jni-high";
    private static final String SEPARATOR = "\n";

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
        String uri = data == null || data.getData() == null ? null : data.getData().toString();
        deliverActivity(requestCode, resultCode == Activity.RESULT_OK, uri);
        detach();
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
