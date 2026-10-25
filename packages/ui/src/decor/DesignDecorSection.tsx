// ui-decor (K5): the Design panel's decorative settings: free-standing lace mode (SP-02 —
// `settings.lace`, lattice preset for new fills, lace checks), the motifs and fill patterns in the
// design (D-60; remove unused ones) and the named styles shared with it (CU-07, "Manage styles…").

import { useTranslation } from 'react-i18next';
import { Settings2, Trash2 } from 'lucide-react';
import { useApp, useController } from '../app/context';
import { Section, SwitchRow } from '../components/common/controls';
import { setLace } from './lace';
import { MotifPreview } from './MotifPicker';
import { motifName, removeDesignMotif, usedMotifIds } from './motifs';
import { decorStore } from './state';

export function DesignDecorSection() {
  const { t } = useTranslation();
  const c = useController();
  const design = useApp((s) => s.design);
  if (!design) return null;
  const lace = design.settings.lace === true;
  const motifs = design.motifs ?? [];
  const used = usedMotifIds(design);
  const styles = design.styles?.length ?? 0;
  return (
    <Section title={t('decor.design.title')}>
      <SwitchRow label={t('decor.lace.mode')} hint={t(lace ? 'decor.lace.onHint' : 'decor.lace.hint')} checked={lace} onChange={(v) => void setLace(c, v)} />
      {motifs.length > 0 && (
        <div className="k-decor-design-motifs">
          <span className="k-field-label">{t('decor.design.motifs', { count: motifs.length })}</span>
          <ul>
            {motifs.map((m) => {
              const n = motifName(t, m);
              return (
                <li key={m.id} className="k-decor-design-motif">
                  <MotifPreview entry={{ ...m, label: n }} size={22} />
                  <span>{n}</span>
                  <span className="k-muted">{t(m.kind === 'pattern' ? 'decor.design.pattern' : 'decor.design.motif')}</span>
                  <button
                    type="button"
                    className="k-icon-btn small"
                    disabled={used.has(m.id)}
                    aria-label={t('decor.design.removeMotif', { name: n })}
                    title={used.has(m.id) ? t('decor.design.motifInUse') : t('decor.design.removeMotif', { name: n })}
                    onClick={() => void removeDesignMotif(c, m.id)}
                  >
                    <Trash2 size={13} />
                  </button>
                </li>
              );
            })}
          </ul>
        </div>
      )}
      <div className="k-field-row">
        <span className="k-field-hint">{styles ? t('decor.design.styles', { count: styles }) : t('decor.design.noStyles')}</span>
        <button type="button" className="k-btn ghost small" onClick={() => decorStore(c).setState({ stylesOpen: true })}>
          <Settings2 size={14} aria-hidden /> {t('decor.styles.manage')}
        </button>
      </div>
    </Section>
  );
}
