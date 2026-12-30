//! Building a signed APK from what cargo built: the merged manifest, the native libraries and the Java of the
//! components. It runs the tools of the Android SDK (`aapt2`, `zipalign`, `apksigner`) and `keytool` of the JDK, and
//! signs with the debug key, so it is for a local APK; nothing here uploads anything.

use std::{
    fs::{self, File},
    io::{BufReader, BufWriter},
    path::{Path, PathBuf},
    process::Command,
};

use zip::{CompressionMethod, ZipArchive, ZipWriter, write::SimpleFileOptions};

use crate::{DexError, MIN_API, newest_platform_jar, newest_tool, recreate, run, sdk_dir};

const DEBUG_KEY_ALIAS: &str = "androiddebugkey";
const DEBUG_KEY_PASSWORD: &str = "android";
const KEY_VALIDITY_DAYS: &str = "10000";
const KEY_DISTINGUISHED_NAME: &str = "CN=Android Debug,O=Android,C=US";
const ALIGNMENT: &str = "4";

#[derive(Debug, thiserror::Error)]
pub enum PackageError {
    #[error(transparent)]
    Tool(#[from] DexError),
    #[error("cannot read or write {path:?}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("cannot rebuild the archive")]
    Zip(#[from] zip::result::ZipError),
    #[error("keytool not found next to javac: set JAVA_HOME")]
    NoKeytool,
}

/// One native library for one ABI (`arm64-v8a`, `armeabi-v7a`, `x86_64`).
pub struct Library {
    pub abi: String,
    pub file: PathBuf,
}

pub struct ApkSpec {
    /// The merged `AndroidManifest.xml`.
    pub manifest: PathBuf,
    pub libraries: Vec<Library>,
    /// `classes.dex` files of the application, the first becomes `classes.dex`, the next `classes2.dex`.
    pub dex_files: Vec<PathBuf>,
    pub assets: Option<PathBuf>,
    /// A `res` directory (icons, strings).
    pub resources: Option<PathBuf>,
    /// A keystore of the key to sign with; the debug key in `~/.android/debug.keystore` (made when missing) if `None`.
    pub keystore: Option<PathBuf>,
    pub target_sdk: u32,
    pub output: PathBuf,
}

fn io_error(path: &Path) -> impl FnOnce(std::io::Error) -> PackageError {
    let path = path.to_owned();
    move |source| PackageError::Io { path, source }
}

/// Makes a keystore with the debug key (alias `androiddebugkey`, password `android`) at `keystore`.
///
/// # Errors
///
/// `keytool` of the JDK is missing or fails.
pub fn create_debug_keystore(keystore: &Path) -> Result<(), PackageError> {
    if let Some(parent) = keystore.parent() {
        fs::create_dir_all(parent).map_err(io_error(parent))?;
    }
    let keytool = crate::javac()?
        .parent()
        .map(|bin| bin.join("keytool"))
        .filter(|path| path.is_file())
        .ok_or(PackageError::NoKeytool)?;
    let mut command = Command::new(keytool);
    command
        .args(["-genkeypair", "-keystore"])
        .arg(keystore)
        .args([
            "-storepass",
            DEBUG_KEY_PASSWORD,
            "-alias",
            DEBUG_KEY_ALIAS,
            "-keypass",
            DEBUG_KEY_PASSWORD,
        ])
        .args([
            "-keyalg",
            "RSA",
            "-keysize",
            "2048",
            "-validity",
            KEY_VALIDITY_DAYS,
            "-dname",
            KEY_DISTINGUISHED_NAME,
        ]);
    run("keytool", &mut command)?;
    Ok(())
}

fn default_keystore() -> Result<PathBuf, PackageError> {
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    let keystore = home.join(".android/debug.keystore");
    if !keystore.is_file() {
        create_debug_keystore(&keystore)?;
    }
    Ok(keystore)
}

fn dex_entry_name(index: usize) -> String {
    if index == 0 {
        "classes.dex".to_owned()
    } else {
        format!("classes{}.dex", index + 1)
    }
}

/// Copies the entries `aapt2` wrote and adds the dex files and the libraries; the libraries are stored, not
/// compressed, so that the system can map them from the APK.
fn assemble(base: &Path, spec: &ApkSpec, output: &Path) -> Result<(), PackageError> {
    let mut archive = ZipArchive::new(BufReader::new(File::open(base).map_err(io_error(base))?))?;
    let mut writer = ZipWriter::new(BufWriter::new(File::create(output).map_err(io_error(output))?));
    for index in 0..archive.len() {
        writer.raw_copy_file(archive.by_index_raw(index)?)?;
    }
    let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    for (index, dex) in spec.dex_files.iter().enumerate() {
        writer.start_file(dex_entry_name(index), stored)?;
        let mut file = File::open(dex).map_err(io_error(dex))?;
        std::io::copy(&mut file, &mut writer).map_err(io_error(dex))?;
    }
    for library in &spec.libraries {
        let name = library.file.file_name().unwrap_or_default().to_string_lossy();
        writer.start_file(format!("lib/{}/{name}", library.abi), stored)?;
        let mut file = File::open(&library.file).map_err(io_error(&library.file))?;
        std::io::copy(&mut file, &mut writer).map_err(io_error(&library.file))?;
    }
    writer.finish()?;
    Ok(())
}

/// Builds `spec.output`, with the intermediate files in a directory named after it.
///
/// # Errors
///
/// A missing tool or SDK part, a tool that fails (its own message is in the error), an unreadable input.
pub fn build_apk(spec: &ApkSpec) -> Result<(), PackageError> {
    let sdk = sdk_dir()?;
    let build_tools = sdk.join("build-tools");
    let (aapt2, zipalign, apksigner) = (
        newest_tool(&build_tools, "aapt2")?,
        newest_tool(&build_tools, "zipalign")?,
        newest_tool(&build_tools, "apksigner")?,
    );
    let android_jar = newest_platform_jar(&sdk)?;
    let work = spec.output.with_extension("build");
    recreate(&work)?;

    let mut link = Command::new(&aapt2);
    link.arg("link")
        .arg("-o")
        .arg(work.join("base.apk"))
        .arg("-I")
        .arg(&android_jar);
    link.arg("--manifest").arg(&spec.manifest);
    link.args([
        "--min-sdk-version",
        &MIN_API.to_string(),
        "--target-sdk-version",
        &spec.target_sdk.to_string(),
    ]);
    if let Some(resources) = &spec.resources {
        let compiled = work.join("resources.zip");
        let mut compile = Command::new(&aapt2);
        compile
            .arg("compile")
            .arg("--dir")
            .arg(resources)
            .arg("-o")
            .arg(&compiled);
        run("aapt2", &mut compile)?;
        link.arg(&compiled);
    }
    if let Some(assets) = &spec.assets {
        link.arg("-A").arg(assets);
    }
    run("aapt2", &mut link)?;

    let unaligned = work.join("unaligned.apk");
    assemble(&work.join("base.apk"), spec, &unaligned)?;
    let aligned = work.join("aligned.apk");
    let mut align = Command::new(zipalign);
    align.args(["-f", "-p", ALIGNMENT]).arg(&unaligned).arg(&aligned);
    run("zipalign", &mut align)?;

    let keystore = match &spec.keystore {
        Some(keystore) => keystore.clone(),
        None => default_keystore()?,
    };
    let mut sign = Command::new(apksigner);
    sign.arg("sign").arg("--ks").arg(keystore);
    sign.args(["--ks-pass", &format!("pass:{DEBUG_KEY_PASSWORD}"), "--out"])
        .arg(&spec.output)
        .arg(&aligned);
    run("apksigner", &mut sign)?;
    Ok(())
}
