// MA-15: Help › Report a problem. Composes a report (version, system, the newest crash log when
// ticked, the user's words) in the function panel (non-modal, D-77); the crash screen shows the same
// body. Nothing is sent: Copy report, Show logs folder (desktop), Open issue page (the browser).

import { useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Bug, ClipboardCopy, ExternalLink, FolderOpen } from 'lucide-react';
import type { CrashStatus } from '@kasnak/engine-api';
import type { Controller } from '../store/controller';
import { useController } from '../app/context';
import { shownBuild, versionLine } from '../app/buildInfo';
import { openFunctionPanel } from '../functions/functionPanel';
import { crashesOf, issueUrl, reportText, reportTitle } from './report';

export const REPORT_FN = 'help.reportProblem';

export function openReportPanel(c: Controller): void {
  openFunctionPanel(c, {
    id: REPORT_FN,
    title: (t) => t('crash.report.title'),
    icon: <Bug size={15} aria-hidden />,
    render: () => <ReportBody />,
  });
}

/** Show the crash logs folder (desktop), with the newest log selected when there is one. */
export function revealLogs(c: Controller, status: CrashStatus | null): void {
  const target = status?.latest?.path ?? status?.folder;
  if (target && c.root.host.revealPath) void c.root.host.revealPath(target).catch(() => undefined);
}

export function ReportBody() {
  const { t, i18n } = useTranslation();
  const c = useController();
  const [status, setStatus] = useState<CrashStatus | null>(null);
  const [include, setInclude] = useState(true);
  const [what, setWhat] = useState('');
  const [copied, setCopied] = useState(false);
  useEffect(() => {
    let live = true;
    crashesOf(c.root.host)
      .status()
      .then((s) => live && setStatus(s))
      .catch(() => undefined);
    return () => {
      live = false;
    };
  }, [c]);
  const build = shownBuild(c.root.host);
  const os = status?.os || globalThis.navigator?.userAgent || '';
  const log = status?.latest ?? null;
  const text = reportText({ what, build, platform: c.engine.platform, language: i18n.language, os, log: include ? log : null });
  const canReveal = !!c.root.host.revealPath && !!status?.folder;
  return (
    <div className="k-fn-section">
      <p className="k-field-hint">
        {t('crash.report.version')}: {versionLine(build)} ({c.engine.platform})
        <br />
        {t('crash.report.system')}: {os}
      </p>
      {log ? (
        <>
          <label className="k-check">
            <input type="checkbox" checked={include} onChange={(e) => setInclude(e.target.checked)} /> {t('crash.report.include')}
          </label>
          <details className="k-mcp-snippet">
            <summary className="k-mcp-snippet-head">{log.name}</summary>
            <pre className="k-mcp-pre" aria-label={t('crash.report.showLog')}>
              {log.text}
            </pre>
          </details>
        </>
      ) : (
        status && <p className="k-field-hint">{t('crash.report.noLog')}</p>
      )}
      <div className="k-field">
        <label className="k-field-label" htmlFor="k-report-what">
          {t('crash.report.what')}
        </label>
        <textarea
          id="k-report-what"
          className="k-input k-textarea"
          rows={4}
          maxLength={4000}
          value={what}
          placeholder={t('crash.report.whatPlaceholder')}
          onChange={(e) => setWhat(e.target.value)}
        />
      </div>
      <div className="k-inline-actions">
        <button
          type="button"
          className="k-btn small primary"
          onClick={() => void c.copyText(text).then(setCopied)}
        >
          <ClipboardCopy size={14} aria-hidden /> {t('crash.report.copy')}
        </button>
        {canReveal && (
          <button type="button" className="k-btn small" onClick={() => revealLogs(c, status)}>
            <FolderOpen size={14} aria-hidden /> {t('crash.report.showFolder')}
          </button>
        )}
        <button
          type="button"
          className="k-btn small"
          onClick={() => void c.root.host.openUrl(issueUrl(reportTitle(what, build.version), text)).catch(() => undefined)}
        >
          <ExternalLink size={14} aria-hidden /> {t('crash.report.openIssue')}
        </button>
      </div>
      {copied && (
        <p className="k-field-hint" role="status">
          {t('common.copied')}
        </p>
      )}
      <p className="k-field-hint">{t('crash.report.privacy')}</p>
      <p className="k-field-hint">{t('crash.report.private')}</p>
    </div>
  );
}
