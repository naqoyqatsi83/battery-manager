//! The icon of the .exe.
fn main() {
    println!("cargo:rerun-if-changed=icon.ico");
    #[cfg(windows)]
    winresource::WindowsResource::new().set_icon("icon.ico").set("FileDescription", "Battery manager").compile().expect("the icon");
}
