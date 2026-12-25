fn main() {
    // The library in it can arrive after the first build, see `tools/get_objectbox.py`.
    println!("cargo:rerun-if-changed=objectbox");
    tauri_build::build()
}
