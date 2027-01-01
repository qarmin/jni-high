//! Builds a small APK with the media component where the Android SDK is present, and reads it back with `aapt2`.

use std::{fs, path::Path, process::Command};

use jni_high_build::{
    component::{Component, compile_components},
    manifest::merge,
    package::{ApkSpec, Library, build_apk, create_debug_keystore},
};

const MANIFEST: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<manifest xmlns:android="http://schemas.android.com/apk/res/android" package="org.example.player">
    <application android:label="Player" android:hasCode="true">
        <activity android:name="android.app.NativeActivity" android:exported="true">
            <intent-filter>
                <action android:name="android.intent.action.MAIN" />
                <category android:name="android.intent.category.LAUNCHER" />
            </intent-filter>
        </activity>
    </application>
</manifest>
"#;

fn sdk_tool(name: &str) -> Option<std::path::PathBuf> {
    let sdk = std::env::var_os("ANDROID_HOME").or_else(|| std::env::var_os("ANDROID_SDK_ROOT"))?;
    let tools = Path::new(&sdk).join("build-tools");
    let mut versions: Vec<_> = fs::read_dir(tools).ok()?.flatten().map(|entry| entry.path()).collect();
    versions.sort();
    versions
        .into_iter()
        .rev()
        .map(|dir| dir.join(name))
        .find(|path| path.is_file())
}

#[test]
fn the_media_component_ends_up_in_a_signed_apk() {
    let Some(aapt2) = sdk_tool("aapt2") else { return };
    if sdk_tool("apksigner").is_none() || Command::new("javac").arg("-version").output().is_err() {
        return;
    }
    let work = std::env::temp_dir().join(format!("jni_high_apk_test_{}", std::process::id()));
    fs::create_dir_all(&work).unwrap();
    let manifest = work.join("AndroidManifest.xml");
    fs::write(
        &manifest,
        merge(MANIFEST, &[Component::Media.manifest_fragment()]).unwrap(),
    )
    .unwrap();
    let dex = work.join("components.dex");
    compile_components(&[Component::Media], &dex).unwrap();
    let library = work.join("libplayer.so");
    fs::write(&library, b"\x7fELF not really").unwrap();
    let keystore = work.join("test.keystore");
    create_debug_keystore(&keystore).unwrap();
    let output = work.join("player.apk");
    build_apk(&ApkSpec {
        manifest,
        libraries: vec![Library {
            abi: "arm64-v8a".to_owned(),
            file: library,
        }],
        dex_files: vec![dex],
        assets: None,
        resources: None,
        keystore: Some(keystore),
        target_sdk: 35,
        output: output.clone(),
    })
    .unwrap();

    let badging = Command::new(aapt2)
        .args(["dump", "badging"])
        .arg(&output)
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&badging.stdout);
    assert!(text.contains("package: name='org.example.player'"), "{text}");
    assert!(
        text.contains("android.permission.FOREGROUND_SERVICE_MEDIA_PLAYBACK"),
        "{text}"
    );
    assert!(text.contains("native-code: 'arm64-v8a'"), "{text}");
    let archive = fs::read(&output).unwrap();
    assert!(archive.windows(11).any(|window| window == b"classes.dex"));
    fs::remove_dir_all(work).unwrap();
}
