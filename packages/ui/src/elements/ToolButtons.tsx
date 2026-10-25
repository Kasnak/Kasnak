// ui-elements (K4): the Elements and Monogram buttons in the tool bar's lettering group. Tooltips
// (and aria-keyshortcuts) show the effective, user-rebindable shortcuts (CU-03).

import { useTranslation } from 'react-i18next';
import { CaseUpper, Shapes } from 'lucide-react';
import { useController } from '../app/context';
import { useShortcut } from '../app/useActions';
import { IconButton } from '../components/common/controls';
import { openLibrary, openPanel } from './actions';
import { elementsStore, useElements } from './state';

export function ElementsToolButtons() {
  const { t } = useTranslation();
  const c = useController();
  const open = useElements((s) => s.open);
  const monogram = useElements((s) => s.panel?.kind === 'monogram');
  const libraryKey = useShortcut('arrange.elements');
  const monogramKey = useShortcut('arrange.monogram');
  return (
    <>
      <IconButton
        label={t('elements.actions.library')}
        shortcut={libraryKey}
        aria-keyshortcuts={libraryKey}
        active={open}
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
        active={monogram}
        tipSide="right"
        className="k-tool-btn"
        tabIndex={-1}
        data-tool="monogram"
        onClick={() => {
          const cur = elementsStore(c).getState().panel;
          if (cur?.kind === 'monogram') openPanel(c, null);
          else openPanel(c, { kind: 'monogram', layout: 'classic' });
        }}
      >
        <CaseUpper size={19} strokeWidth={1.8} />
      </IconButton>
    </>
  );
}
