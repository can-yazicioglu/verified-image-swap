//! Tells the linker where the memories of the test bench are.
fn main() {
    let folder = std::env::var("CARGO_MANIFEST_DIR").expect("cargo sets this");
    println!("cargo:rustc-link-arg=-T{folder}/memory.ld");
    println!("cargo:rerun-if-changed=memory.ld");
}
