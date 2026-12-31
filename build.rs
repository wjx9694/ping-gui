fn main() {
    println!("cargo:rerun-if-changed=icon_res.o");
    println!("cargo:rustc-link-arg={}/icon_res.o", std::env::var("CARGO_MANIFEST_DIR").unwrap());
}
