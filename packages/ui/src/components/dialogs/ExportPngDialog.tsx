// Export a PNG picture of the design (engine `renderPng`).

import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Image } from 'lucide-react';
import { useApp, useController } from '../../app/context';
import { Modal } from '../common/Modal';
import { NumberField, SwitchRow } from '../common/controls';
import { documentName } from '../../store/store';
import { safeFileStem } from '../../lib/format';

export function ExportPngDialog({ onClose }: { onClose: () => void }) {
  const { t } = useTranslation();
  const c = useController();
  const stats = useApp((s) => s.stats);
  const docName = useApp((s) => documentName(s, t('app.untitled')));
  const busy = useApp((s) => s.busy);
  const aspect = stats && stats.width_mm > 0 ? stats.height_mm / stats.width_mm : 1;
  const [width, setWidth] = useState(1600);
  const [transparent, setTransparent] = useState(true);
  const [realistic, setRealistic] = useState(c.engine.features.realisticRender);
  const height = Math.max(16, Math.round(width * aspect));

  const run = async () => {
    const ok = await c.exportPng(
      { width_px: width, height_px: height, background: transparent ? null : '#ffffff', realistic, show_jumps: false, padding_px: Math.round(width * 0.03) },
      `${safeFileStem(docName, 'design')}.png`,
    );
    if (ok) onClose();
  };

  return (
    <Modal
      open
      onClose={onClose}
      title={t('exportPng.title')}
      description={t('exportPng.description')}
      size="sm"
      locked={!!busy}
      footer={
        <>
          <button type="button" className="k-btn ghost" onClick={onClose}>
            {t('common.cancel')}
          </button>
          <button type="button" className="k-btn primary" disabled={!!busy} onClick={() => void run()}>
            <Image size={15} aria-hidden /> {t('exportPng.export')}
          </button>
        </>
      }
    >
      <NumberField label={t('exportPng.width')} value={width} min={128} max={8000} step={50} decimals={0} unit="px" onCommit={(v) => setWidth(Math.round(v))} />
      <p className="k-muted">{t('exportPng.size', { w: width, h: height })}</p>
      <SwitchRow label={t('exportPng.transparent')} checked={transparent} onChange={setTransparent} />
      {c.engine.features.realisticRender && <SwitchRow label={t('exportPng.realistic')} checked={realistic} onChange={setRealistic} />}
    </Modal>
  );
}
