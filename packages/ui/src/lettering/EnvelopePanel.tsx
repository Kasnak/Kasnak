// ui-lettering (K4) × ui-fixes (owner report 2026-10-26): the envelope's options (LT-11, AR-21) in
// the function panel — they used to be a section of the properties panel and a chip of the
// envelope tool. Opened from the selection bar's Envelope button and whenever the envelope tool
// starts: the shape tiles (hover / focus previews on the canvas, a click applies — one undo step),
// "Edit points" (the envelope tool on the canvas), Remove envelope.

import { useTranslation } from 'react-i18next';
import { Check, Pencil, Rainbow, X } from 'lucide-react';
import type { Controller } from '../store/controller';
import { useApp, useController } from '../app/context';
import { useObjectEdit } from '../components/panels/useObjectEdit';
import { closeFunctionPanel, openFunctionPanel } from '../functions/functionPanel';
import { setEnvelope, singleObject } from './commands';
import { canEnvelope, isIdentityEnvelope } from './envelope';
import { EnvelopePresets } from './ObjectExtras';

export const ENVELOPE_FN = 'lettering.envelope';

export function openEnvelopePanel(c: Controller): void {
  openFunctionPanel(c, {
    id: ENVELOPE_FN,
    title: (t) => t('lettering.envelope.title'),
    icon: <Rainbow size={15} aria-hidden />,
    render: () => <EnvelopePanelBody />,
    appliesTo: (s) => !!singleObject(s),
    // Closing the function also ends the point editing on the canvas.
    onClose: () => {
      if (c.store.getState().tool === 'envelope') c.setTool('select');
    },
  });
}

function EnvelopePanelBody() {
  const { t } = useTranslation();
  const c = useController();
  const obj = useApp(singleObject);
  const tool = useApp((s) => s.tool);
  const { preview, cancel } = useObjectEdit(obj ? [obj.id] : []);
  if (!obj || !canEnvelope(obj)) return <p className="k-field-hint">{t('lettering.envelope.unavailable')}</p>;
  const env = obj.envelope && !isIdentityEnvelope(obj.envelope) ? obj.envelope : null;
  return (
    <div className="k-fn-section">
      {/* ui-fn (arrange/digitize), owner report 2026-10-27: the way out, at the top */}
      {env && (
        <div className="k-inline-actions k-decor-backout">
          <button type="button" className="k-btn small danger" onClick={() => void setEnvelope(c, [obj.id], null)}>
            <X size={13} aria-hidden /> {t('lettering.envelope.remove')}
          </button>
        </div>
      )}
      <EnvelopePresets obj={obj} preview={preview} cancel={cancel} onChosen={() => c.setTool('envelope')} />
      <p className="k-field-hint">{env ? t('lettering.envelope.editHint') : t('lettering.envelope.hint')}</p>
      <div className="k-inline-actions">
        {env && (
          <button type="button" className={`k-btn small${tool === 'envelope' ? ' active' : ''}`} aria-pressed={tool === 'envelope'} onClick={() => c.setTool(tool === 'envelope' ? 'select' : 'envelope')}>
            <Pencil size={13} aria-hidden /> {t('lettering.envelope.edit')}
          </button>
        )}
        <button type="button" className="k-btn ghost small" onClick={() => closeFunctionPanel(c, ENVELOPE_FN)}>
          <Check size={13} aria-hidden /> {t('lettering.letters.done')}
        </button>
      </div>
    </div>
  );
}
