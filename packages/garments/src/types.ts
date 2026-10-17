// Public types of @kasnak/garments. All lengths are millimetres; coordinates are "item
// coordinates" = the SVG user space (viewBox "0 0 width height"), origin top-left, Y down.

export interface LocalizedName {
  en: string;
  tr: string;
}

export type GarmentCategory = 'tops' | 'outerwear' | 'dresses' | 'headwear' | 'bags' | 'baby' | 'home';

export type GarmentView = 'front' | 'back' | 'corner';

export interface PointMm {
  x: number;
  y: number;
}

export interface SizeMm {
  width: number;
  height: number;
}

export interface BoundsMm {
  minX: number;
  minY: number;
  maxX: number;
  maxY: number;
}

/** An embroidery area on an item, at real size. */
export interface Placement {
  id: string;
  name: LocalizedName;
  /** Centre of the area, item coordinates (mm). */
  center: PointMm;
  /** Largest design (width × height, in the area's own rotated frame) that is industry-typical here. */
  maxSize: SizeMm;
  /** Clockwise rotation of the area in degrees (SVG convention), e.g. along a sleeve. Default 0. */
  rotationDeg?: number;
}

export interface SvgOptions {
  /** Prefix for the ids inside the SVG (default: a fresh unique prefix per call). */
  idPrefix?: string;
  /** Draw the soft drop shadow (default true). */
  shadow?: boolean;
}

export interface Garment {
  /** Unique view id, e.g. `tshirt-front`. */
  id: string;
  /** Product id shared by the views of one product, e.g. `tshirt`. */
  productId: string;
  name: LocalizedName;
  category: GarmentCategory;
  view: GarmentView;
  /**
   * The SVG document of the item in the given fabric colour (`#rgb`, `#rrggbb` or `rgb()`).
   * viewBox = `0 0 sizeMm.width sizeMm.height`, 1 unit = 1 mm, transparent background.
   * Throws a TypeError for an unsupported colour (check with `isFabricColor`).
   */
  svg(fabricColor: string, options?: SvgOptions): string;
  /** Artboard size in mm: the item at real size plus a margin for its soft shadow. */
  sizeMm: SizeMm;
  /** Bounding box of the item itself (its outline) inside the artboard. */
  itemBoundsMm: BoundsMm;
  /** The item's silhouette as SVG path data (item coordinates; union of subpaths, nonzero). */
  outline: string;
  placements: Placement[];
  /** Typical fabric colours for this item (`#rrggbb`), first = default. */
  defaultColors: string[];
  /**
   * Shading-only overlay (same viewBox, transparent elsewhere): the item's folds and volume as
   * black/white translucent layers, clipped to the outline. Draw it over the stitch render (normal
   * blending, opacity ≈ 0.6–1) so the embroidery appears to follow the fabric.
   */
  shadingMask?(fabricColor?: string, options?: SvgOptions): string;
}

/** Result of `placementTransform`. */
export interface PlacementTransform {
  /** Always 1: the design is shown at real size (mm → mm). */
  scale: 1;
  /** Translation that moves the design's bounding-box centre onto the placement centre. */
  translateMm: PointMm;
  /** Rotation (clockwise degrees) around the placement centre, applied after the translation. */
  rotationDeg: number;
  /** True when the design fits inside the placement's `maxSize`. */
  fits: boolean;
  /** Largest uniform scale (≤ 1) that would make the design fit the area. */
  fitScale: number;
  /** Design point → item point as an SVG/Canvas matrix [a, b, c, d, e, f]. */
  matrix: [number, number, number, number, number, number];
  /** The same as an SVG `transform` attribute value. */
  svgTransform: string;
}
