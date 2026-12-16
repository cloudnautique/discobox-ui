//! Where the scripts come from: built into the binary, or read from disk in a dev build.

use super::*;
use rune_psychoscript::Sources;

/// The built-in copy of `psycho/`, starting from `init.tsx`.
pub(crate) fn embedded() -> Sources {
    EMBEDDED.iter().fold(Sources::new(), |all, (path, text)| all.with(path, *text)).entry("init.tsx")
}

pub(super) fn sources() -> Sources {
    #[cfg(feature = "psycho-dev")]
    if let Some(dir) = dev::dir() {
        match Sources::from_dir(&dir) {
            Ok(sources) => return sources.entry("init.tsx"),
            Err(e) => eprintln!("psycho: can’t read {}: {e}; using the built-in scripts", dir.display()),
        }
    }
    embedded()
}

/// The types the built-in scripts were checked against: `model.ts`, then each area's file in path
/// order. `cat psycho/model.ts psycho/model/*.ts` prints the same.
#[cfg(any(test, feature = "psycho-dev"))]
pub(crate) fn built_model() -> String {
    let model = |path: &str| path == "model.ts" || path.starts_with("model/");
    EMBEDDED.iter().filter(|(path, _)| model(path)).map(|(_, text)| *text).collect()
}

/// [`built_model`] of a scripts folder, or `None` when it has no `model.ts`.
#[cfg(any(test, feature = "psycho-dev"))]
pub(crate) fn disk_model(dir: &std::path::Path) -> Option<String> {
    let mut model = std::fs::read_to_string(dir.join("model.ts")).ok()?;
    let mut areas: Vec<_> = std::fs::read_dir(dir.join("model"))
        .into_iter()
        .flatten()
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|path| path.extension().is_some_and(|e| e == "ts"))
        .collect();
    areas.sort_by(|a, b| a.file_name().cmp(&b.file_name()));
    for path in areas {
        model.push_str(&std::fs::read_to_string(path).unwrap_or_default());
    }
    Some(model)
}

/// What a Discobox Dev build says when the scripts folder's model (written by `cargo test`
/// from the Rust types) isn't the one built in: the scripts may use fields this build doesn't
/// send, or miss ones it does.
#[cfg(any(test, feature = "psycho-dev"))]
pub(crate) fn model_mismatch(built: &str, disk: Option<&str>) -> Option<String> {
    use sha2::{Digest, Sha256};
    let short = |text: &str| format!("{:x}", Sha256::digest(text))[..8].to_owned();
    match disk {
        Some(disk) if disk == built => None,
        Some(disk) => Some(format!(
            "This build doesn’t match your scripts: psycho/model.ts is {} in your folder and {} in the build. \
             Get the Discobox Dev build for your commit.",
            short(disk),
            short(built)
        )),
        None => Some("Your scripts folder has no model.ts, so this build can’t check that it matches.".into()),
    }
}

#[cfg(feature = "psycho-dev")]
pub(super) mod dev {
    use std::cell::Cell;
    use std::path::PathBuf;

    /// `--psycho-dir`, then `DISCOBOX_PSYCHO_DIR`, then (debug builds) the source tree's `psycho/`.
    fn requested() -> Option<PathBuf> {
        crate::flag("psycho-dir")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("DISCOBOX_PSYCHO_DIR").map(PathBuf::from))
            .or_else(source_tree)
    }

    #[cfg(debug_assertions)]
    fn source_tree() -> Option<PathBuf> {
        Some(concat!(env!("CARGO_MANIFEST_DIR"), "/psycho").into())
    }

    #[cfg(not(debug_assertions))]
    fn source_tree() -> Option<PathBuf> {
        None
    }

    /// The scripts folder to load and watch, when it has an `init.tsx`.
    pub fn dir() -> Option<PathBuf> {
        requested().filter(|dir| dir.join("init.tsx").is_file())
    }

    thread_local! {
        static REPORTED: Cell<u64> = const { Cell::new(0) };
        static CHECKED: Cell<Option<u64>> = const { Cell::new(None) };
    }

    /// At start and after each reload: what to say about the scripts folder, if anything, and
    /// whether it is a problem.
    pub fn check(script: &rune_psychoscript::Script) -> Option<(String, bool)> {
        let reloads = script.metrics().reloads;
        if CHECKED.replace(Some(reloads)) == Some(reloads) {
            return None;
        }
        let Some(dir) = requested() else {
            return cfg!(feature = "dev-app").then(|| {
                let text = "Discobox Dev is running its built-in scripts. Start it with --psycho-dir path/to/psycho to edit them.";
                (text.to_owned(), false)
            });
        };
        if !dir.join("init.tsx").is_file() {
            return Some((format!("{} has no init.tsx, so the built-in scripts are running.", dir.display()), true));
        }
        super::model_mismatch(&super::built_model(), super::disk_model(&dir).as_deref()).map(|text| (text, true))
    }

    /// Logs the first render after each hot reload, with its compile and swap times.
    pub fn note_reload_rendered(script: &rune_psychoscript::Script) {
        let m = script.metrics();
        if m.reloads > REPORTED.replace(m.reloads) {
            let r = m.last_reload.unwrap_or_default();
            eprintln!(
                "psycho: reloaded (compile {:.2} ms, swap {:.2} ms)",
                r.compile.as_secs_f64() * 1e3,
                r.swap.as_secs_f64() * 1e3
            );
        }
    }
}
