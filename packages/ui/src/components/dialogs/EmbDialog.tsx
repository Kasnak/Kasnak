// EMB files (PLAN D-34): the design data inside is encrypted by its vendor, so Kasnak never opens
// it. The dialog shows the embedded preview and metadata, explains how to get the stitches out
// (export VP3/DST/PES in the original software) and — on desktop — offers to auto-digitize the
// small preview picture.

import { useTranslation } from 'react-i18next';
import { FileLock2, ImageUp, Wand2 } from 'lucide-react';
import type { EmbInfo } from '@kasnak/engine-api';
import { useController } from '../../app/context';
import { Modal } from '../common/Modal';
import { useObjectUrl } from '../common/useObjectUrl';
import { openAutoDigitize } from '../panels/AutoDigitizePanel';

export function EmbDialog({ name, info, onClose }: { name: string; info: EmbInfo | null; onClose: () => void }) {
  const { t } = useTranslation();
  const c = useController();
  const preview = info?.previewJpeg ?? null;
  const url = useObjectUrl(preview, 'image/jpeg');
  const canDigitize = !!preview && c.engine.features.autoDigitize;
  // Without image to embroidery (web) the preview can still be traced (UX F22).
  const canTrace = !!preview && !canDigitize && c.backdropSupported;
  const digitize = () => {
    if (!preview) return;
    // ui-fn (arrange/digitize): image → embroidery is a function panel now (this dialog closes)
    onClose();
    openAutoDigitize(c, { name: `${name.replace(/\.[^.]+$/, '')}.jpg`, bytes: preview, fromEmb: true });
  };
  const meta: [string, string][] = [];
  if (info?.title) meta.push([t('emb.titleLabel'), info.title]);
  if (info?.author) meta.push([t('emb.author'), info.author]);
  if (info?.subject) meta.push([t('emb.subject'), info.subject]);
  if (info?.comments) meta.push([t('emb.comments'), info.comments]);

  return (
    <Modal
      open
      onClose={onClose}
      title={t('emb.title', { name })}
      size="sm"
      footer={
        <>
          <button type="button" className={canDigitize || canTrace ? 'k-btn ghost' : 'k-btn primary'} autoFocus={!canDigitize && !canTrace} onClick={onClose}>
            {t('common.close')}
          </button>
          {canTrace && (
            <button
              type="button"
              className="k-btn primary"
              autoFocus
              onClick={() => {
                onClose();
                if (preview) void c.addBackdrop(`${name.replace(/\.[^.]+$/, '')}.jpg`, preview);
              }}
            >
              <ImageUp size={15} aria-hidden /> {t('emb.useTracing')}
            </button>
          )}
          {canDigitize && (
            <button type="button" className="k-btn primary" autoFocus onClick={digitize}>
              <Wand2 size={15} aria-hidden /> {t('emb.digitize')}
            </button>
          )}
        </>
      }
    >
      <div className="k-emb">
        {url ? (
          <img className="k-emb-preview" src={url} alt={t('emb.previewAlt', { name })} />
        ) : (
          <div className="k-emb-preview empty" aria-hidden>
            <FileLock2 size={32} />
          </div>
        )}
        <div className="k-emb-text">
          {meta.length > 0 && (
            <dl className="k-emb-meta">
              {meta.map(([k, v]) => (
                <div key={k}>
                  <dt>{k}</dt>
                  <dd>{v}</dd>
                </div>
              ))}
            </dl>
          )}
          <p>{t('emb.explain')}</p>
          <p className="k-muted">{t('emb.viewer')}</p>
          {canDigitize && <p className="k-note">{t('emb.digitizeHint')}</p>}
        </div>
      </div>
    </Modal>
  );
}
