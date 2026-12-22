use std::{fs::File, io::Read, path::Path};

use jni::{
    jni_sig, jni_str,
    objects::{JObject, JValue},
};

use crate::{
    AndroidContext,
    error::{BridgeError, BridgeResult},
};

/// Open the system share sheet to share plain text.
///
/// `subject` is optional (used by email clients and similar apps).
/// Must be called from the main/UI thread - `startActivity` is a UI operation.
pub fn text(subject: Option<&str>, body: &str) -> BridgeResult<()> {
    let ctx = AndroidContext::get().ok_or(BridgeError::ContextNotInitialized)?;
    ctx.attach(|env, activity| {
        let action: JObject = env.new_string("android.intent.action.SEND")?.into();
        let intent: JObject = env.new_object(
            jni_str!("android/content/Intent"),
            jni_sig!((action: java.lang.String) -> void),
            &[JValue::Object(&action)],
        )?;
        let mime: JObject = env.new_string("text/plain")?.into();
        env.call_method(
            &intent,
            jni_str!("setType"),
            jni_sig!((type_: java.lang.String) -> android.content.Intent),
            &[JValue::Object(&mime)],
        )?;
        if let Some(subj) = subject {
            let key: JObject = env.new_string("android.intent.extra.SUBJECT")?.into();
            let val: JObject = env.new_string(subj)?.into();
            env.call_method(
                &intent,
                jni_str!("putExtra"),
                jni_sig!((name: java.lang.String, value: java.lang.String) -> android.content.Intent),
                &[JValue::Object(&key), JValue::Object(&val)],
            )?;
        }
        let key: JObject = env.new_string("android.intent.extra.TEXT")?.into();
        let val: JObject = env.new_string(body)?.into();
        env.call_method(
            &intent,
            jni_str!("putExtra"),
            jni_sig!((name: java.lang.String, value: java.lang.String) -> android.content.Intent),
            &[JValue::Object(&key), JValue::Object(&val)],
        )?;
        let chooser: JObject = env
            .call_static_method(
                jni_str!("android/content/Intent"),
                jni_str!("createChooser"),
                jni_sig!((target: android.content.Intent, title: java.lang.CharSequence) -> android.content.Intent),
                &[JValue::Object(&intent), JValue::Object(&JObject::null())],
            )?
            .l()?;
        env.call_method(
            activity,
            jni_str!("startActivity"),
            jni_sig!((intent: android.content.Intent) -> void),
            &[JValue::Object(&chooser)],
        )?;
        Ok(())
    })
}

const API_MEDIA_STORE_DOWNLOADS: i32 = 29;
const FLAG_GRANT_READ_URI_PERMISSION: i32 = 1;
const COPY_CHUNK: usize = 64 * 1024;

/// Opens the share sheet with the file at `path` of type `mime` (`"image/png"`).
///
/// A file of the app's private directory cannot be handed to another app without a `FileProvider`, which is a
/// manifest component a `NativeActivity` app does not have; so the file is copied into the user's Downloads
/// (`MediaStore`, no permission needed) and that copy is shared and stays there. Android 10 and newer.
///
/// The copy takes as long as the file is large, so call it from a thread other than the UI one; the share sheet
/// is started from the calling thread.
pub fn file(path: &Path, mime: &str) -> BridgeResult<()> {
    if super::device::sdk_int()? < API_MEDIA_STORE_DOWNLOADS {
        return Err(BridgeError::UnsupportedSdk {
            feature: "sharing a file",
            min_sdk: API_MEDIA_STORE_DOWNLOADS,
        });
    }
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or(BridgeError::Unavailable("file name"))?;
    let mut source = File::open(path).map_err(|source| BridgeError::Read {
        path: path.to_owned(),
        source,
    })?;
    let ctx = AndroidContext::current()?;
    ctx.attach(|env, activity| {
        let resolver: JObject = env
            .call_method(
                activity,
                jni_str!("getContentResolver"),
                jni_sig!(() -> android.content.ContentResolver),
                &[],
            )?
            .l()?;
        let uri = insert_download(env, &resolver, name, mime)?;
        copy_into(env, &resolver, &uri, path, &mut source)?;
        send_stream(env, activity, &uri, mime)
    })
}

