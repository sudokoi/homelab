fn main() {
    println!("cargo:rerun-if-changed=../../dist");
    assert!(
        std::path::Path::new("../../dist/index.html").exists()
            && std::path::Path::new("../../dist/manage/index.html").exists(),
        "Build dashboard assets first: pnpm dashboard:build"
    );
}
