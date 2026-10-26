// ui-decor (K5): decorative tools (phase B of wave K5) — linked copies (AR-18 … AR-20), motif runs
// and fills (OS-09, FS-10, FS-11), patterned / shaped fills (FS-05 … FS-09), two-colour blends
// (FS-18), branching and redwork (SQ-09, SQ-10), function pins and split at the needle (SM-03,
// SM-04), appliqué batching and fabric (AP-06, AP-07), lace mode (SP-02) and named styles (CU-07).
// See docs/ui.md "Decorative tools (K5)".

export { DecorLayer } from './DecorLayer';
export { buildFabricPieces, currentFabricPieces, fabricFromCommand, fabricObjects, installRendererFabrics, realisticNow, refreshFabricCache, ringsOf, FABRIC_TILE_MM } from './fabric';
export { BranchUnitInline, PinsInline } from './DecorObjectExtras';
export { LinkPanelBody, LinkKindButtons, LINK_TYPES } from './LinkPanel';
export { openLinksPanel, openMotifPanel, installLinkAutoOpen, LINKS_FN, MOTIF_FN } from './functions';
export { DecorStitchExtras } from './DecorStitchExtras';
export { MotifParams } from './MotifParams';
export { MotifPicker, MotifPreview, useBuiltinMotifs } from './MotifPicker';
export { NewMotifChoice } from './NewMotifChoice';
export { FilmBadges } from './FilmBadges';
export { SimPinActions } from './SimPinActions';
export { DesignDecorSection } from './DesignDecorSection';
export { DecorToolChip, DECOR_TOOLS } from './DecorToolChip';
export { StyleMenu, StylesPanelBody, openStylesPanel, STYLES_FN } from './StylesPanel';
export { createDecorActions, DECOR_MENU_IDS } from './actions';
export { installDecor, decorFollowers, decorNewStitch } from './install';
export { decorStore, useDecor, sanitizeDecorPrefs, DECOR_SETTING, DEFAULT_DECOR_PREFS } from './state';
export * from './linkGeometry';
export * from './links';
export * from './fills';
export * from './branches';
export * from './pins';
export * from './applique';
export * from './lace';
export * from './styles';
export * from './motifs';
export { decorEn, decorTr } from './i18n';
