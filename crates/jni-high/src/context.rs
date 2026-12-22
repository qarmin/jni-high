use std::sync::OnceLock;

use jni::{
    JavaVM,
    objects::{Global, JClass, JObject},
};

use crate::error::{BridgeError, BridgeResult};

pub struct AndroidContext {
    /// `AndroidApp` is `Send + Sync`; `activity_as_ptr()` is called fresh on every attach.
    app: android_activity::AndroidApp,
    /// The JVM - stable for the process lifetime once `init()` is called.
    vm: JavaVM,
}

impl AndroidContext {
    /// Initialize the singleton. Must be called once at app startup.
    /// Subsequent calls are silently ignored.
    ///
    /// # Errors
    ///
    /// `VmNotAvailable` when the app has no Java VM pointer yet.
    pub fn init(app: android_activity::AndroidApp) -> BridgeResult<()> {
        let vm_ptr = app.vm_as_ptr();
        if vm_ptr.is_null() {
            return Err(BridgeError::VmNotAvailable);
        }
        // SAFETY: the pointer comes from android-activity, which guarantees a valid JavaVM; it is non-null as checked.
        let vm = unsafe { JavaVM::from_raw(vm_ptr.cast()) };
        let _ = CONTEXT.set(Self { app, vm });
        Ok(())
    }

    /// The context made by `init`.
    ///
    /// # Errors
    ///
    /// `ContextNotInitialized` before `init`.
    pub fn current() -> BridgeResult<&'static Self> {
        Self::get().ok_or(BridgeError::ContextNotInitialized)
    }

    /// Get the singleton, or `None` if `init` was never called.
    pub fn get() -> Option<&'static Self> {
        CONTEXT.get()
    }

    /// Attach the current thread to the JVM and run a closure with a JNI env and
    /// a fresh `Activity` reference.
    ///
    /// Returns `BridgeError::VmNotAvailable` when the JVM pointer is null (app paused).
    pub fn attach<F, T>(&self, f: F) -> BridgeResult<T>
    where
        F: FnOnce(&mut jni::Env<'_>, &JObject<'_>) -> BridgeResult<T>,
    {
        if self.app.vm_as_ptr().is_null() {
            return Err(BridgeError::VmNotAvailable);
        }
        let activity_ptr = self.app.activity_as_ptr();
        self.vm.attach_current_thread(|env| {
            // Safety: activity_as_ptr() is the raw JNI jobject for the current Activity.
            let activity = unsafe { JObject::from_raw(&*env, activity_ptr.cast()) };
            f(env, &activity)
        })
    }

    /// Like `attach`, but the closure runs on the Java main (UI) thread and the call waits for its result: views
    /// and windows may be touched only there. The Rust thread of a `NativeActivity` is not the main thread, so
    /// never call this from a closure that already runs on the main thread (it would wait for itself). The main thread answers only once the activity has a window: during startup the call waits the whole timeout, so on the thread of an event loop use `post_on_main_thread`.
    ///
    /// # Errors
    ///
    /// `VmNotAvailable` when the app is paused, `NoAnswer` when the main thread did not run the closure within
    /// `MAIN_THREAD_TIMEOUT`.
    pub fn attach_on_main_thread<F, T>(&self, f: F) -> BridgeResult<T>
    where
        F: FnOnce(&mut jni::Env<'_>, &JObject<'_>) -> BridgeResult<T> + Send + 'static,
        T: Send + 'static,
    {
        if self.app.vm_as_ptr().is_null() {
            return Err(BridgeError::VmNotAvailable);
        }
        let (sender, receiver) = std::sync::mpsc::channel();
        self.app.run_on_java_main_thread(Box::new(move || {
            let result = Self::current().and_then(|context| context.attach(f));
            let _ = sender.send(result);
        }));
        receiver
            .recv_timeout(MAIN_THREAD_TIMEOUT)
            .map_err(|_| BridgeError::NoAnswer("the main thread"))?
    }

    /// Like `attach_on_main_thread`, but does not wait: the closure runs on the Java main thread whenever it gets to it, and an
    /// error is logged. Use it where the result is not needed, above all on the thread of the event loop: the main thread
    /// answers only once the activity has a window, so a call that waits during startup stalls it for `MAIN_THREAD_TIMEOUT`.
    pub fn post_on_main_thread<F>(&self, what: &'static str, f: F)
    where
        F: FnOnce(&mut jni::Env<'_>, &JObject<'_>) -> BridgeResult<()> + Send + 'static,
    {
        if self.app.vm_as_ptr().is_null() {
            log::warn!("{what}: {}", BridgeError::VmNotAvailable);
            return;
        }
        self.app.run_on_java_main_thread(Box::new(move || {
            if let Err(error) = Self::current().and_then(|context| context.attach(f)) {
                log::warn!("{what}: {error}");
            }
        }));
    }

    /// Load a DEX and return a `Global` reference to the class loader.
    /// The global ref lives for the process lifetime when stored in a `OnceLock`.
    pub fn load_dex(&self, dex_data: &'static [u8]) -> BridgeResult<Global<JObject<'static>>> {
        self.attach(|env, activity| {
            let loader = crate::dex::load_dex(env, activity, dex_data)?;
            Ok(env.new_global_ref(loader)?)
        })
    }

    /// Find a class inside a DEX loader by slash-notation name and return a `Global` class ref.
    pub fn find_class_in_loader(
        &self,
        loader: &Global<JObject<'static>>,
        slash_name: &str,
    ) -> BridgeResult<Global<JClass<'static>>> {
        self.attach(|env, _activity| {
            let class = crate::dex::find_class_in_loader(env, loader.as_obj(), slash_name)?;
            Ok(env.new_global_ref(class)?)
        })
    }
}

const MAIN_THREAD_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(5);

static CONTEXT: OnceLock<AndroidContext> = OnceLock::new();
