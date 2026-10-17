// SVG import options: target width and centring.

import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Import } from 'lucide-react';
import { useApp, useController } from '../../app/context';
import { Modal } from '../common/Modal';
import { NumberField, SwitchRow } from '../common/controls';
import { currentHoop } from '../../store/store';

export function SvgImportDialog({ name, text, replace, onClose }: { name: string; text: string; replace: boolean; onClose: () => void }) {
  const { t } = useTranslation();
  const c = useController();
  const hoop = useApp(currentHoop);
  const busy = useApp((s) => s.busy);
  const [keepSize, setKeepSize] = useState(false);
  const [width, setWidth] = useState(Math.round(Math.min(100, (hoop?.width ?? 100) * 0.7)));
  const [center, setCenter] = useState(true);

  const run = async () => {
    const ok = await c.importSvg(text, { target_width_mm: keepSize ? null : width, center }, replace, name);
    if (ok) onClose();
  };

  return (
    <Modal
      open
      onClose={onClose}
      title={t('svg.title')}
      description={t('svg.description', { name })}
      size="sm"
      locked={!!busy}
      footer={
        <>
          <button type="button" className="k-btn ghost" onClick={onClose}>
            {t('common.cancel')}
          </button>
          <button type="button" className="k-btn primary" disabled={!!busy} onClick={() => void run()}>
            <Import size={15} aria-hidden /> {t('svg.import')}
          </button>
        </>
      }
    >
      <SwitchRow label={t('svg.keepSize')} checked={keepSize} onChange={setKeepSize} />
      {!keepSize && (
        <NumberField
          label={t('svg.width')}
          value={width}
          min={5}
          max={Math.max(50, hoop?.width ?? 400)}
          step={1}
          decimals={0}
          unit={t('units.mm')}
          slider
          onCommit={setWidth}
        />
      )}
      <SwitchRow label={t('svg.center')} checked={center} onChange={setCenter} />
    </Modal>
  );
}
