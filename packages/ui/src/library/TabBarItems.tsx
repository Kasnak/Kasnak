// Tab-bar items of the ui-library (K3) features (used by components/shell/TabBar.tsx):
//   LibraryTabButton — opens / closes the design library (desktop, LB-01), shown before the tabs;
//   ImportChip       — "DST · Import options" for a tab opened from a machine file (IO-07): the
//                      options come back on request and the file can be opened again with others.

import { useTranslation } from 'react-i18next';
import { FileInput, LibraryBig, TriangleAlert } from 'lucide-react';
import { useApp, useController } from '../app/context';
import { useShortcut } from '../app/useActions';
import { extension } from '../lib/format';
import { libraryApi, useLibrary } from './state';
import { toggleLibrary } from './ops';
import { editTabImport, importSourceOf } from './importOptions';

export function LibraryTabButton() {
  const { t } = useTranslation();
  const c = useController();
  const pane = useLibrary((s) => s.pane);
  const key = useShortcut('view.library');
  if (!libraryApi(c)) return null;
  const open = pane !== 'closed';
  return (
    <button
      type="button"
      className={`k-lib-tabbtn${open ? ' on' : ''}`}
      aria-pressed={open}
      title={key ? `${t('library.title')} (${key})` : t('library.title')}
      onClick={() => toggleLibrary(c)}
    >
      <LibraryBig size={15} aria-hidden />
      <span className="k-lib-tabbtn-text">{t('library.tabButton')}</span>
    </button>
  );
}

/** Is the active tab's document opened from a machine file? (re-renders when that changes) */
export function useActiveImport(): { name: string; warnings: number } | null {
  const c = useController();
  useLibrary((s) => s.importsVersion);
  useApp((s) => s.activeTab);
  const src = importSourceOf(c.engine);
  return src ? { name: src.name, warnings: src.report?.warnings.length ?? 0 } : null;
}

export function ImportChip() {
  const { t } = useTranslation();
  const c = useController();
  const src = useActiveImport();
  if (!src) return null;
  const ext = extension(src.name).toUpperCase();
  return (
    <button
      type="button"
      className={`k-lib-importchip${src.warnings ? ' warn' : ''}`}
      title={[t('library.import.chipTitle', { name: src.name }), src.warnings ? t('library.report.chipWarn', { count: src.warnings }) : ''].filter(Boolean).join('\n')}
      onClick={() => editTabImport(c)}
    >
      {src.warnings ? <TriangleAlert size={13} aria-label={t('library.report.chipWarn', { count: src.warnings })} /> : <FileInput size={13} aria-hidden />}
      <span className="k-lib-importchip-fmt">{ext}</span>
      <span className="k-lib-importchip-text">{t('library.import.chip')}</span>
    </button>
  );
}
