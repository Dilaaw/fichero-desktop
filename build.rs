//! Icône et description de l'exécutable Windows.
fn main() {
    println!("cargo:rerun-if-changed=windows/icon.ico");
    #[cfg(windows)]
    winresource::WindowsResource::new()
        .set_icon("windows/icon.ico")
        .set("ProductName", "Fichero")
        .set("FileDescription", "Fichero")
        .compile()
        .expect("ressources Windows");
}
