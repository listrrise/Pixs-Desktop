use std::{env,path::PathBuf,process::Command};

fn main() {
    println!("cargo:rerun-if-changed=src/gpu.c");
    println!("cargo:rerun-if-env-changed=CC");
    let obj=PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("pixs-gpu.o");
    let cc=env::var_os("CC").unwrap_or_else(||"cc".into());
    let status=Command::new(cc).args(["-std=c11","-O2","-fPIC","-c","src/gpu.c","-o"])
        .arg(&obj).status().expect("Pixs needs a C compiler (gcc or clang)");
    assert!(status.success(),"Could not compile src/gpu.c");
    println!("cargo:rustc-link-arg={}",obj.display());
    println!("cargo:rustc-link-arg=-Wl,-l:libEGL.so.1,-l:libGLESv2.so.2");
}
