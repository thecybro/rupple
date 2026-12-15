//! Repository-only commands for checking and assembling a Rupple toolchain.

//! This is quite a bit assisted by AI so there might be some edge cases
//! but I will fix them if found in future :)

mod commands;
mod components;
mod toolchain;

fn main() {
    if let Err(error) = commands::run() {
        eprintln!("rupple bootstrap: {error}");
        std::process::exit(1);
    }
}
