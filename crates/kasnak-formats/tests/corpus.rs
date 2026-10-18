//! Round-trip validation against an **external public corpus** of real machine files.
//!
//! The other integration tests ([`roundtrip`], [`samples`]) exercise Kasnak's own writer output.
//! This one points the readers at *foreign* files produced by other software (e.g. the
//! libembroidery / pyembroidery sample sets, or files exported by Wilcom, Tajima, Melco, …) and
//! checks that:
//!   1. every file parses without error or panic, and
//!   2. re-encoding what we read and reading it back is self-consistent (`read → write → read`
//!      is equivalent under the documented normalisation).
//!
//! It is **opt-in** and self-skips when no corpus is present, so CI without the data still passes.
//!
//! ## Supplying a corpus (do not commit third-party files)
//! Point an env var at a directory of samples, or drop files into `tests/corpus/` (git-ignored):
//! ```text
//! KASNAK_CORPUS_DIR=/path/to/pyembroidery/samples cargo test -p kasnak-formats --test corpus -- --nocapture
//! ```
//! Keep third-party corpora **out of the repo** — this harness only reads whatever is present
//! locally, matching the crate's clean-room rule.

mod common;

use common::{assert_equivalent, machine_for};
use kasnak_formats::{Format, detect, read, write};
use std::path::{Path, PathBuf};

/// Directories to scan: `KASNAK_CORPUS_DIR` (if set) and the crate's `tests/corpus/`.
fn corpus_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(d) = std::env::var_os("KASNAK_CORPUS_DIR") {
        dirs.push(PathBuf::from(d));
    }
    dirs.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests").join("corpus"));
    dirs
}

/// Collect candidate files (by known extension) up to a sane cap, recursing one level deep.
fn collect(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect(&path, out);
        } else if path.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase()).is_some_and(|e| {
            matches!(e.as_str(), "dst" | "exp" | "vp3" | "pes" | "pec" | "jef" | "tap" | "sew" | "u01")
                || (e.len() == 3 && e.starts_with('u') && e[1..].bytes().all(|b| b.is_ascii_digit()))
        }) {
            out.push(path);
        }
        if out.len() >= 5000 {
            return;
        }
    }
}

#[test]
fn external_corpus_parses_and_round_trips() {
    let mut files = Vec::new();
    for dir in corpus_dirs() {
        collect(&dir, &mut files);
    }
    files.sort();
    files.dedup();

    if files.is_empty() {
        eprintln!(
            "corpus: no files found; set KASNAK_CORPUS_DIR or drop samples in tests/corpus/ to enable. Skipping."
        );
        return;
    }

    let (mut parsed, mut round_tripped, mut skipped) = (0usize, 0usize, 0usize);
    let mut parse_failures: Vec<String> = Vec::new();

    for path in &files {
        let Ok(bytes) = std::fs::read(path) else { continue };
        let name = path.file_name().and_then(|n| n.to_str());
        let Some(format) = detect(&bytes, name) else {
            skipped += 1;
            continue;
        };

        // 1. Must parse without error (readers never panic by contract; a hard error on a
        //    well-formed public sample is a real defect worth surfacing).
        let p1 = match read(format, &bytes) {
            Ok(p) => p,
            Err(e) => {
                parse_failures.push(format!("{}: {e}", path.display()));
                continue;
            }
        };
        parsed += 1;

        // A valid read always ends with exactly one End.
        assert_eq!(
            p1.commands.last().map(|c| c.kind),
            Some(kasnak_core::CmdKind::End),
            "{}: read pattern does not end with End",
            path.display()
        );

        // 2. Self-consistency: our write → read reproduces what we read, under the same machine
        //    profile and the documented normalisation. This validates the writer/reader pair on
        //    real-world geometry rather than only synthetic designs.
        //    Read-only formats go through their closest writable relative (SEW → JEF: same
        //    stitch encoding and palette; U01 → DST: no colours, trims kept).
        let target = match format {
            Format::Sew => Format::Jef,
            Format::U01 => Format::Dst,
            f => f,
        };
        let m = machine_for(target);
        let reencoded = write(target, &p1, &m)
            .unwrap_or_else(|e| panic!("{}: re-encoding a parsed design failed: {e}", path.display()));
        let p2 = read(target, &reencoded)
            .unwrap_or_else(|e| panic!("{}: reading our own re-encode failed: {e}", path.display()));
        assert_equivalent(target, &m, &p1, &p2);
        round_tripped += 1;
    }

    eprintln!(
        "corpus: {} files, {parsed} parsed, {round_tripped} round-tripped, {skipped} unrecognised, {} parse errors",
        files.len(),
        parse_failures.len()
    );
    for f in &parse_failures {
        eprintln!("  parse error: {f}");
    }

    // We found files but recognised none: the corpus is likely the wrong kind of data.
    assert!(parsed > 0, "corpus had {} files but none parsed as a supported format", files.len());
    // Fail if a recognised file could not be parsed: foreign well-formed samples must read.
    assert!(parse_failures.is_empty(), "{} corpus file(s) failed to parse (see above)", parse_failures.len());
}
