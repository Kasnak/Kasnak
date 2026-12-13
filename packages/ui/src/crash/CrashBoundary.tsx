// MA-15: when the editor's React tree fails, a calm full-window message replaces it (Reload,
// Report a problem) and the error goes to the crash log through the host.

import { Component, useState, type ErrorInfo, type ReactNode } from 'react';
import { useTranslation } from 'react-i18next';
import { TriangleAlert } from 'lucide-react';
import { useController } from '../app/context';
import type { Controller } from '../store/controller';
import { ReportBody } from './ReportPanel';
import { recordError } from './report';

interface Props {
  controller: Controller;
  children: ReactNode;
}

export class CrashBoundary extends Component<Props, { failed: boolean }> {
  state = { failed: false };

  static getDerivedStateFromError(): { failed: boolean } {
    return { failed: true };
  }

  componentDidCatch(error: unknown, info: ErrorInfo): void {
    recordError(this.props.controller.root.host, 'UI crash', error, info.componentStack);
  }

  render(): ReactNode {
    return this.state.failed ? <CrashScreen /> : this.props.children;
  }
}

/** How long a web reload waits for the last autosave. */
const AUTOSAVE_WAIT_MS = 3000;

function CrashScreen() {
  const { t } = useTranslation();
  const c = useController();
  const [reporting, setReporting] = useState(false);
  const [reloading, setReloading] = useState(false);
  // Desktop documents live in the app, outside this page: a reload re-attaches them as they are.
  const desktop = c.engine.platform === 'desktop';
  const reload = async () => {
    setReloading(true);
    // Web: the documents go with the page; their autosave is offered back after the reload.
    if (!desktop) await Promise.race([c.autosave(), new Promise((r) => setTimeout(r, AUTOSAVE_WAIT_MS))]).catch(() => undefined);
    window.location.reload();
  };
  return (
    <>
      <div className="k-modal-overlay" />
      <div className="k-modal" role="alert" aria-labelledby="k-crash-title">
        <div className="k-modal-header">
          <h2 id="k-crash-title" className="k-modal-title">
            <TriangleAlert size={18} aria-hidden className="sev-warning" /> {t('crash.fatal.title')}
          </h2>
        </div>
        <div className="k-modal-body">
          <p>{t('crash.fatal.body')}</p>
          <p>{t(desktop ? 'crash.fatal.keptDesktop' : 'crash.fatal.keptWeb')}</p>
          {reporting && <ReportBody />}
        </div>
        <div className="k-modal-footer">
          <button type="button" className="k-btn" aria-expanded={reporting} onClick={() => setReporting((v) => !v)}>
            {t('crash.report.title')}
          </button>
          <button type="button" className="k-btn primary" disabled={reloading} onClick={() => void reload()}>
            {t('crash.fatal.reload')}
          </button>
        </div>
      </div>
    </>
  );
}
