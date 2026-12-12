fn main() {
    println!("cargo:rerun-if-changed=../../dist/controller");
    assert!(
        std::path::Path::new("../../dist/controller/index.html").exists(),
        "Build dashboard assets first: pnpm dashboard:build"
    );
}
