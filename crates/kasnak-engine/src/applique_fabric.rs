//! Appliqué fabric under the stitches (AP-07): the fabric pieces of appliqué objects as
//! `kasnak_render::FabricRegion`s for every realistic picture the engine makes (PNG export and
//! product preview through `render_png`, the `.kas` preview and OS thumbnail, report pictures).
//!
//! - A region is the object's closed outline after transform and envelope (`outlines_of`,
//!   rings with ≥ 3 points; inner rings are holes), in `design.objects` order (later pieces lie
//!   on top); hidden objects and guides are skipped, as are appliqués without a fabric.
//! - Fill: the fabric photo (`AppliqueFabric::image`, a design asset) tiled every
//!   `FABRIC_TILE_MM` (40 mm, as on the canvas), else its colour. A photo that is missing or
//!   cannot be decoded falls back to the colour, then to `FABRIC_FALLBACK` (light linen).
//! - Photos are decoded once (`kasnak_image::decode_rgba`, same decoder and limits as image
//!   import), cut to their centre square and kept at ≤ [`TILE_MAX_PX`] px per side, cached by
//!   asset name (names are content hashes, so a cached tile never goes stale).

use crate::Engine;
use kasnak_core::{Polyline, StitchKind};
use kasnak_render::{FABRIC_FALLBACK, FABRIC_TILE_MM, FabricFill, FabricRegion, FabricTile};
use std::sync::Arc;

/// Longest side of a cached fabric tile (pixels).
pub const TILE_MAX_PX: u32 = 1024;
/// Cached tiles at most (the cache is cleared when it grows beyond this).
const MAX_CACHED_TILES: usize = 16;

impl Engine {
    /// Fabric pieces of the visible appliqué objects that have a fabric (AP-07), in design
    /// order, for drawing under the stitches. Empty for designs without appliqué fabrics.
    pub fn applique_fabrics(&mut self) -> Vec<FabricRegion> {
        let _maths = self.maths();
        let design = self.design.clone();
        let mut out = Vec::new();
        for o in design.objects.iter().filter(|o| o.visible && !o.guide) {
            let StitchKind::Applique(p) = &o.stitch else { continue };
            let Some(fabric) = &p.fabric else { continue };
            if fabric.image.is_none() && fabric.color.is_none() {
                continue;
            }
            let Ok(outlines) = self.outlines_of(o) else { continue };
            let rings: Vec<Vec<kasnak_core::Point>> = outlines
                .iter()
                .filter(|l: &&Polyline| l.closed && l.points.len() >= 3)
                .map(|l| l.points.clone())
                .collect();
            if rings.is_empty() {
                continue;
            }
            let tile = fabric.image.as_deref().and_then(|name| self.fabric_tile(name));
            let fill = match (tile, fabric.color) {
                (Some(tile), _) => FabricFill::Tile { tile, size_mm: FABRIC_TILE_MM },
                (None, Some(c)) => FabricFill::Color(c),
                (None, None) => FabricFill::Color(FABRIC_FALLBACK),
            };
            out.push(FabricRegion { rings, fill });
        }
        out
    }

    /// The decoded, cached tile of a fabric photo asset (`None` when missing or unreadable).
    fn fabric_tile(&mut self, asset: &str) -> Option<Arc<FabricTile>> {
        if let Some(t) = self.fabric_tiles.get(asset) {
            return t.clone();
        }
        let bytes = self.assets.get(asset)?.clone();
        let tile = kasnak_image::decode_rgba(&bytes)
            .ok()
            .and_then(|(w, h, rgba)| FabricTile::square(w, h, rgba, TILE_MAX_PX))
            .map(Arc::new);
        if self.fabric_tiles.len() >= MAX_CACHED_TILES {
            self.fabric_tiles.clear();
        }
        self.fabric_tiles.insert(asset.to_string(), tile.clone());
        tile
    }
}
