//! The language that aims to give you simplicity like C/zig
//! while removing as much overhead as possible between you and the OS,
//! while also making it harder for you to make mistakes by making
//! you control the data flow explicitly and with intent, so you
//! dont have to fight the borrow checker which gets annoying sometimes

// use std::process::ExitCode;

/// A simple glue for the lexer and parser (and evaluater/code generator later)
/// which calls and takes return value from one and gives it to other
fn main() -> rupple::Result<()> {
    // We could get the exact error emited by rupple printed here
    // but I prefer to see the error message diagnostics system renders
    // 
    // But still, if I/we want to see the exact error printed here;
    // we can just write rupple::run() in the main's body
    // and have main return rupple::Result<()>
    // match rupple::run() {
    //     Ok(_) => ExitCode::SUCCESS,
    //     Err(_) => ExitCode::FAILURE
    // }
    rupple::run()
}
