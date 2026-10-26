// ui-elements (K4/K5 phase B): element library (LB-07), elements on keys (LB-08), frames (AR-17)
// and the monogram designer (LT-20) on top of @kasnak/elements. See docs/ui.md "Elements and
// monograms".

export { installElements } from './install';
export { ElementsLibrary, ELEMENT_DRAG_TYPE, activateItem } from './ElementsPanel';
export { LIBRARY_FN, FRAME_FN, MONOGRAM_FN, SAVE_FN, closeElementsFn } from './functions';
export { createElementsActions, insertFromKey, openFrame, openLibrary, openPanel, slotActionId, slotCombo } from './actions';
export { elementsEn, elementsTr } from './i18n';
export { elementsStore, ELEMENTS_SETTINGS, KEY_SLOTS, type ElementsState, type MonogramStyle, type UserElement } from './state';
export { insertCommands, insertItem, allItems, findItem, type ElementItem } from './insert';
