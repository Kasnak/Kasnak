// ui-fixes (owner report 2026-10-26): the right-panel layout of the owner report — the function
// panel (one design function's settings over the canvas, attached to the properties panel), the
// selection bar, the transform bar, the hidden properties panel's strip. See docs/ui.md
// "Panel layout: function panel, selection bar, fold-away groups".

export {
  openFunctionPanel,
  closeFunctionPanel,
  isFunctionPanelOpen,
  setFunctionPanelCollapsed,
  toggleFunctionPanel,
  useFunctionPanel,
  functionPanelStore,
  FUNCTION_PANEL_SETTING,
  type FunctionSpec,
  type FunctionPanelState,
} from './functionPanel';
export { FunctionPanelHost } from './FunctionPanelHost';
export { PropsStrip, PropsCollapseButton, setPropsCollapsed, togglePropsPanel } from './PropsToggle';
export { installFunctions } from './install';
export { layoutEn, layoutTr } from './i18n';
