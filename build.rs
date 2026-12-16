//! Embeds templates/ and static/ into the binary so deployment is a single file.
use std::{env, fs, path::Path};

fn collect(dir: &Path, base: &Path, out: &mut Vec<String>) {
    let mut entries: Vec<_> = fs::read_dir(dir).unwrap().flatten().collect();
    entries.sort_by_key(|e| e.path());
    for e in entries {
        let p = e.path();
        if p.is_dir() {
            collect(&p, base, out);
        } else {
            out.push(p.strip_prefix(base).unwrap().to_string_lossy().replace('\\', "/"));
        }
    }
}

fn main() {
    // sqlx::migrate! embeds migrations/ at compile time; rebuild when a migration is added.
    println!("cargo:rerun-if-changed=migrations");
    let root = Path::new(&env::var("CARGO_MANIFEST_DIR").unwrap()).to_path_buf();
    let mut code = String::new();
    for (name, kind) in [("templates", "str"), ("static", "bytes")] {
        let dir = root.join(name);
        println!("cargo:rerun-if-changed={}", dir.display());
        let mut files = Vec::new();
        collect(&dir, &dir, &mut files);
        let ty = if kind == "str" { "&str" } else { "&[u8]" };
        let mac = if kind == "str" { "include_str" } else { "include_bytes" };
        code.push_str(&format!("pub static {}: &[(&str, {ty})] = &[\n", name.to_uppercase()));
        for f in files {
            let abs = dir.join(&f);
            println!("cargo:rerun-if-changed={}", abs.display());
            code.push_str(&format!("    ({f:?}, {mac}!({:?})),\n", abs.to_string_lossy()));
        }
        code.push_str("];\n");
    }
    fs::write(Path::new(&env::var("OUT_DIR").unwrap()).join("embedded.rs"), code).unwrap();
}
