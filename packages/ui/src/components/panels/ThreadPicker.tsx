// Pick a palette thread (swatch row with the chosen thread's name).

import { useTranslation } from 'react-i18next';
import { useApp } from '../../app/context';
// ui-production (K3, CO-08)
import { viewPalette } from '../../production/colorways';

export function ThreadPicker({ value, onChange }: { value: number; onChange: (i: number) => void }) {
  const { t } = useTranslation();
  // ui-production (K3, CO-08): the colourway being viewed
  const palette = useApp(viewPalette);
  const cur = palette[value];
  return (
    <div className="k-thread-picker">
      <div className="k-swatch-row" role="radiogroup" aria-label={t('props.thread')}>
        {palette.map((th, i) => (
          <button
            key={i}
            type="button"
            role="radio"
            aria-checked={i === value}
            aria-label={`${i + 1}. ${th.name}`}
            title={`${i + 1}. ${th.name}${th.code ? ` · ${th.code}` : ''}`}
            className={`k-swatch${i === value ? ' selected' : ''}`}
            style={{ background: th.color }}
            onClick={() => i !== value && onChange(i)}
          />
        ))}
      </div>
      <div className="k-thread-name">
        {cur ? (
          <>
            <span className="k-thread-index">{value + 1}</span>
            {cur.name}
            {cur.brand && <span className="k-muted"> · {cur.brand}</span>}
            {cur.code && <span className="k-muted"> {cur.code}</span>}
          </>
        ) : (
          <span className="k-muted">{t('props.mixedThreads')}</span>
        )}
      </div>
    </div>
  );
}
