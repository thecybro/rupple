use std::env;

fn main() {
    println!(
        "cargo:rustc-env=RUPPLE_HOST_TARGET={}",
        env::var("HOST").unwrap()
    );
}
