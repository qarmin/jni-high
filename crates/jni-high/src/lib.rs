// The bridge macro names this crate by path, also where the crate uses it on itself.
#[cfg(target_os = "android")]
extern crate self as jni_high;

pub mod error;
pub mod playback;
pub mod storage;

#[cfg(target_os = "android")]
pub mod android;
#[cfg(target_os = "android")]
pub mod context;
#[cfg(target_os = "android")]
pub mod dex;

#[cfg(target_os = "android")]
pub use context::AndroidContext;
pub use error::{BridgeError, BridgeResult, BridgeResultExt, JniError};
pub use jni_high_macros::android_bridge;

/// Internal module used exclusively by code generated from `android_bridge!`.
/// Not part of the public API - types and paths may change without notice.
#[doc(hidden)]
pub mod __private {
    pub use jni::{
        Env, EnvUnowned, NativeMethod, Outcome,
        errors::Error as JniSysError,
        objects::{Global, JClass, JObject, JString, JValue, JValueOwned},
        signature::{JavaType, MethodSignature, Primitive, ReturnType},
        strings::JNIStr,
        sys::{jboolean, jbyte, jchar, jdouble, jfloat, jint, jlong, jshort},
    };

    #[cfg(target_os = "android")]
    pub use super::dex::{app_class_loader, find_class_in_loader, load_dex};
}
