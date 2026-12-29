// Context help (HL-05): F1 shows a card for the active tool or the focused panel — what it does,
// how to use it, and its shortcuts (custom ones included) — over the canvas, without leaving the
// app. Esc or F1 closes it; it follows tool changes while open.

import { useEffect, useMemo, useRef } from 'react';
import { useTranslation } from 'react-i18next';
import { CircleHelp, Keyboard, X } from 'lucide-react';
import { useApp, useController } from '../../app/context';
import { useActions, useShortcut } from '../../app/useActions';
import { formatCombo } from '../../app/actions';
import { helpContent, type HelpTopic } from '../../shell/help';
import { openHelp } from '../../shell/install';

export function HelpCard() {
  const { t } = useTranslation();
  const c = useController();
  const topic = useApp((s) => s.helpTopic) as HelpTopic | null;
  const tool = useApp((s) => s.tool);
  const actions = useActions();
  const helpKey = useShortcut('help.context');
  const cardRef = useRef<HTMLElement>(null);
  // While open on a tool, follow the active tool.
  useEffect(() => {
    if (topic?.startsWith('tool.') && topic !== `tool.${tool}`) openHelp(c, `tool.${tool}`);
  }, [tool, topic, c]);
  useEffect(() => {
    if (!topic) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        e.preventDefault();
        e.stopPropagation();
        openHelp(c, null);
      }
    };
    window.addEventListener('keydown', onKey, true);
    return () => window.removeEventListener('keydown', onKey, true);
  }, [topic, c]);
  const content = useMemo(() => (topic ? helpContent(t, topic, actions) : null), [topic, t, actions]);
  if (!content) return null;
  return (
    <aside ref={cardRef} className="k-help-card" role="dialog" aria-modal="false" aria-labelledby="k-help-title">
      <header className="k-help-head">
        <CircleHelp size={16} aria-hidden />
        <div className="k-help-titles">
          <span className="k-help-kind">{content.kind === 'tool' ? t('shell.help.tool') : t('shell.help.panel')}</span>
          <h3 id="k-help-title">{content.title}</h3>
        </div>
        <button type="button" className="k-icon-btn small" aria-label={t('shell.help.close')} title={`${t('shell.help.close')} (Esc)`} onClick={() => openHelp(c, null)}>
          <X size={14} />
        </button>
      </header>
      {content.what && (
        <section>
          <h4>{t('shell.help.what')}</h4>
          <p>{content.what}</p>
        </section>
      )}
      {content.steps.length > 0 && (
        <section>
          <h4>{t('shell.help.how')}</h4>
          <ul className="k-help-steps">
            {content.steps.map((s, i) => (
              <li key={i}>{s}</li>
            ))}
          </ul>
        </section>
      )}
      {content.keys.length > 0 && (
        <section className="k-key-words">
          <h4>{t('shell.help.keys')}</h4>
          <dl className="k-help-keys">
            {content.keys.map((k) => (
              <div key={k.label} className="k-help-key">
                <dt>{k.label}</dt>
                <dd>
                  {k.combos.slice(0, 2).map((combo) => (
                    <kbd key={combo} className="k-kbd">
                      {formatCombo(combo)}
                    </kbd>
                  ))}
                </dd>
              </div>
            ))}
          </dl>
        </section>
      )}
      <footer className="k-help-foot k-key-words">
        <button type="button" className="k-link-btn" onClick={() => c.openDialog({ kind: 'shortcuts' })}>
          <Keyboard size={13} aria-hidden /> {t('shell.help.allShortcuts')}
        </button>
        {helpKey && <span className="k-muted">{t('shell.help.hintF1', { key: helpKey })}</span>}
      </footer>
    </aside>
  );
}
