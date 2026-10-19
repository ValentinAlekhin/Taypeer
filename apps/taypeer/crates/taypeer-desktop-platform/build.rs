//! Compile the windowless macOS adapters; the secret helper remains worker-owned.
fn main() {
    println!("cargo:rerun-if-changed=native/Platform.swift");
    println!("cargo:rerun-if-changed=native/Biometry.swift");
    println!("cargo:rerun-if-changed=native/NativeBiometry.swift");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("macos") {
        return;
    }
    let directory = std::path::PathBuf::from(std::env::var_os("OUT_DIR").expect("Cargo OUT_DIR"));
    let helper = directory.join("taypeer-platform");
    let status = std::process::Command::new("xcrun")
        .args(["swiftc", "-O", "native/Platform.swift", "-o"])
        .arg(&helper)
        .status()
        .expect("macOS Xcode command line tools");
    assert!(
        status.success(),
        "could not compile the macOS platform helper"
    );
    println!(
        "cargo:rustc-env=TAYPEER_PLATFORM_HELPER={}",
        helper.display()
    );
    let biometry = directory.join("taypeer-biometry");
    let status = std::process::Command::new("xcrun")
        .args([
            "swiftc",
            "-O",
            "-parse-as-library",
            "native/Biometry.swift",
            "native/NativeBiometry.swift",
            "-o",
        ])
        .arg(&biometry)
        .status()
        .expect("macOS Xcode command line tools");
    assert!(
        status.success(),
        "could not compile the private biometry helper"
    );
    println!(
        "cargo:rustc-env=TAYPEER_BIOMETRY_HELPER={}",
        biometry.display()
    );
}
