//! Build-script helper that compiles Java sources into a DEX blob for `jni_high::android_bridge!`.
//!
//! Needs `javac` (`JAVA_HOME` or `PATH`) and the Android SDK (`ANDROID_HOME` or `ANDROID_SDK_ROOT`) with its `d8` and
//! `android.jar`. Kotlin is not supported: it drags its standard library into the dex.

pub mod component;
pub mod manifest;
pub mod package;

use std::{
    ffi::OsStr,
    fs,
    path::{Path, PathBuf},
    process::Command,
};

/// `--min-api` given to `d8`: the oldest Android with `InMemoryDexClassLoader`, which `jni-high` loads dex files with.
pub const MIN_API: u32 = 26;

const SDK_VARIABLES: [&str; 2] = ["ANDROID_HOME", "ANDROID_SDK_ROOT"];
const DEX_NAME: &str = "classes.dex";

#[derive(Debug, thiserror::Error)]
pub enum DexError {
    #[error("the Android SDK is not found: set ANDROID_HOME (or ANDROID_SDK_ROOT)")]
    SdkNotSet,
    #[error("{what} not found under {dir:?}")]
    NotInSdk { what: &'static str, dir: PathBuf },
    #[error("javac not found: set JAVA_HOME or put it on PATH")]
    JavacNotFound,
    #[error("{path:?} holds no .java file (Kotlin is not supported)")]
    NoSources { path: PathBuf },
    #[error("cannot start {tool}")]
    Spawn {
        tool: &'static str,
        #[source]
        source: std::io::Error,
    },
    #[error("{tool} failed with {status}:\n{stderr}")]
    ToolFailed {
        tool: &'static str,
        status: std::process::ExitStatus,
        stderr: String,
    },
    #[error("cannot access {path:?}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
}

/// Compiles the `.java` file, or every `.java` file under the directory, `source`, into one DEX at `out_path`.
/// Intermediate classes go next to it, in a directory named after it.
///
/// # Errors
///
/// `DexError` names the missing tool or directory, or carries the compiler's own output.
pub fn compile_dex(source: &Path, out_path: &Path) -> Result<(), DexError> {
    let sdk = sdk_dir()?;
    let d8 = newest_tool(&sdk.join("build-tools"), "d8")?;
    let android_jar = newest_platform_jar(&sdk)?;
    let sources = java_files(source)?;
    let work = out_path.with_extension("build");
    recreate(&work)?;

    let classes = work.join("classes");
    run_javac(&sources, &android_jar, &classes)?;
    let class_files = files_with_extension(&classes, "class");
    run_d8(&d8, &android_jar, &class_files, &work)?;
    fs::copy(work.join(DEX_NAME), out_path).map_err(|source| DexError::Io {
        path: out_path.to_owned(),
        source,
    })?;
    Ok(())
}

pub(crate) fn sdk_dir() -> Result<PathBuf, DexError> {
    SDK_VARIABLES
        .iter()
        .find_map(std::env::var_os)
        .map(PathBuf::from)
        .ok_or(DexError::SdkNotSet)
}

pub(crate) fn javac() -> Result<PathBuf, DexError> {
    if let Some(home) = std::env::var_os("JAVA_HOME") {
        let candidate = Path::new(&home).join("bin/javac");
        if candidate.is_file() {
            return Ok(candidate);
        }
    }
    let path = std::env::var_os("PATH").ok_or(DexError::JavacNotFound)?;
    std::env::split_paths(&path)
        .map(|dir| dir.join("javac"))
        .find(|candidate| candidate.is_file())
        .ok_or(DexError::JavacNotFound)
}

/// The numbers of a name such as `35.0.0` or `android-35`, to order versions by value ("9" before "35").
fn version_key(name: &OsStr) -> Vec<u32> {
    name.to_string_lossy()
        .split(|c: char| !c.is_ascii_digit())
        .filter_map(|part| part.parse().ok())
        .collect()
}

fn newest_entry(dir: &Path, wanted: impl Fn(&Path) -> bool) -> Option<PathBuf> {
    fs::read_dir(dir)
        .ok()?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| wanted(path))
        .max_by_key(|path| path.file_name().map(version_key))
}

