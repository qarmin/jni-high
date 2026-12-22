package io.github.jni_high;

import android.app.Activity;
import android.content.Context;
import android.os.Handler;
import android.os.Looper;
import android.text.Editable;
import android.text.Selection;
import android.text.SpannableStringBuilder;
import android.view.KeyEvent;
import android.view.View;
import android.view.ViewGroup;
import android.view.inputmethod.BaseInputConnection;
import android.view.inputmethod.EditorInfo;
import android.view.inputmethod.InputConnection;
import android.view.inputmethod.InputMethodManager;
import android.widget.FrameLayout;

/**
 * An input method connection for an activity with no Java code of its own (NativeActivity has none: a soft keyboard
 * that composes text, such as Gboard, delivers nothing to it). A one pixel view takes the focus while a text field of
 * the app has it; what the keyboard does to the text reaches Rust through {@link #deliver}, and the app's own text
 * and selection go back with {@link #update}, so the keyboard sees the field it types into.
 */
public final class TextInput {
    static final int COMMIT = 0;
    static final int COMPOSING = 1;
    static final int FINISH = 2;
    static final int DELETE = 3;
    static final int KEY = 4;
    static final int ACTION = 5;
    static final int SELECT = 6;
    static final int REGION = 7;

    private static final String LOG_TAG = "jni-high";
    private static final Handler MAIN = new Handler(Looper.getMainLooper());
    private static final SpannableStringBuilder TEXT = new SpannableStringBuilder();

    private static ImeView view;
    private static Connection connection;
    // Events sent to Rust; the app answers with how many it has processed, and the state it sends is taken only then.
    private static long sent;
    private static int lastStart = -1;
    private static int lastEnd = -1;
    private static int lastComposeStart = -1;
    private static int lastComposeEnd = -1;
    private static int inputType;
    private static int imeAction;

    // Registered by jni-high: `callback fn deliver`.
    private static native void deliver(int kind, String text, int first, int second);

    private static void send(int kind, String text, int first, int second) {
        sent++;
        deliver(kind, text, first, second);
    }

    private static InputMethodManager manager(Activity activity) {
        return (InputMethodManager) activity.getSystemService(Context.INPUT_METHOD_SERVICE);
    }

    private static void apply(String text, int start, int end, int composeStart, int composeEnd) {
        if (!TEXT.toString().equals(text)) {
            TEXT.replace(0, TEXT.length(), text);
        }
        int length = TEXT.length();
        start = Math.max(0, Math.min(start, length));
        end = Math.max(0, Math.min(end, length));
        Selection.setSelection(TEXT, start, end);
        BaseInputConnection.removeComposingSpans(TEXT);
        if (composeStart >= 0 && composeEnd >= composeStart && composeEnd <= length) {
            if (connection != null) {
                connection.markComposing(composeStart, composeEnd);
            }
        }
    }

    /** Starts typing into a text field: the keyboard shows and talks to the field with this text and selection. */
    public static void show(final Activity activity, final String text, final int start, final int end,
            final int composeStart, final int composeEnd, final int type, final int action, final long processed) {
        MAIN.post(new Runnable() {
            public void run() {
                try {
                    inputType = type;
                    imeAction = action;
                    boolean fresh = view == null;
                    if (fresh) {
                        view = new ImeView(activity);
                        ((ViewGroup) activity.findViewById(android.R.id.content)).addView(view, new FrameLayout.LayoutParams(1, 1));
                    }
                    sent = processed;
                    apply(text, start, end, composeStart, composeEnd);
                    lastStart = start;
                    lastEnd = end;
                    lastComposeStart = composeStart;
                    lastComposeEnd = composeEnd;
                    view.requestFocus();
                    InputMethodManager imm = manager(activity);
                    imm.restartInput(view);
                    imm.showSoftInput(view, 0);
                } catch (RuntimeException error) {
                    android.util.Log.e(LOG_TAG, "text input show failed", error);
                }
            }
        });
    }

