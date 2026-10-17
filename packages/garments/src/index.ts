// @kasnak/garments — original product artwork for the product preview (PLAN.md D-37).

export type {
  BoundsMm,
  Garment,
  GarmentCategory,
  GarmentView,
  LocalizedName,
  Placement,
  PlacementTransform,
  PointMm,
  SizeMm,
  SvgOptions,
} from './types';
export { CATEGORY_NAMES, GARMENTS, getGarment, productViews } from './catalog';
export { placementCorners, placementTransform } from './placement';
export { FABRIC_COLORS, type FabricColor } from './palette';
export { isFabricColor, normalizeColor } from './kit/color';
