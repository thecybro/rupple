// Just a thin glue from rupplec to the rupple driver
//
// Currently, anything outside of compiler use compiler from its cli
// and dont touch the compiler's internal crates
fn main() {
    rupple_driver::run();
}
