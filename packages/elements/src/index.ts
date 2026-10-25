// @kasnak/elements — original element library: ornaments, parametric frames and monogram layouts
// (PLAN.md D-57; docs/elements.md). Pure TypeScript data and functions on @kasnak/engine-api types.

export type {
  BuiltFrame,
  BuiltMonogram,
  ElementCategory,
  ElementDef,
  FrameDef,
  FrameOptions,
  FrameStitch,
  LetterBox,
  LocalizedName,
  MonogramColours,
  MonogramInput,
  MonogramLayoutDef,
  MonogramLayoutId,
  OrnamentRole,
} from './types';
export { CATEGORIES, CATEGORY_NAMES, ELEMENTS, elementGroupId, fold, getElement, searchElements } from './catalog';
export { FRAMES, getFrame, distanceToPath } from './frames';
export { MONOGRAM_LAYOUTS, bezierThrough, buildMonogram, estimateBox, getLayout, layoutFont, placeElement, type MonogramDeps } from './monograms';
export { ORNAMENTS } from './ornaments';
export { THREADS, localThreadName, plainThread, type ElementThread, type ThreadKey } from './threads';
export { previewBox, previewSvg, type PreviewOptions } from './preview';
export { elementDesign } from './design';
export { bakeAffine, objectBox, objectsBox, multiply, translate, scaleAbout } from './kit/objects';
export { stableUuid, UUID_RE } from './kit/ids';
export { LICENSE } from './kit/build';
