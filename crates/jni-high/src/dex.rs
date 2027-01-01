use jni::{
    Env, jni_sig, jni_str,
    objects::{JClass, JObject, JString, JValue},
};

use crate::error::BridgeResult;

/// The class loader of the application itself, which holds the classes of its own `classes.dex`.
pub fn app_class_loader<'env>(env: &mut Env<'env>, activity: &JObject<'_>) -> BridgeResult<JObject<'env>> {
    Ok(env
        .call_method(
            activity,
            jni_str!("getClassLoader"),
            jni_sig!(() -> java.lang.ClassLoader),
            &[],
        )?
        .l()?)
}

/// Load a DEX into an `InMemoryDexClassLoader` (API 26+), falling back to
/// `DexClassLoader` (writes a temp file) when the in-memory loader is unavailable.
///
/// Returns a local reference to the class loader object. Callers must turn it
/// into a `Global` ref before the JNI local frame is released.
pub fn load_dex<'env>(
    env: &mut Env<'env>,
    activity: &JObject<'_>,
    dex_data: &'static [u8],
) -> BridgeResult<JObject<'env>> {
    // SAFETY: `dex_data` is `'static`, so the buffer outlives the class loader that reads it.
    let dex_buffer = unsafe { env.new_direct_byte_buffer(dex_data.as_ptr().cast_mut(), dex_data.len()) }?;
    let parent_loader = env
        .call_method(
            activity,
            jni_str!("getClassLoader"),
            jni_sig!(() -> java.lang.ClassLoader),
            &[],
        )?
        .l()?;

    match env.new_object(
        jni_str!("dalvik/system/InMemoryDexClassLoader"),
        jni_sig!((buffer: java.nio.ByteBuffer, parent: java.lang.ClassLoader) -> void),
        &[JValue::Object(&dex_buffer), JValue::Object(&parent_loader)],
    ) {
        Ok(loader) => {
            log::debug!("jni-high: DEX loaded via InMemoryDexClassLoader");
            Ok(loader)
        }
        Err(e) => {
            log::debug!("jni-high: InMemoryDexClassLoader failed ({e:?}), trying DexClassLoader");
            env.exception_clear();
            fallback_dex_loader(env, activity, dex_data, &parent_loader)
        }
    }
}

fn fallback_dex_loader<'env>(
    env: &mut Env<'env>,
    activity: &JObject<'_>,
    dex_data: &[u8],
    parent_loader: &JObject<'_>,
) -> BridgeResult<JObject<'env>> {
    let cache_dir = env
        .call_method(activity, jni_str!("getCodeCacheDir"), jni_sig!(() -> java.io.File), &[])?
        .l()?;
    let path_obj = env
        .call_method(
            &cache_dir,
            jni_str!("getAbsolutePath"),
            jni_sig!(() -> java.lang.String),
            &[],
        )?
        .l()?;
    let path_str = env.cast_local::<JString>(path_obj)?.try_to_string(env)?;
    let dex_path = format!("{path_str}/jni_high_bridge.dex");
    let oats_path = format!("{path_str}/oats");
    std::fs::write(&dex_path, dex_data)?;
    let _ = std::fs::create_dir(&oats_path);
    let j_dex = env.new_string(&dex_path)?;
    let j_oats = env.new_string(&oats_path)?;
    let loader = env.new_object(
        jni_str!("dalvik/system/DexClassLoader"),
        jni_sig!((
            dex_path: java.lang.String,
            optimized_dir: java.lang.String,
            library_path: java.lang.String,
            parent: java.lang.ClassLoader
        ) -> void),
        &[
            JValue::Object(&j_dex),
            JValue::Object(&j_oats),
            JValue::Object(&JObject::null()),
            JValue::Object(parent_loader),
        ],
    )?;
    log::debug!("jni-high: DEX loaded via DexClassLoader");
    Ok(loader)
}

/// Find a class inside a previously loaded DEX class loader object.
/// `class_name` must use dot notation (e.g. `"com.example.MyHelper"`), as
/// expected by `ClassLoader.findClass()`.
/// Returns a local `JClass` reference valid for the current JNI frame.
pub fn find_class_in_loader<'env>(
    env: &mut Env<'env>,
    loader: &JObject<'_>,
    class_name: &str,
) -> BridgeResult<JClass<'env>> {
    let class_name_jstr = env.new_string(class_name)?;
    let class_obj = env
        .call_method(
            loader,
            jni_str!("findClass"),
            jni_sig!((name: java.lang.String) -> java.lang.Class),
            &[JValue::Object(&class_name_jstr)],
        )?
        .l()?;
    Ok(env.cast_local::<JClass>(class_obj)?)
}
