fn main() {
    let target = std::env::var("TARGET").expect("Cargo target");
    if target.ends_with("-windows-msvc") {
        for path in [
            "native/windows_bgra_nv12.h",
            "native/windows_h264.cpp",
            "native/windows_h264.h",
            "native/windows_h264_mf.h",
        ] {
            println!("cargo:rerun-if-changed={path}");
        }
        cc::Build::new()
            .cpp(true)
            .std("c++17")
            .flag("/EHsc")
            .file("native/windows_h264.cpp")
            .compile("linkloom_windows_h264");
        for lib in ["ole32", "mfplat", "mf", "mfuuid"] {
            println!("cargo:rustc-link-lib={lib}");
        }
    }
    println!("cargo:rerun-if-changed=app.ico");
    winresource::WindowsResource::new()
        .set_icon("app.ico")
        .set("FileDescription", "Linkloom 连屿")
        .set("ProductName", "连屿")
        .set("OriginalFilename", "Linkloom.exe")
        .compile()
        .expect("Windows resources");
}
