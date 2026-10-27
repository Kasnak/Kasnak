// An image dropped on the canvas (D-36): trace it by hand (tracing image under the design) or
// let Kasnak turn it into embroidery (desktop).

import { useTranslation } from 'react-i18next';
import { ImageUp, Wand2 } from 'lucide-react';
import { useController } from '../../app/context';
import { Modal } from '../common/Modal';
import { useObjectUrl } from '../common/useObjectUrl';
import { imageMime } from '../../lib/image';
import { openAutoDigitize } from '../panels/AutoDigitizePanel';

export function ImageDropDialog({ name, bytes, onClose }: { name: string; bytes: Uint8Array; onClose: () => void }) {
  const { t } = useTranslation();
  const c = useController();
  const url = useObjectUrl(bytes, imageMime(bytes));
  const canDigitize = c.engine.features.autoDigitize;
  return (
    <Modal
      open
      onClose={onClose}
      title={t('backdrop.askTitle')}
      description={t(canDigitize ? 'backdrop.askDescription' : 'backdrop.askDescriptionWeb')}
      size="sm"
      footer={
        <>
          <button type="button" className="k-btn ghost" onClick={onClose}>
            {t('common.cancel')}
          </button>
          {canDigitize && (
            <button
              type="button"
              className="k-btn"
              onClick={() => {
                // ui-fn (arrange/digitize): image → embroidery is a function panel now (this dialog closes)
                onClose();
                openAutoDigitize(c, { name, bytes });
              }}
            >
              <Wand2 size={15} aria-hidden /> {t('backdrop.useDigitize')}
            </button>
          )}
          <button
            type="button"
            className="k-btn primary"
            autoFocus
            onClick={() => {
              onClose();
              void c.addBackdrop(name, bytes);
            }}
          >
            <ImageUp size={15} aria-hidden /> {t('backdrop.useTracing')}
          </button>
        </>
      }
    >
      <div className="k-image-drop">
        {url ? <img className="k-emb-preview" src={url} alt={name} /> : null}
        <span className="k-muted">{name}</span>
      </div>
    </Modal>
  );
}