pub(crate) fn newest_tool(build_tools: &Path, name: &'static str) -> Result<PathBuf, DexError> {
    newest_entry(build_tools, |dir| dir.join(name).is_file())
        .map(|dir| dir.join(name))
        .ok_or_else(|| DexError::NotInSdk {
            what: name,
            dir: build_tools.to_owned(),
        })
}

pub(crate) fn newest_platform_jar(sdk: &Path) -> Result<PathBuf, DexError> {
    let platforms = sdk.join("platforms");
    newest_entry(&platforms, |dir| dir.join("android.jar").is_file())
        .map(|dir| dir.join("android.jar"))
        .ok_or(DexError::NotInSdk {
            what: "android.jar",
            dir: platforms,
        })
}

fn java_files(source: &Path) -> Result<Vec<PathBuf>, DexError> {
    let files = if source.is_dir() {
        files_with_extension(source, "java")
    } else if source.extension() == Some(OsStr::new("java")) {
        vec![source.to_owned()]
    } else {
        Vec::new()
    };
    if files.is_empty() {
        return Err(DexError::NoSources {
            path: source.to_owned(),
        });
    }
    Ok(files)
}

fn files_with_extension(dir: &Path, extension: &str) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut pending = vec![dir.to_owned()];
    while let Some(next) = pending.pop() {
        let Ok(entries) = fs::read_dir(&next) else {
            continue;
        };
        for path in entries.filter_map(Result::ok).map(|entry| entry.path()) {
            if path.is_dir() {
                pending.push(path);
            } else if path.extension() == Some(OsStr::new(extension)) {
                found.push(path);
            }
        }
    }
    found.sort();
    found
}

pub(crate) fn recreate(dir: &Path) -> Result<(), DexError> {
    let io = |source| DexError::Io {
        path: dir.to_owned(),
        source,
    };
    if dir.exists() {
        fs::remove_dir_all(dir).map_err(io)?;
    }
    fs::create_dir_all(dir).map_err(io)
}

fn run_javac(sources: &[PathBuf], android_jar: &Path, classes: &Path) -> Result<(), DexError> {
    let mut command = Command::new(javac()?);
    command
        .args(["--release", "8", "-Xlint:-options", "-cp"])
        .arg(android_jar)
        .arg("-d")
        .arg(classes)
        .args(sources);
    run("javac", &mut command)
}

fn run_d8(d8: &Path, android_jar: &Path, class_files: &[PathBuf], output: &Path) -> Result<(), DexError> {
    let mut command = Command::new(d8);
    command
        .args(["--min-api", &MIN_API.to_string(), "--lib"])
        .arg(android_jar)
        .arg("--output")
        .arg(output)
        .args(class_files);
    run("d8", &mut command)
}

pub(crate) fn run(tool: &'static str, command: &mut Command) -> Result<(), DexError> {
    let output = command.output().map_err(|source| DexError::Spawn { tool, source })?;
    if output.status.success() {
        return Ok(());
    }
    Err(DexError::ToolFailed {
        tool,
        status: output.status,
        stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_are_ordered_by_value_not_by_text() {
        let mut names = ["9.0.0", "35.0.0", "34.0.0", "35.0.1"].map(OsStr::new).to_vec();
        names.sort_by_key(|name| version_key(name));
        assert_eq!(names, ["9.0.0", "34.0.0", "35.0.0", "35.0.1"].map(OsStr::new));
        assert_eq!(version_key(OsStr::new("android-35")), [35]);
    }

    #[test]
    fn a_directory_without_java_files_is_refused() {
        let dir = std::env::temp_dir().join("jni_high_build_no_sources");
        fs::create_dir_all(&dir).unwrap();
        assert!(matches!(java_files(&dir), Err(DexError::NoSources { .. })));
        assert!(matches!(
            java_files(Path::new("Helper.kt")),
            Err(DexError::NoSources { .. })
        ));
    }

    #[test]
    fn the_bridge_sources_compile_to_a_dex_where_the_sdk_is_present() {
        if sdk_dir().is_err() || javac().is_err() {
            return;
        }
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../jni-high");
        let out = std::env::temp_dir().join("jni_high_build_bridge.dex");
        compile_dex(&root.join("java"), &out).unwrap();
        let built = fs::read(&out).unwrap();
        assert!(built.starts_with(b"dex\n"), "not a dex file");
        assert!(!built.is_empty());
    }
}
