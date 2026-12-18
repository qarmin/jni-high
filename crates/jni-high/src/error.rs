/// Opaque wrapper around `jni::errors::Error` - users do not need `jni` as a direct dependency.
#[derive(Debug, thiserror::Error)]
#[error(transparent)]
pub struct JniError(pub(crate) jni::errors::Error);

impl JniError {
    pub fn into_inner(self) -> jni::errors::Error {
        self.0
    }
}

#[derive(Debug, thiserror::Error)]
pub enum BridgeError {
    /// `AndroidContext::init` was never called.
    #[error("AndroidContext not initialized")]
    ContextNotInitialized,
    /// `vm_as_ptr()` returned null - app is paused/stopped; JNI calls are unsafe here.
    #[error("JVM not available (app paused?)")]
    VmNotAvailable,
    /// The Java class was not found in the DEX or system classpath.
    #[error("Java class not found: {0}")]
    ClassNotFound(String),
    #[error("JNI error: {0}")]
    Jni(#[from] JniError),
    /// A Java exception was thrown and captured.
    #[error("Java exception {class}: {message}")]
    JavaException { class: String, message: String },
    /// A Rust panic occurred inside a JNI callback.
    #[error("Rust panic in JNI callback")]
    CallbackPanic,
    /// Type conversion failed (e.g. null where non-null was expected).
    #[error("Null pointer in {context}")]
    NullPointer { context: &'static str },
    /// The feature needs a newer Android than the one running.
    #[error("{feature} needs Android API {min_sdk} or newer")]
    UnsupportedSdk { feature: &'static str, min_sdk: i32 },
    /// Android has nothing that answers the call (no handler for an intent, no such service).
    #[error("Android has no {0} for this")]
    Unavailable(&'static str),
    /// The answer of a chooser or permission dialog never came (the bridge was dropped).
    #[error("no answer arrived from {0}")]
    NoAnswer(&'static str),
    /// A local file could not be read (e.g. the file given to `share::file`).
    #[error("cannot read {path:?}")]
    Read {
        path: std::path::PathBuf,
        #[source]
        source: std::io::Error,
    },
    /// An I/O error (e.g. writing the DEX temp file for the `DexClassLoader` fallback).
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

impl From<jni::errors::Error> for BridgeError {
    fn from(e: jni::errors::Error) -> Self {
        Self::Jni(JniError(e))
    }
}

pub type BridgeResult<T> = Result<T, BridgeError>;

pub trait BridgeResultExt {
    /// Log an error, silently ignoring `VmNotAvailable` (app is backgrounded).
    fn log_err(self, tag: &str);
}

impl<T> BridgeResultExt for BridgeResult<T> {
    fn log_err(self, tag: &str) {
        if matches!(&self, Err(BridgeError::VmNotAvailable)) {
            return;
        }
        if let Err(e) = self {
            log::error!("{tag}: {e:?}");
        }
    }
}
