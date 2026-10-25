// A compact thread chooser for the frame and monogram panels: the design's palette, the element
// colours, another colour (colour input) and, optionally, "own colours" (null).

import { useId } from 'react';
import { useTranslation } from 'react-i18next';
import * as Popover from '@radix-ui/react-popover';
import { Check } from 'lucide-react';
import { THREADS, localThreadName, plainThread } from '@kasnak/elements';
import type { Thread } from '@kasnak/engine-api';
import { useApp } from '../app/context';
import { EMPTY_THREADS } from '../store/store';

const same = (a: Thread | null, b: Thread | null) => !!a && !!b && a.color.toLowerCase() === b.color.toLowerCase() && a.name === b.name;
const ELEMENT_THREADS = Object.values(THREADS).map(plainThread);

export function ThreadPicker({
  label,
  value,
  onChange,
  ownLabel,
}: {
  label: string;
  value: Thread | null;
  onChange: (t: Thread | null) => void;
  /** Offer "own colours" (null). */
  ownLabel?: string;
}) {
  const { t } = useTranslation();
  const palette = useApp((s) => s.design?.palette ?? EMPTY_THREADS);
  const lang = useApp((s) => (s.language === 'tr' ? 'tr' : 'en'));
  const nameOf = (th: Thread) => localThreadName(th, lang);
  const id = useId();
  const swatch = (th: Thread, key: string) => (
    <button
      key={key}
      type="button"
      className={`k-el-swatch${same(th, value) ? ' on' : ''}`}
      style={{ background: th.color }}
      title={nameOf(th)}
      aria-label={nameOf(th)}
      aria-pressed={same(th, value)}
      onClick={() => onChange({ ...th })}
    >
      {same(th, value) && <Check size={12} aria-hidden />}
    </button>
  );
  return (
    <div className="k-el-thread">
      <span className="k-el-thread-label" id={id}>
        {label}
      </span>
      <Popover.Root>
        <Popover.Trigger className="k-el-thread-btn" aria-label={t('elements.monogram.pickColour', { role: label })}>
          {value ? <span className="k-el-dot" style={{ background: value.color }} aria-hidden /> : <span className="k-el-dot own" aria-hidden />}
          <span className="k-el-thread-name">{value ? nameOf(value) : ownLabel}</span>
        </Popover.Trigger>
        <Popover.Portal>
          <Popover.Content className="k-popover k-el-thread-pop" side="bottom" align="start" sideOffset={4} collisionPadding={8}>
            {ownLabel && (
              <button type="button" className={`k-btn ghost small block${value ? '' : ' active'}`} onClick={() => onChange(null)}>
                {ownLabel}
              </button>
            )}
            {palette.length > 0 && <div className="k-el-swatches">{palette.map((th, i) => swatch(th, `p${i}`))}</div>}
            <div className="k-el-swatches">{ELEMENT_THREADS.map((th, i) => swatch(th, `e${i}`))}</div>
            <label className="k-el-custom">
              <span>{t('elements.monogram.newColour')}</span>
              <input type="color" value={value?.color ?? '#1f2a44'} onChange={(e) => onChange({ color: e.target.value, name: e.target.value })} />
            </label>
          </Popover.Content>
        </Popover.Portal>
      </Popover.Root>
    </div>
  );
}
