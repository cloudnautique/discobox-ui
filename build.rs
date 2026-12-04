fn main() {
    embed_scripts();
    #[cfg(windows)]
    if std::env::var_os("CARGO_CFG_TARGET_OS").is_some_and(|os| os == "windows") {
        println!("cargo:rerun-if-changed=packaging/windows.rc");
        println!("cargo:rerun-if-changed=assets/brand/favicon.ico");
        embed_resource::compile_for("packaging/windows.rc", ["discobox"], embed_resource::NONE)
            .manifest_required()
            .expect("embed the Discobox executable icon");
    }
}

/// Writes `$OUT_DIR/psycho_sources.rs`: every `.ts`/`.tsx` file under `psycho/` (declaration
/// files excepted) as `(path, include_str!(…))`, sorted. `src/ui/psycho` builds these into the
/// binary, so a release build never reads a script from disk, and a new file can't be left out
/// of the release build while hot reload (which reads the folder) shows it.
fn embed_scripts() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("psycho");
    // A directory makes Cargo rerun on any change inside it, new files included.
    println!("cargo:rerun-if-changed=psycho");
    let mut files = Vec::new();
    collect(&root, &root, &mut files);
    files.sort();
    // Every view comes from init.tsx; without it the app would start with no views at all.
    assert!(
        files.iter().any(|(rel, _)| rel == "init.tsx"),
        "psycho/init.tsx is missing: it exports every scripted view (see docs/PSYCHOSCRIPT.md)"
    );
    let mut out = String::from("&[\n");
    for (rel, abs) in files {
        out.push_str(&format!("    ({rel:?}, include_str!({abs:?})),\n"));
    }
    out.push(']');
    let dest = std::path::Path::new(&std::env::var("OUT_DIR").expect("OUT_DIR")).join("psycho_sources.rs");
    std::fs::write(dest, out).expect("write psycho_sources.rs");
}

fn collect(root: &std::path::Path, dir: &std::path::Path, files: &mut Vec<(String, String)>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if path.is_dir() {
            if name != "node_modules" {
                collect(root, &path, files);
            }
        } else if (name.ends_with(".ts") || name.ends_with(".tsx")) && !name.ends_with(".d.ts") {
            let rel = path.strip_prefix(root).expect("under psycho/").to_string_lossy().replace('\\', "/");
            files.push((rel, path.to_string_lossy().into_owned()));
        }
    }
}
