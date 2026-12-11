use std::env;

fn main() {
    println!(
        "cargo:rustc-env=RUPPLE_HOST_TARGET={}",
        env::var("HOST").unwrap()
    );
    println!("cargo:rerun-if-changed=std/platform/c/rupple_runtime.c");
    println!("cargo:rerun-if-changed=std/platform/c/rupple_runtime.h");
}
