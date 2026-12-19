//! Memo of shaped glyph parts (D-64 regeneration speed).
//!
//! Sewing a converted-font letter (routes, width profiles, rails), deciding an outline glyph's
//! stitch (skeleton) and outlining hollow letters (area unions) cost far more than placing the
//! result. The parts of a glyph depend only on the font, the glyph and the size / stitch
//! settings, so they are kept here, in glyph-local millimetres, keyed by a hash of exactly
//! those inputs: editing a text re-sews only the letters that changed, and a cached result is
//! identical to a fresh one (pure memoisation, D-45 safe).
//!
//! The memo is process-wide and bounded ([`MAX_ENTRIES`]; cleared when full).

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::{Arc, Mutex};

use crate::layout::Part;

/// Largest number of glyphs kept.
pub const MAX_ENTRIES: usize = 8192;

static PARTS: Mutex<Option<HashMap<u64, Arc<Vec<Part>>>>> = Mutex::new(None);

/// A key builder (SipHash with fixed keys: stable within and across runs).
pub(crate) struct Key(DefaultHasher);

impl Key {
    pub(crate) fn new(kind: &str) -> Key {
        let mut h = DefaultHasher::new();
        kind.hash(&mut h);
        // Glyphs sewn with the portable maths differ from the system's (D-120).
        kasnak_core::fmath::portable().hash(&mut h);
        Key(h)
    }

    pub(crate) fn f(mut self, v: f64) -> Key {
        v.to_bits().hash(&mut self.0);
        self
    }

    pub(crate) fn u(mut self, v: u64) -> Key {
        v.hash(&mut self.0);
        self
    }

    pub(crate) fn s(mut self, v: &str) -> Key {
        v.hash(&mut self.0);
        self
    }

    pub(crate) fn path(mut self, p: &kasnak_core::Path) -> Key {
        for s in &p.subpaths {
            s.closed.hash(&mut self.0);
            s.nodes.len().hash(&mut self.0);
            for n in &s.nodes {
                for q in [Some(n.p), n.h_in, n.h_out].into_iter().flatten() {
                    q.x.to_bits().hash(&mut self.0);
                    q.y.to_bits().hash(&mut self.0);
                }
            }
        }
        self
    }

    /// A copy of this key extended with `v` (for per-glyph keys from a per-text prefix).
    pub(crate) fn clone_with(&self, v: u64) -> Key {
        Key(self.0.clone()).u(v)
    }

    pub(crate) fn finish(&self) -> u64 {
        self.0.finish()
    }
}

/// The parts for `key`, computed by `make` on a miss.
pub(crate) fn parts(key: &Key, make: impl FnOnce() -> Vec<Part>) -> Vec<Part> {
    let k = key.finish();
    if let Ok(guard) = PARTS.lock()
        && let Some(hit) = guard.as_ref().and_then(|m| m.get(&k))
    {
        return hit.as_ref().clone();
    }
    let made = make();
    if let Ok(mut guard) = PARTS.lock() {
        let map = guard.get_or_insert_with(HashMap::new);
        if map.len() >= MAX_ENTRIES {
            map.clear();
        }
        map.insert(k, Arc::new(made.clone()));
    }
    made
}

/// Compute the parts of several glyphs not memoised yet and memoise them — on desktop on up to
/// [`MAX_THREADS`] threads (the first use of a hollow-outline text, D-64), on the web one after
/// the other. Every job computes exactly what [`parts`] would, so results are identical.
pub(crate) fn prefill<F>(jobs: Vec<(Key, F)>)
where
    F: FnOnce() -> Vec<Part> + Send,
{
    let mut seen = std::collections::HashSet::new();
    let jobs: Vec<(u64, F)> =
        jobs.into_iter().map(|(k, f)| (k.finish(), f)).filter(|(k, _)| seen.insert(*k)).collect();
    let jobs: Vec<(u64, F)> = {
        let guard = PARTS.lock().ok();
        let known = |k: &u64| guard.as_ref().and_then(|g| g.as_ref()).is_some_and(|m| m.contains_key(k));
        jobs.into_iter().filter(|(k, _)| !known(k)).collect()
    };
    if jobs.is_empty() {
        return;
    }
    let done = run_jobs(jobs);
    if let Ok(mut guard) = PARTS.lock() {
        let map = guard.get_or_insert_with(HashMap::new);
        if map.len() + done.len() >= MAX_ENTRIES {
            map.clear();
        }
        for (k, parts) in done {
            map.entry(k).or_insert_with(|| Arc::new(parts));
        }
    }
}

/// Largest number of threads [`prefill`] uses.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub const MAX_THREADS: usize = 8;

#[cfg(not(target_arch = "wasm32"))]
fn run_jobs<F>(jobs: Vec<(u64, F)>) -> Vec<(u64, Vec<Part>)>
where
    F: FnOnce() -> Vec<Part> + Send,
{
    let threads =
        std::thread::available_parallelism().map_or(1, |n| n.get()).min(MAX_THREADS).min(jobs.len());
    if threads <= 1 {
        return jobs.into_iter().map(|(k, f)| (k, f())).collect();
    }
    // Deal the jobs round-robin so expensive and cheap glyphs spread evenly.
    let mut buckets: Vec<Vec<(u64, F)>> = (0..threads).map(|_| Vec::new()).collect();
    for (i, job) in jobs.into_iter().enumerate() {
        buckets[i % threads].push(job);
    }
    // Workers take the caller's maths with them (D-120).
    let portable = kasnak_core::fmath::portable();
    std::thread::scope(|s| {
        let handles: Vec<_> = buckets
            .into_iter()
            .map(|b| {
                s.spawn(move || {
                    let _maths = kasnak_core::fmath::Scope::set(portable);
                    b.into_iter().map(|(k, f)| (k, f())).collect::<Vec<_>>()
                })
            })
            .collect();
        handles.into_iter().flat_map(|h| h.join().unwrap_or_default()).collect()
    })
}

#[cfg(target_arch = "wasm32")]
fn run_jobs<F>(jobs: Vec<(u64, F)>) -> Vec<(u64, Vec<Part>)>
where
    F: FnOnce() -> Vec<Part> + Send,
{
    jobs.into_iter().map(|(k, f)| (k, f())).collect()
}
