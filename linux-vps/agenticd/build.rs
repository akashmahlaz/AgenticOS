// Rebuild when the compiled dashboard changes, since it is embedded in the binary.
fn main() {
    println!("cargo:rerun-if-changed=web/dist");
}
