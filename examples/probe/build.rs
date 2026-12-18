use std::{env, path::PathBuf};

fn main() {
    println!("cargo:rerun-if-changed=java");
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("cargo sets OUT_DIR for build scripts")).join("probe.dex");
    if let Err(error) = jni_high_build::compile_dex(&PathBuf::from("java"), &out) {
        panic!("compiling java/ to a dex: {error}");
    }
}
