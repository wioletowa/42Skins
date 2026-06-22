//! Compile the GSettings schema into OUT_DIR so the app runs from the source
//! tree (e.g. `cargo run`) without a system-wide install.

use std::path::Path;
use std::process::Command;

fn main() {
    let out = std::env::var("OUT_DIR").unwrap();
    let schema_src = "data/org.nullnomads.Skins42.gschema.xml";
    println!("cargo:rerun-if-changed={schema_src}");

    let dst = Path::new(&out).join("glib-2.0").join("schemas");
    std::fs::create_dir_all(&dst).unwrap();
    std::fs::copy(schema_src, dst.join("org.nullnomads.Skins42.gschema.xml")).unwrap();

    match Command::new("glib-compile-schemas").arg(&dst).status() {
        Ok(s) if s.success() => {}
        _ => println!(
            "cargo:warning=glib-compile-schemas failed; GSettings needs the schema installed system-wide"
        ),
    }

    println!("cargo:rustc-env=SKINS42_SCHEMA_DIR={}", dst.display());
}
