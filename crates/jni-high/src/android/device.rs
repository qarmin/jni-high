use jni::{
    jni_sig, jni_str,
    objects::{JObject, JString},
    signature::{FieldSignature, RuntimeFieldSignature},
};

use crate::{
    AndroidContext,
    error::{BridgeError, BridgeResult},
};

/// Basic device and OS information read from `android.os.Build`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeviceInfo {
    pub manufacturer: String,
    pub model: String,
    pub android_version: String,
    pub sdk_int: i32,
}

/// Read device info from `android.os.Build` static fields.
///
/// All fields are read in a single JNI attach - no Activity reference is required.
pub fn info() -> BridgeResult<DeviceInfo> {
    let ctx = AndroidContext::get().ok_or(BridgeError::ContextNotInitialized)?;
    ctx.attach(|env, _activity| {
        let rfs_str = RuntimeFieldSignature::from_str("Ljava/lang/String;").expect("valid");
        let str_sig = FieldSignature::from(&rfs_str);
        let rfs_int = RuntimeFieldSignature::from_str("I").expect("valid");
        let int_sig = FieldSignature::from(&rfs_int);

        let manufacturer = read_string(env, jni_str!("android/os/Build"), jni_str!("MANUFACTURER"), &str_sig)?;
        let model = read_string(env, jni_str!("android/os/Build"), jni_str!("MODEL"), &str_sig)?;
        let android_version = read_string(env, jni_str!("android/os/Build$VERSION"), jni_str!("RELEASE"), &str_sig)?;
        let sdk_int: i32 = env
            .get_static_field(jni_str!("android/os/Build$VERSION"), jni_str!("SDK_INT"), &int_sig)?
            .i()?;

        Ok(DeviceInfo {
            manufacturer,
            model,
            android_version,
            sdk_int,
        })
    })
}

fn read_string(
    env: &mut jni::Env<'_>,
    class: &jni::strings::JNIStr,
    field: &jni::strings::JNIStr,
    sig: &FieldSignature,
) -> BridgeResult<String> {
    let obj: JObject = env.get_static_field(class, field, sig)?.l()?;
    // Safety: the field is declared as java.lang.String in the Android SDK.
    let jstr: JString = unsafe { JString::from_raw(env, obj.as_raw()) };
    Ok(jstr.try_to_string(env)?)
}

/// `Build.HARDWARE` values of the Android emulator.
const EMULATOR_HARDWARE: [&str; 2] = ["ranchu", "goldfish"];

/// `Build.VERSION.SDK_INT`: the API level of the system.
pub fn sdk_int() -> BridgeResult<i32> {
    let ctx = AndroidContext::current()?;
    ctx.attach(|env, _activity| {
        Ok(env
            .get_static_field(jni_str!("android/os/Build$VERSION"), jni_str!("SDK_INT"), jni_sig!(int))?
            .i()?)
    })
}

/// Whether this is the Android emulator, where the GPU drivers of the host are not those of a phone.
pub fn is_emulator() -> BridgeResult<bool> {
    let ctx = AndroidContext::current()?;
    ctx.attach(|env, _activity| {
        let hardware: JObject = env
            .get_static_field(
                jni_str!("android/os/Build"),
                jni_str!("HARDWARE"),
                jni_sig!(java.lang.String),
            )?
            .l()?;
        let hardware = env.cast_local::<JString>(hardware)?.try_to_string(env)?;
        Ok(EMULATOR_HARDWARE.contains(&hardware.as_str()))
    })
}

/// The user's font size setting (`Configuration.fontScale`, 1.0 is the default): text in `sp` is this much larger.
///
/// # Errors
///
/// A missing context, or Java refusing the call.
pub fn font_scale() -> BridgeResult<f32> {
    let ctx = AndroidContext::current()?;
    ctx.attach(|env, activity| {
        let resources = env
            .call_method(
                activity,
                jni_str!("getResources"),
                jni_sig!(() -> android.content.res.Resources),
                &[],
            )?
            .l()?;
        let configuration = env
            .call_method(
                &resources,
                jni_str!("getConfiguration"),
                jni_sig!(() -> android.content.res.Configuration),
                &[],
            )?
            .l()?;
        Ok(env
            .get_field(&configuration, jni_str!("fontScale"), jni_sig!(float))?
            .f()?)
    })
}
