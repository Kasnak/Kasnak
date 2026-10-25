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
