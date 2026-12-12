// D-71: Kasnak's own title bar on the desktop (Windows), like a browser's: the document tabs, an
// empty part that moves the window (double-click maximizes), and minimize / maximize / close.
// Only where the host draws no title bar (`HostApi.window`); the web keeps its tabs in place.

import { useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Copy, Minus, Square, X } from 'lucide-react';
import type { WindowApi } from '@kasnak/engine-api';
import { useController } from '../../app/context';
import { TabBar } from './TabBar';

/** Controls that keep their own pointer behaviour inside the title bar. */
const INTERACTIVE = 'button, input, select, textarea, a, [role="tab"], .k-tab, [data-no-drag]';

export function TitleBar() {
  const win = useController().root.host.window;
  return win ? <Bar win={win} /> : null;
}

function Bar({ win }: { win: WindowApi }) {
  const { t } = useTranslation();
  const [maximized, setMaximized] = useState(false);
  useEffect(() => win.onMaximizedChange(setMaximized), [win]);

  // Empty parts of the bar (and of the tab strip) move the window, as in a browser.
  const onMouseDown = (e: React.MouseEvent) => {
    if (e.button !== 0 || (e.target as Element).closest(INTERACTIVE)) return;
    e.preventDefault();
    if (e.detail === 2) void win.toggleMaximize();
    else void win.startDragging();
  };

  return (
    <div className="k-titlebar" onMouseDown={onMouseDown}>
      <TabBar />
      <div className="k-titlebar-drag" aria-hidden />
      <div className="k-window-controls">
        <button type="button" className="k-window-btn" aria-label={t('window.minimize')} title={t('window.minimize')} onClick={() => void win.minimize()}>
          <Minus size={16} strokeWidth={1.5} aria-hidden />
        </button>
        <button
          type="button"
          className="k-window-btn"
          aria-label={t(maximized ? 'window.restore' : 'window.maximize')}
          title={t(maximized ? 'window.restore' : 'window.maximize')}
          onClick={() => void win.toggleMaximize()}
        >
          {maximized ? <Copy size={13} strokeWidth={1.5} aria-hidden /> : <Square size={13} strokeWidth={1.5} aria-hidden />}
        </button>
        <button type="button" className="k-window-btn close" aria-label={t('window.close')} title={t('window.close')} onClick={() => void win.close()}>
          <X size={17} strokeWidth={1.5} aria-hidden />
        </button>
      </div>
    </div>
  );
}
