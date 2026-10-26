// ui-elements (K4): the Elements and Monogram buttons in the tool bar's lettering group. They open
// and close the element library / monogram designer in the function panel (pressed while shown).
// Tooltips (and aria-keyshortcuts) show the effective, user-rebindable shortcuts (CU-03).

import { useTranslation } from 'react-i18next';
import { CaseUpper, Shapes } from 'lucide-react';
import { useController } from '../app/context';
import { useShortcut } from '../app/useActions';
import { IconButton } from '../components/common/controls';
import { isFunctionPanelOpen, setFunctionPanelCollapsed, useFunctionPanel } from '../functions/functionPanel';
import { LIBRARY_FN, MONOGRAM_FN, isElementsFnShown, openLibrary, openPanel } from './functions';

export function ElementsToolButtons() {
  const { t } = useTranslation();
  const c = useController();
  const shown = useFunctionPanel((s) => (s.collapsed ? null : (s.current?.id ?? null)));
  const libraryKey = useShortcut('arrange.elements');
  const monogramKey = useShortcut('arrange.monogram');
  return (
    <>
      <IconButton
        label={t('elements.actions.library')}
        shortcut={libraryKey}
        aria-keyshortcuts={libraryKey}
        active={shown === LIBRARY_FN}
        tipSide="right"
        className="k-tool-btn"
        tabIndex={-1}
        data-tool="elements"
        onClick={() => openLibrary(c)}
      >
        <Shapes size={19} strokeWidth={1.8} />
      </IconButton>
      <IconButton
        label={t('elements.toolbar.monogram')}
        shortcut={monogramKey}
        aria-keyshortcuts={monogramKey}
        active={shown === MONOGRAM_FN}
        tipSide="right"
        className="k-tool-btn"
        tabIndex={-1}
        data-tool="monogram"
        onClick={() => {
          if (isElementsFnShown(c, MONOGRAM_FN)) openPanel(c, null);
          // hidden behind its tab: bring it back with its values
          else if (isFunctionPanelOpen(c, MONOGRAM_FN)) setFunctionPanelCollapsed(c, false);
          else openPanel(c, { kind: 'monogram', layout: 'classic' });
        }}
      >
        <CaseUpper size={19} strokeWidth={1.8} />
      </IconButton>
    </>
  );
}
