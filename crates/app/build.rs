fn main() {
    println!("cargo:rerun-if-changed=../../dist");
    assert!(
        std::path::Path::new("../../dist/index.html").exists(),
        "Build dashboard assets first: trunk build --config crates/ui/Trunk.toml --release"
    );
}
