package io.github.jni_high.probe;

import android.app.Activity;

public final class ProbeInfo {
    public static String describe(Activity activity, String greeting) {
        return greeting + " from " + activity.getPackageName();
    }
}
