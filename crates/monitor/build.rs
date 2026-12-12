fn main() {
    println!("cargo:rerun-if-changed=../../dist/monitor");
    assert!(
        std::path::Path::new("../../dist/monitor/index.html").exists(),
        "Build dashboard assets first: pnpm dashboard:build"
    );
}
