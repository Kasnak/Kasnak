//! Guard for D-120: the crates that turn a design into stitches call the maths functions whose
//! results differ between systems only through `kasnak_core::fmath::KMath` (`x.k_sin()`, not
//! `x.sin()`), so designs at defaults v10 sew the same everywhere. Test code is not checked: files
//! named `*test*.rs`, and everything after the first `#[cfg(test)]` of a file.

use std::path::Path;

const CRATES: &[&str] = &[
    "kasnak-core",
    "kasnak-geom",
    "kasnak-stitch",
    "kasnak-plan",
    "kasnak-text",
    "kasnak-engine",
    "kasnak-formats",
];

const SYSTEM_MATHS: &[&str] = &[
    ".sin(",
    ".cos(",
    ".tan(",
    ".asin(",
    ".acos(",
    ".atan(",
    ".atan2(",
    ".sin_cos(",
    ".hypot(",
    ".exp(",
    ".exp2(",
    ".exp_m1(",
    ".ln(",
    ".ln_1p(",
    ".log2(",
    ".log10(",
    ".powf(",
    ".cbrt(",
    ".sinh(",
    ".cosh(",
    ".tanh(",
];

fn rust_files(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

#[test]
fn generation_crates_use_portable_maths() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut found = Vec::new();
    for name in CRATES {
        let mut files = Vec::new();
        rust_files(&crates.join(name).join("src"), &mut files);
        for file in files {
            let file_name = file.file_name().unwrap().to_string_lossy();
            if file_name.contains("test") || file_name == "fmath.rs" {
                continue;
            }
            let text = std::fs::read_to_string(&file).unwrap();
            for (i, line) in text.lines().enumerate() {
                if line.trim_start().starts_with("#[cfg(test)]") {
                    break;
                }
                let code = line.split("//").next().unwrap_or("");
                if let Some(call) = SYSTEM_MATHS.iter().find(|m| code.contains(*m)) {
                    found.push(format!("{}:{}: {call}", file.display(), i + 1));
                }
            }
        }
    }
    assert!(
        found.is_empty(),
        "use the KMath methods of kasnak_core::fmath (x.k_sin() for x.sin()) in generation code (D-120):\n{}",
        found.join("\n")
    );
}
