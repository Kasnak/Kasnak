// ui-hooping (K5): multi-hooping (HO-07 … HO-11), basting (HO-10) and the hoop template grid (HO-06).
// See docs/ui.md "Multi-hooping (K5)".

export { HoopingOverlay, HoopingFabric, useHasHoopings } from './HoopingOverlay';
// ui-fn (hooping/roster/font): the settings are a function panel body
export { HoopingPanelBody } from './HoopingPanel';
export { HOOPING_FN, openHoopingPanel, installHoopingFunction } from './functions';
export { DesignHoopingSection } from './DesignHoopingSection';
export { useHoopingExportChoice } from './HoopingExportChoice';
export { createHoopingActions } from './actions';
export { installHooping, loadHoopingPrefs } from './install';
export * from './commands';
export { hoopingStore, hoopingDoc, useHooping, useHoopingDoc, hoopingSettingsOf, DEFAULT_HOOPING_SETTINGS } from './state';
export { runHoopingExport, hoopingExportBlocker, hoopingFileNames, hoopingExportAvailable } from './export';
export { autoLayout, repeatLayout, nextPlacement, layoutOverlap } from './layout';
export { localPlan, uncoveredPath, filterPattern, outlineMask, maskHas } from './coverage';
export { hoopingFrame, inFrame, matchMarks, templateGrid, snapRotation } from './geometry';
export { currentPlan, uncoveredCount, shownEnginePlan } from './plan';
export { placeHoopingPattern } from './view';
export { hoopingEn, hoopingTr } from './i18n';
