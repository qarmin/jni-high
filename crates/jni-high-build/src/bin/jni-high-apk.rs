//! `jni-high-apk`: merges the manifest fragments of the components into a manifest, compiles their Java and builds a
//! signed APK, for applications whose packaging tool cannot add components (cargo-apk).
//!
//! ```text
//! jni-high-apk --manifest AndroidManifest.xml --lib arm64-v8a=libapp.so --component media --out app.apk
//!     [--assets DIR] [--res DIR] [--keystore FILE] [--target-sdk 35] [--work DIR] [--dex FILE]...
//! ```

#![expect(
    clippy::print_stderr,
    clippy::print_stdout,
    reason = "a command line tool reports on stdout and stderr"
)]

use std::{fs, path::PathBuf, process::ExitCode};

use jni_high_build::{
    component::{Component, compile_components},
    manifest::merge,
    package::{ApkSpec, Library, build_apk},
};

const DEFAULT_TARGET_SDK: u32 = 35;
const USAGE: &str = "usage: jni-high-apk --manifest FILE --lib ABI=FILE... --out FILE [--component NAME]... [--dex FILE]... [--assets DIR] [--res DIR] [--keystore FILE] [--target-sdk N] [--work DIR]
components: media";

#[derive(Default)]
struct Arguments {
    manifest: Option<PathBuf>,
    libraries: Vec<Library>,
    components: Vec<Component>,
    dex_files: Vec<PathBuf>,
    assets: Option<PathBuf>,
    resources: Option<PathBuf>,
    keystore: Option<PathBuf>,
    target_sdk: Option<u32>,
    work: Option<PathBuf>,
    output: Option<PathBuf>,
}

fn parse(args: impl IntoIterator<Item = String>) -> Result<Arguments, String> {
    let mut parsed = Arguments::default();
    let mut args = args.into_iter();
    while let Some(flag) = args.next() {
        let mut value = || args.next().ok_or_else(|| format!("{flag} needs a value"));
        match flag.as_str() {
            "--manifest" => parsed.manifest = Some(value()?.into()),
            "--lib" => {
                let text = value()?;
                let (abi, file) = text.split_once('=').ok_or("--lib takes ABI=FILE")?;
                parsed.libraries.push(Library {
                    abi: abi.to_owned(),
                    file: file.into(),
                });
            }
            "--component" => {
                let name = value()?;
                parsed
                    .components
                    .push(Component::from_name(&name).ok_or_else(|| format!("no component {name:?}"))?);
            }
            "--dex" => parsed.dex_files.push(value()?.into()),
            "--assets" => parsed.assets = Some(value()?.into()),
            "--res" => parsed.resources = Some(value()?.into()),
            "--keystore" => parsed.keystore = Some(value()?.into()),
            "--target-sdk" => parsed.target_sdk = Some(value()?.parse().map_err(|_| "--target-sdk takes a number")?),
            "--work" => parsed.work = Some(value()?.into()),
            "--out" => parsed.output = Some(value()?.into()),
            other => return Err(format!("unknown option {other}")),
        }
    }
    Ok(parsed)
}

fn run(arguments: Arguments) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let manifest = arguments.manifest.ok_or("--manifest is required")?;
    let output = arguments.output.ok_or("--out is required")?;
    let work = arguments.work.unwrap_or_else(|| output.with_extension("parts"));
    fs::create_dir_all(&work)?;

    let fragments: Vec<&str> = arguments.components.iter().map(|c| c.manifest_fragment()).collect();
    let merged = merge(&fs::read_to_string(&manifest)?, &fragments)?;
    let merged_path = work.join("AndroidManifest.xml");
    fs::write(&merged_path, merged)?;

    let mut dex_files = arguments.dex_files;
    if !arguments.components.is_empty() {
        let components_dex = work.join("components.dex");
        compile_components(&arguments.components, &components_dex)?;
        dex_files.push(components_dex);
    }
    build_apk(&ApkSpec {
        manifest: merged_path,
        libraries: arguments.libraries,
        dex_files,
        assets: arguments.assets,
        resources: arguments.resources,
        keystore: arguments.keystore,
        target_sdk: arguments.target_sdk.unwrap_or(DEFAULT_TARGET_SDK),
        output: output.clone(),
    })?;
    Ok(output)
}

fn main() -> ExitCode {
    let result = parse(std::env::args().skip(1)).map_err(Into::into).and_then(run);
    match result {
        Ok(output) => {
            println!("{}", output.display());
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("error: {error}\n{USAGE}");
            ExitCode::FAILURE
        }
    }
}
