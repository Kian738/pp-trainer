//! Bakes the target triple into pp: the auto-update picks the release archive `pp-<target>`.

fn main() {
    let target = std::env::var("TARGET").unwrap_or_default();
    println!("cargo:rustc-env=PP_TARGET={target}");
    println!("cargo:rerun-if-changed=build.rs");
}
