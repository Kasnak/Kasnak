// Small controls of the production dialogs (built on the shared ones).

import type { ReactNode } from 'react';
import { Switch } from '../components/common/controls';

/** A labelled switch that can be disabled (with the reason as a hint). */
export function ToggleRow({ label, checked, onChange, disabled, hint }: { label: string; checked: boolean; onChange: (v: boolean) => void; disabled?: boolean; hint?: string }) {
  return (
    <div className="k-field">
      <div className="k-field-row">
        <span className={`k-field-label${disabled ? ' k-muted' : ''}`} title={hint}>
          {label}
        </span>
        <Switch checked={checked} onChange={onChange} label={label} disabled={disabled} />
      </div>
      {hint && <div className="k-field-hint">{hint}</div>}
    </div>
  );
}

/** A checkbox with its label (sections, objects to move). */
export function CheckRow({ label, checked, onChange, disabled, children }: { label: string; checked: boolean; onChange: (v: boolean) => void; disabled?: boolean; children?: ReactNode }) {
  return (
    <label className={`k-prod-check${disabled ? ' disabled' : ''}`}>
      <input type="checkbox" checked={checked} disabled={disabled} onChange={(e) => onChange(e.target.checked)} />
      <span>{label}</span>
      {children}
    </label>
  );
}

/** Tabs at the top of a dialog (roving focus with the arrow keys). */
export function DialogTabs<T extends string>({ value, options, onChange, ariaLabel }: { value: T; options: { value: T; label: string }[]; onChange: (v: T) => void; ariaLabel: string }) {
  return (
    <div className="k-prod-tabs" role="tablist" aria-label={ariaLabel}>
      {options.map((o, i) => (
        <button
          key={o.value}
          type="button"
          role="tab"
          aria-selected={value === o.value}
          tabIndex={value === o.value ? 0 : -1}
          className={value === o.value ? 'on' : ''}
          onClick={() => onChange(o.value)}
          onKeyDown={(e) => {
            if (e.key !== 'ArrowRight' && e.key !== 'ArrowLeft') return;
            e.preventDefault();
            const next = options[(i + (e.key === 'ArrowRight' ? 1 : -1) + options.length) % options.length];
            onChange(next.value);
            const list = e.currentTarget.parentElement?.querySelectorAll<HTMLButtonElement>('[role="tab"]');
            list?.[options.indexOf(next)]?.focus();
          }}
        >
          {o.label}
        </button>
      ))}
    </div>
  );
}
