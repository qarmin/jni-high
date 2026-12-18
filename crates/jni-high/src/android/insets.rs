use jni::{
    Env, jni_sig, jni_str,
    objects::{JObject, JValue},
};

use crate::{AndroidContext, BridgeResult};

const API_IME_INSETS: i32 = 30;

/// How much of each edge of the window the system covers (status bar, navigation bar, camera cut-out), in pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Insets {
    pub left: u32,
    pub top: u32,
    pub right: u32,
    pub bottom: u32,
}

/// The edges the system covers now, the soft keyboard in `bottom` from Android 11; all zero before the window has
/// been laid out.
pub fn insets() -> BridgeResult<Insets> {
    let ctx = AndroidContext::current()?;
    ctx.attach(|env, activity| {
        let window: JObject = env
            .call_method(
                activity,
                jni_str!("getWindow"),
                jni_sig!(() -> android.view.Window),
                &[],
            )?
            .l()?;
        let decor: JObject = env
            .call_method(
                &window,
                jni_str!("getDecorView"),
                jni_sig!(() -> android.view.View),
                &[],
            )?
            .l()?;
        let root: JObject = env
            .call_method(
                &decor,
                jni_str!("getRootWindowInsets"),
                jni_sig!(() -> android.view.WindowInsets),
                &[],
            )?
            .l()?;
        if root.is_null() {
            return Ok(Insets::default());
        }
        let mut edge = |name: &jni::strings::JNIStr| -> BridgeResult<u32> {
            let pixels = env.call_method(&root, name, jni_sig!(() -> int), &[])?.i()?;
            Ok(u32::try_from(pixels).unwrap_or(0))
        };
        let mut insets = Insets {
            left: edge(jni_str!("getSystemWindowInsetLeft"))?,
            top: edge(jni_str!("getSystemWindowInsetTop"))?,
            right: edge(jni_str!("getSystemWindowInsetRight"))?,
            bottom: edge(jni_str!("getSystemWindowInsetBottom"))?,
        };
        if super::device::sdk_int()? >= API_IME_INSETS {
            insets.bottom = insets.bottom.max(keyboard_height(env, &root)?);
        }
        Ok(insets)
    })
}

fn keyboard_height(env: &mut Env, root: &JObject) -> BridgeResult<u32> {
    let ime = env
        .call_static_method(
            jni_str!("android/view/WindowInsets$Type"),
            jni_str!("ime"),
            jni_sig!(() -> int),
            &[],
        )?
        .i()?;
    let insets: JObject = env
        .call_method(
            root,
            jni_str!("getInsets"),
            jni_sig!((types: int) -> android.graphics.Insets),
            &[JValue::Int(ime)],
        )?
        .l()?;
    let bottom = env.get_field(&insets, jni_str!("bottom"), jni_sig!(int))?.i()?;
    Ok(u32::try_from(bottom).unwrap_or(0))
}
