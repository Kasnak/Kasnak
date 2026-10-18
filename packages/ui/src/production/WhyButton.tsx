// "Why?" on a validation warning (HL-02): what it means at the machine and what usually causes
// it, in plain words (EN / TR per warning code), the one-click fixes right there (CV-22) and —
// when the assistant is set up — "Ask the assistant".

import { useTranslation } from 'react-i18next';
import * as Popover from '@radix-ui/react-popover';
import { CircleHelp, Sparkles } from 'lucide-react';
import type { Warning } from '@kasnak/engine-api';
import { useApp, useController } from '../app/context';
import { warningText } from '../app/labels';
import { fixesFor } from '../shell/fixes';
import { askAssistant, assistantAvailable, whyKeys } from './warnings';

export function WhyButton({ warning }: { warning: Warning }) {
  const { t, i18n } = useTranslation();
  const c = useController();
  const warnings = useApp((s) => s.warnings);
  const canAsk = useApp(() => assistantAvailable(c));
  const keys = whyKeys(warning.code);
  const fixes = fixesFor(c, warning, warnings).filter((f) => f.id !== 'show');
  return (
    <Popover.Root>
      <Popover.Trigger className="k-link-btn k-prod-why-btn" aria-label={t('prod.why.buttonFor', { warning: warningText(t, i18n.language, warning) })}>
        <CircleHelp size={12} aria-hidden /> {t('prod.why.button')}
      </Popover.Trigger>
      <Popover.Portal>
        <Popover.Content className="k-popover k-prod-why" side="top" align="start" sideOffset={6} collisionPadding={8}>
          <h4 className="k-popover-title">{t('prod.why.title')}</h4>
          <p>{t(keys.why)}</p>
          <p className="k-muted">{t(keys.cause)}</p>
          {fixes.length > 0 && (
            <div className="k-warning-fixes">
              {fixes.map((f) => (
                <Popover.Close key={f.id} asChild>
                  <button type="button" className="k-btn small k-fix-btn" title={f.hint ? t(f.hint) : undefined} onClick={() => void f.run()}>
                    {t(f.label)}
                  </button>
                </Popover.Close>
              ))}
            </div>
          )}
          {canAsk && (
            <Popover.Close asChild>
              <button type="button" className="k-btn ghost small" onClick={() => void askAssistant(c, warning)}>
                <Sparkles size={14} aria-hidden /> {t('prod.why.ask')}
              </button>
            </Popover.Close>
          )}
        </Popover.Content>
      </Popover.Portal>
    </Popover.Root>
  );
}
