//! Embeds the application icon, and its manifest: visual styles, DPI awareness and administrator rights.

fn main() {
    let manifest = std::path::Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("app.manifest");
    // Debug builds and tests run without a UAC prompt; they just cannot clean memory.
    let is_release = std::env::var("PROFILE").is_ok_and(|profile| profile == "release");
    let level = if is_release { "requireAdministrator" } else { "asInvoker" };

    println!("cargo:rerun-if-changed=app.manifest");
    println!("cargo:rustc-link-arg-bins=/MANIFEST:EMBED");
    println!("cargo:rustc-link-arg-bins=/MANIFESTINPUT:{}", manifest.display());
    println!("cargo:rustc-link-arg-bins=/MANIFESTUAC:level='{level}' uiAccess='false'");

    println!("cargo:rerun-if-changed=assets/icon.ico");
    winresource::WindowsResource::new()
        .set_icon("assets/icon.ico")
        .set("ProductName", "Control Center")
        .set("FileDescription", "Control Center")
        .compile()
        .expect("could not embed the icon");
}
