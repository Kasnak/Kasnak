// wave Z (D-66): the issues list in the status bar's checks popover. One tidy row per issue — the
// object it is about, what is wrong (with the engine's numbers), its fixes on one line (the usual
// fix first, highlighted), Hide and Why?. Pointing at a row lights up its object and stitches on
// the canvas; clicking it goes through the issues from there (IssuesCanvas.tsx). The header has
// "Fix all" and "Show hidden".

import { useTranslation } from 'react-i18next';
import type { Warning } from '@kasnak/engine-api';
import { useApp, useController } from '../app/context';
import { warningText } from '../app/labels';
import { SeverityIcon } from '../components/shell/StatusBar';
import { WhyButton } from '../production/WhyButton';
import { applyFix, fixAll, issueKey, issuesStore, offeredFixes, setIssueHidden, startSteps, useIssues, useIssuesState } from './issues';

export function IssuesList({ onStep }: { onStep: () => void }) {
  const { t } = useTranslation();
  const c = useController();
  const { visible, hidden } = useIssues();
  const showHidden = useIssuesState((s) => s.showHidden);
  const fixingAll = useIssuesState((s) => s.fixingAll);
  return (
    <>
      <div className="k-issues-head">
        <h4 className="k-popover-title">{t('warnings.title')}</h4>
        {hidden.length > 0 && (
          <button type="button" className="k-btn ghost small" aria-pressed={showHidden} onClick={() => issuesStore(c).setState({ showHidden: !showHidden })}>
            {showHidden ? t('issues.hideHidden') : t('issues.showHidden', { count: hidden.length })}
          </button>
        )}
        {visible.length > 0 && (
          <button type="button" className="k-btn small primary" disabled={fixingAll} title={t('issues.fixAllHint')} onClick={() => void fixAll(c)}>
            {fixingAll ? t('issues.fixing') : t('issues.fixAll')}
          </button>
        )}
      </div>
      {visible.length === 0 && <p className="k-muted">{t('warnings.allGood')}</p>}
      <ul className="k-warning-list">
        {visible.map((w) => (
          <IssueRow key={issueKey(w)} w={w} onStep={onStep} />
        ))}
        {showHidden && hidden.map((w) => <IssueRow key={issueKey(w)} w={w} hidden onStep={onStep} />)}
      </ul>
    </>
  );
}

function IssueRow({ w, hidden, onStep }: { w: Warning; hidden?: boolean; onStep: () => void }) {
  const { t, i18n } = useTranslation();
  const c = useController();
  const all = useApp((s) => s.warnings);
  const obj = useApp((s) => (w.object ? s.design?.objects.find((o) => o.id === w.object) : undefined));
  useIssuesState((s) => s.refused); // a fix taken back leaves the row
  const fixes = hidden ? [] : offeredFixes(c, w, all);
  const name = obj ? obj.name || t(`stitch.${obj.stitch.type}`) : t('issues.design');
  const point = (on: boolean) => {
    issuesStore(c).setState({ hover: on ? issueKey(w) : null });
    void c.setHover(on && w.object ? w.object : null);
  };
  return (
    <li className={`k-issue${hidden ? ' hidden' : ''}`} onPointerEnter={() => point(true)} onPointerLeave={() => point(false)}>
      <button
        type="button"
        className="k-warning-item"
        disabled={hidden || (!w.object && !w.position)}
        title={t('issues.stepHint')}
        onClick={() => {
          point(false);
          startSteps(c, w);
          onStep();
        }}
      >
        <SeverityIcon severity={w.severity} />
        <span className="k-issue-text">
          <span className="k-issue-name">{name}</span>
          <span>{warningText(t, i18n.language, w)}</span>
        </span>
      </button>
      <div className="k-warning-fixes">
        {fixes.map((f, i) => (
          <button key={f.id} type="button" className={`k-btn small k-fix-btn${i === 0 ? ' primary' : ''}`} title={f.hint ? t(f.hint) : undefined} onClick={() => void applyFix(c, w, f)}>
            {t(f.label)}
          </button>
        ))}
        <button type="button" className="k-btn ghost small" title={hidden ? undefined : t('issues.hideHint')} onClick={() => void setIssueHidden(c, w, !hidden)}>
          {hidden ? t('issues.unhide') : t('issues.hide')}
        </button>
        {/* ui-production (K3, HL-02) */}
        <WhyButton warning={w} />
      </div>
    </li>
  );
}
