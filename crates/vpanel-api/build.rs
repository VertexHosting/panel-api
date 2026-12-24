use std::{env, fs, io, path::PathBuf};

fn main() -> io::Result<()> {
    // Cargo runs this script in the package directory. Shared target caches can
    // outlive a checkout, so never bake its absolute paths into the migration list.
    let directory = PathBuf::from("../../db/migrations");
    println!("cargo::rerun-if-changed={}", directory.display());

    // dbox names each directory with a sortable timestamp and a description.
    let mut ids = Vec::new();

    for entry in fs::read_dir(&directory)? {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            let id = entry.file_name().into_string().map_err(|_| {
                io::Error::new(
                    io::ErrorKind::InvalidData,
                    "Invalid migration directory name",
                )
            })?;
            ids.push(id);
        }
    }

    ids.sort();

    // Embed only the forward scripts so the binary can run outside the checkout.
    let mut migrations = String::from("&[\n");
    for id in ids {
        let path = directory.join(&id).join("up.sql");
        migrations.push_str(&format!(
            "    ({id:?}, include_str!(concat!(env!(\"CARGO_MANIFEST_DIR\"), \"/\", {path:?}))),\n"
        ));
    }
    migrations.push_str("]\n");

    let output = PathBuf::from(env::var_os("OUT_DIR").expect("Cargo sets OUT_DIR"));
    fs::write(output.join("migrations.rs"), migrations)
}
