fn main() {
    println!("cargo:rerun-if-changed=app.ico");
    winresource::WindowsResource::new()
        .set_icon("app.ico")
        .set("FileDescription", "Linkloom 连屿")
        .set("ProductName", "Linkloom")
        .set("OriginalFilename", "Linkloom.exe")
        .compile()
        .expect("Windows resources");
}
