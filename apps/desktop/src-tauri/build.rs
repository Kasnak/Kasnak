use std::process::Command;

fn git(args: &[&str]) -> Option<String> {
    let out = Command::new("git").args(args).output().ok().filter(|o| o.status.success())?;
    let text = String::from_utf8(out.stdout).ok()?.trim().to_string();
    (!text.is_empty()).then_some(text)
}

fn main() {
    // MA-15: the commit in crash logs, like scripts/build-info.mjs ("dev" outside a git checkout).
    // shortcut: no "+" for uncommitted changes (the UI's report has it); add it if Rust-only
    // builds from dirty trees need telling apart.
    let commit = git(&["rev-parse", "--short", "HEAD"]).unwrap_or_else(|| "dev".into());
    println!("cargo:rustc-env=KASNAK_COMMIT={commit}");
    // Every commit and checkout appends to the HEAD reflog.
    if let Some(reflog) = git(&["rev-parse", "--git-path", "logs/HEAD"]) {
        println!("cargo:rerun-if-changed={reflog}");
    }
    tauri_build::build();
}