fn insert_download<'env>(
    env: &mut jni::Env<'env>,
    resolver: &JObject<'_>,
    name: &str,
    mime: &str,
) -> BridgeResult<JObject<'env>> {
    let values = env.new_object(jni_str!("android/content/ContentValues"), jni_sig!(() -> void), &[])?;
    for (key, value) in [
        ("_display_name", name),
        ("mime_type", mime),
        ("relative_path", "Download"),
    ] {
        let (key, value) = (env.new_string(key)?, env.new_string(value)?);
        env.call_method(
            &values,
            jni_str!("put"),
            jni_sig!((key: java.lang.String, value: java.lang.String) -> void),
            &[JValue::Object(&key), JValue::Object(&value)],
        )?;
    }
    let collection: JObject = env
        .get_static_field(
            jni_str!("android/provider/MediaStore$Downloads"),
            jni_str!("EXTERNAL_CONTENT_URI"),
            jni_sig!(android.net.Uri),
        )?
        .l()?;
    let uri: JObject = env
        .call_method(
            resolver,
            jni_str!("insert"),
            jni_sig!((url: android.net.Uri, values: android.content.ContentValues) -> android.net.Uri),
            &[JValue::Object(&collection), JValue::Object(&values)],
        )?
        .l()?;
    if uri.is_null() {
        return Err(BridgeError::Unavailable("place in Downloads"));
    }
    Ok(uri)
}

fn copy_into(
    env: &mut jni::Env<'_>,
    resolver: &JObject<'_>,
    uri: &JObject<'_>,
    path: &Path,
    source: &mut File,
) -> BridgeResult<()> {
    let out: JObject = env
        .call_method(
            resolver,
            jni_str!("openOutputStream"),
            jni_sig!((uri: android.net.Uri) -> java.io.OutputStream),
            &[JValue::Object(uri)],
        )?
        .l()?;
    if out.is_null() {
        return Err(BridgeError::Unavailable("output stream"));
    }
    // One Java array for the whole copy: a new one per chunk stays alive until `attach` returns, which
    // runs a large file out of the Java heap.
    let array = env.new_byte_array(COPY_CHUNK)?;
    let mut buffer = vec![0_u8; COPY_CHUNK];
    let mut signed = Vec::with_capacity(COPY_CHUNK);
    loop {
        let read = source.read(&mut buffer).map_err(|source| BridgeError::Read {
            path: path.to_owned(),
            source,
        })?;
        let Some(part) = buffer.get(..read).filter(|part| !part.is_empty()) else {
            break;
        };
        signed.clear();
        signed.extend(part.iter().map(|byte| byte.cast_signed()));
        array.set_region(env, 0, &signed)?;
        let length = i32::try_from(read).unwrap_or(i32::MAX);
        env.call_method(
            &out,
            jni_str!("write"),
            jni_sig!((bytes: jbyte[], offset: int, length: int) -> void),
            &[JValue::Object(&array), JValue::Int(0), JValue::Int(length)],
        )?;
    }
    env.call_method(&out, jni_str!("close"), jni_sig!(() -> void), &[])?;
    Ok(())
}

fn send_stream(env: &mut jni::Env<'_>, activity: &JObject<'_>, uri: &JObject<'_>, mime: &str) -> BridgeResult<()> {
    let action = env.new_string("android.intent.action.SEND")?;
    let intent = env.new_object(
        jni_str!("android/content/Intent"),
        jni_sig!((action: java.lang.String) -> void),
        &[JValue::Object(&action)],
    )?;
    let mime = env.new_string(mime)?;
    env.call_method(
        &intent,
        jni_str!("setType"),
        jni_sig!((mime: java.lang.String) -> android.content.Intent),
        &[JValue::Object(&mime)],
    )?;
    let key = env.new_string("android.intent.extra.STREAM")?;
    env.call_method(
        &intent,
        jni_str!("putExtra"),
        jni_sig!((name: java.lang.String, value: android.os.Parcelable) -> android.content.Intent),
        &[JValue::Object(&key), JValue::Object(uri)],
    )?;
    env.call_method(
        &intent,
        jni_str!("addFlags"),
        jni_sig!((flags: int) -> android.content.Intent),
        &[JValue::Int(FLAG_GRANT_READ_URI_PERMISSION)],
    )?;
    let chooser: JObject = env
        .call_static_method(
            jni_str!("android/content/Intent"),
            jni_str!("createChooser"),
            jni_sig!((target: android.content.Intent, title: java.lang.CharSequence) -> android.content.Intent),
            &[JValue::Object(&intent), JValue::Object(&JObject::null())],
        )?
        .l()?;
    env.call_method(
        activity,
        jni_str!("startActivity"),
        jni_sig!((intent: android.content.Intent) -> void),
        &[JValue::Object(&chooser)],
    )?;
    Ok(())
}