    /** The text, selection and composing range of the app's field, when the app has processed every event sent. */
    public static void update(final Activity activity, final String text, final int start, final int end,
            final int composeStart, final int composeEnd, final long processed) {
        MAIN.post(new Runnable() {
            public void run() {
                if (view == null || processed != sent) {
                    return;
                }
                try {
                    apply(text, start, end, composeStart, composeEnd);
                    if (start != lastStart || end != lastEnd || composeStart != lastComposeStart || composeEnd != lastComposeEnd) {
                        lastStart = start;
                        lastEnd = end;
                        lastComposeStart = composeStart;
                        lastComposeEnd = composeEnd;
                        manager(activity).updateSelection(view, start, end, composeStart, composeEnd);
                    }
                } catch (RuntimeException error) {
                    android.util.Log.e(LOG_TAG, "text input update failed", error);
                }
            }
        });
    }

    /** The field lost the focus: the keyboard goes away. */
    public static void hide(final Activity activity) {
        MAIN.post(new Runnable() {
            public void run() {
                if (view == null) {
                    return;
                }
                InputMethodManager manager = manager(activity);
                manager.hideSoftInputFromWindow(view.getWindowToken(), 0);
                // The window's own token as well: some keyboards ignore the token of a one pixel view.
                manager.hideSoftInputFromWindow(activity.getWindow().getDecorView().getWindowToken(), 0);
                view.clearFocus();
                if (android.os.Build.VERSION.SDK_INT >= 30) {
                    activity.getWindow().getInsetsController().hide(android.view.WindowInsets.Type.ime());
                }
            }
        });
    }

    private static final class ImeView extends View {
        ImeView(Context context) {
            super(context);
            setFocusable(true);
            setFocusableInTouchMode(true);
        }

        @Override
        public boolean onCheckIsTextEditor() {
            return true;
        }

        @Override
        public InputConnection onCreateInputConnection(EditorInfo attributes) {
            attributes.inputType = inputType;
            attributes.imeOptions = imeAction | EditorInfo.IME_FLAG_NO_FULLSCREEN | EditorInfo.IME_FLAG_NO_EXTRACT_UI;
            attributes.initialSelStart = Selection.getSelectionStart(TEXT);
            attributes.initialSelEnd = Selection.getSelectionEnd(TEXT);
            connection = new Connection(this);
            return connection;
        }
    }

    private static final class Connection extends BaseInputConnection {
        Connection(View target) {
            super(target, true);
        }

        void markComposing(int start, int end) {
            super.setComposingRegion(start, end);
        }

        @Override
        public Editable getEditable() {
            return TEXT;
        }

        @Override
        public boolean commitText(CharSequence text, int newCursorPosition) {
            boolean done = super.commitText(text, newCursorPosition);
            send(COMMIT, text.toString(), newCursorPosition, 0);
            return done;
        }

        @Override
        public boolean setComposingText(CharSequence text, int newCursorPosition) {
            boolean done = super.setComposingText(text, newCursorPosition);
            send(COMPOSING, text.toString(), newCursorPosition, 0);
            return done;
        }

        @Override
        public boolean finishComposingText() {
            boolean done = super.finishComposingText();
            send(FINISH, "", 0, 0);
            return done;
        }

        @Override
        public boolean setComposingRegion(int start, int end) {
            boolean done = super.setComposingRegion(start, end);
            send(REGION, "", Math.min(start, end), Math.max(start, end));
            return done;
        }

        @Override
        public boolean setSelection(int start, int end) {
            boolean done = super.setSelection(start, end);
            send(SELECT, "", start, end);
            return done;
        }

        @Override
        public boolean deleteSurroundingText(int before, int after) {
            boolean done = super.deleteSurroundingText(before, after);
            send(DELETE, "", before, after);
            return done;
        }

        @Override
        public boolean deleteSurroundingTextInCodePoints(int before, int after) {
            return deleteSurroundingText(before, after);
        }

        @Override
        public boolean sendKeyEvent(KeyEvent event) {
            if (event.getAction() != KeyEvent.ACTION_DOWN) {
                return true;
            }
            int unicode = event.getUnicodeChar();
            if (unicode != 0 && !event.isCtrlPressed() && !event.isAltPressed() && !event.isMetaPressed()) {
                send(COMMIT, new String(Character.toChars(unicode)), 1, 0);
            } else {
                send(KEY, "", event.getKeyCode(), 0);
            }
            return true;
        }

        @Override
        public boolean performEditorAction(int action) {
            send(ACTION, "", action, 0);
            return true;
        }
    }
}
