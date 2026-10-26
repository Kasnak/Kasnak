// ui-fixes (owner report 2026-10-26): hide / show the properties panel for more canvas. Hidden, the
// panel leaves a thin strip with the show button (KasnakApp); the state lives for the session
// (store field `propsCollapsed`, shared with the phone layout's folded sheet).

import { useTranslation } from 'react-i18next';
import { PanelRightClose, PanelRightOpen } from 'lucide-react';
import type { Controller } from '../store/controller';
import { useApp, useController } from '../app/context';

export function setPropsCollapsed(c: Controller, collapsed: boolean): void {
  if (c.store.getState().propsCollapsed !== collapsed) c.store.setState({ propsCollapsed: collapsed });
}

export function togglePropsPanel(c: Controller): void {
  setPropsCollapsed(c, !c.store.getState().propsCollapsed);
}

/** The panel header's hide button. */
export function PropsCollapseButton() {
  const { t } = useTranslation();
  const c = useController();
  return (
    <button type="button" className="k-icon-btn small k-props-collapse" aria-label={t('layout.props.collapse')} title={t('layout.props.collapse')} onClick={() => setPropsCollapsed(c, true)}>
      <PanelRightClose size={15} />
    </button>
  );
}

/** The thin strip a hidden properties panel leaves (desktop). */
export function PropsStrip() {
  const { t } = useTranslation();
  const c = useController();
  const collapsed = useApp((s) => s.propsCollapsed);
  if (!collapsed) return null;
  return (
    <div className="k-props-strip">
      <button type="button" className="k-icon-btn small" aria-label={t('layout.props.expand')} title={t('layout.props.expand')} onClick={() => setPropsCollapsed(c, false)}>
        <PanelRightOpen size={15} />
      </button>
    </div>
  );
}
