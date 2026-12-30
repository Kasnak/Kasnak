// Small shared controls: icon buttons with tooltips, switches, selects, sliders, segmented
// controls, disclosures and scrub labels. Plain CSS (styles/index.css), Radix where it helps.

import { createContext, useContext, useId, useRef, useState, type ReactNode } from 'react'; // ui-fixes (owner report 2026-10-26): + context
import * as Tooltip from '@radix-ui/react-tooltip';
import { ChevronRight } from 'lucide-react';
import { clampStep, NumberInput } from './NumberInput';
import { canHover } from '../../app/device';

// ----- tooltip + icon button --------------------------------------------------------------

export function Tip({ label, shortcut, children, side = 'bottom' }: { label: string; shortcut?: string; children: ReactNode; side?: 'top' | 'bottom' | 'left' | 'right' }) {
  if (!canHover()) return children; // a finger has no hover: the tip would only cover what was tapped
  return (
    <Tooltip.Root delayDuration={350}>
      <Tooltip.Trigger asChild>{children}</Tooltip.Trigger>
      <Tooltip.Portal>
        <Tooltip.Content className="k-tooltip" side={side} sideOffset={6} collisionPadding={8}>
          {label}
          {shortcut && <kbd className="k-kbd">{shortcut}</kbd>}
        </Tooltip.Content>
      </Tooltip.Portal>
    </Tooltip.Root>
  );
}

export interface IconButtonProps extends React.ButtonHTMLAttributes<HTMLButtonElement> {
  label: string;
  shortcut?: string;
  active?: boolean;
  tipSide?: 'top' | 'bottom' | 'left' | 'right';
  /** Tooltip text when it should say more than the accessible name (`label`). */
  tipLabel?: string;
  children: ReactNode;
}

export function IconButton({ label, shortcut, active, tipSide, tipLabel, children, className, ...rest }: IconButtonProps) {
  return (
    <Tip label={tipLabel ?? label} shortcut={shortcut} side={tipSide}>
      <button
        type="button"
        aria-label={label}
        aria-pressed={active === undefined ? undefined : active}
        className={`k-icon-btn${active ? ' active' : ''}${className ? ` ${className}` : ''}`}
        {...rest}
      >
        {children}
      </button>
    </Tip>
  );
}

// ----- switch ------------------------------------------------------------------------------------

export function Switch({ checked, onChange, label, disabled }: { checked: boolean; onChange: (v: boolean) => void; label: string; disabled?: boolean }) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      aria-label={label}
      disabled={disabled}
      className={`k-switch${checked ? ' on' : ''}`}
      onClick={() => onChange(!checked)}
    >
      <span className="k-switch-thumb" />
    </button>
  );
}

// ----- select ------------------------------------------------------------------------------------

export interface SelectOption<T extends string> {
  value: T;
  label: string;
  group?: string;
  disabled?: boolean;
}

export function Select<T extends string>({
  value,
  options,
  onChange,
  ariaLabel,
  id,
  disabled,
}: {
  value: T;
  options: SelectOption<T>[];
  onChange: (v: T) => void;
  ariaLabel: string;
  id?: string;
  disabled?: boolean;
}) {
  const groups = new Map<string, SelectOption<T>[]>();
  for (const o of options) {
    const g = o.group ?? '';
    if (!groups.has(g)) groups.set(g, []);
    groups.get(g)!.push(o);
  }
  return (
    <select id={id} className="k-select" value={value} aria-label={ariaLabel} disabled={disabled} onChange={(e) => onChange(e.target.value as T)}>
      {[...groups.entries()].map(([g, opts]) =>
        g ? (
          <optgroup key={g} label={g}>
            {opts.map((o) => (
              <option key={o.value} value={o.value} disabled={o.disabled}>
                {o.label}
              </option>
            ))}
          </optgroup>
        ) : (
          opts.map((o) => (
            <option key={o.value} value={o.value} disabled={o.disabled}>
              {o.label}
            </option>
          ))
        ),
      )}
    </select>
  );
}

// ----- segmented ----------------------------------------------------------------------------------

export function Segmented<T extends string>({
  value,
  options,
  onChange,
  ariaLabel,
}: {
  value: T;
  /** label: visible content (text = accessible name); title: tooltip (and the name of an
   *  icon-only option); description: longer help announced as the description. */
  options: { value: T; label: ReactNode; title?: string; description?: string }[];
  onChange: (v: T) => void;
  ariaLabel: string;
}) {
  const base = useId();
  return (
    <div className="k-segmented" role="radiogroup" aria-label={ariaLabel}>
      {options.map((o, i) => {
        const textLabel = typeof o.label === 'string';
        const descId = o.description ? `${base}-d${i}` : undefined;
        return (
          <button
            key={o.value}
            type="button"
            role="radio"
            aria-checked={value === o.value}
            title={o.title ?? o.description}
            aria-label={textLabel ? undefined : o.title}
            aria-describedby={descId}
            className={value === o.value ? 'on' : ''}
            onClick={() => onChange(o.value)}
          >
            {o.label}
          </button>
        );
      })}
      {options.map((o, i) =>
        o.description ? (
          <span key={`d${i}`} id={`${base}-d${i}`} className="k-sr-only">
            {o.description}
          </span>
        ) : null,
      )}
    </div>
  );
}

// ----- disclosure ---------------------------------------------------------------------------------

export function Disclosure({ title, children, defaultOpen = false }: { title: string; children: ReactNode; defaultOpen?: boolean }) {
  const [open, setOpen] = useState(defaultOpen);
  const id = useId();
  return (
    <div className={`k-disclosure${open ? ' open' : ''}`}>
      <button type="button" className="k-disclosure-btn" aria-expanded={open} aria-controls={id} onClick={() => setOpen(!open)}>
        <ChevronRight size={14} className="k-disclosure-chevron" aria-hidden />
        {title}
      </button>
      {open && (
        <div id={id} className="k-disclosure-body">
          {children}
        </div>
      )}
    </div>
  );
}

// ----- number field (label + optional slider + input) --------------------------------------

export interface NumberFieldProps {
  label: string;
  value: number;
  min: number;
  max: number;
  step?: number;
  decimals?: number;
  unit?: string;
  hint?: string;
  slider?: boolean;
  /** Hard limits for typed values (defaults to min/max). */
  hardMin?: number;
  hardMax?: number;
  onPreview?: (v: number) => void;
  onCommit: (v: number) => void;
  onCancel?: () => void;
  /** ui-panels (K1/K2): multi-selection with different values (empty field saying "Mixed"). */
  mixed?: boolean;
  /** ui-panels (K1/K2): force length handling (default: unit "mm" → user's length unit). */
  length?: boolean;
}

/** A labelled number with an optional slider. The label can be dragged to scrub the value. */
export function NumberField(p: NumberFieldProps) {
  const id = useId();
  const step = p.step ?? 0.1;
  const decimals = p.decimals ?? 2;
  const lo = p.hardMin ?? p.min;
  const hi = p.hardMax ?? p.max;
  const [live, setLiveState] = useState<number | null>(null);
  const liveRef = useRef<number | null>(null);
  const setLive = (v: number | null) => {
    liveRef.current = v;
    setLiveState(v);
  };
  const shown = live ?? p.value;
  const scrub = useRef<{ x: number; v: number; moved: boolean } | null>(null);
  const sliderDirty = useRef(false);
  const before = useRef(p.value);

  const preview = (v: number) => {
    if (liveRef.current === null) before.current = p.value;
    setLive(v);
    p.onPreview?.(v);
  };
  const commit = (v: number) => {
    setLive(null);
    p.onCommit(v);
  };
  /** The finger scrolls the panel instead: nothing was chosen. */
  const cancel = () => {
    if (liveRef.current === null) return;
    scrub.current = null;
    sliderDirty.current = false;
    setLive(null);
    if (p.onCancel) p.onCancel();
    else p.onPreview?.(before.current);
  };

  return (
    <div className="k-field">
      <div className="k-field-row">
        <label
          htmlFor={id}
          className="k-field-label scrub"
          title={p.hint}
          onPointerDown={(e) => {
            if (e.button !== 0) return;
            (e.target as Element).setPointerCapture(e.pointerId);
            scrub.current = { x: e.clientX, v: p.value, moved: false };
          }}
          onPointerMove={(e) => {
            const s = scrub.current;
            if (!s) return;
            const dx = e.clientX - s.x;
            if (Math.abs(dx) < 2 && !s.moved) return;
            s.moved = true;
            const mult = e.shiftKey ? 10 : e.altKey ? 0.1 : 1;
            preview(clampStep(s.v + Math.round(dx / 3) * step * mult, lo, hi, decimals));
          }}
          onPointerUp={(e) => {
            const s = scrub.current;
            scrub.current = null;
            (e.target as Element).releasePointerCapture?.(e.pointerId);
            if (s?.moved && liveRef.current !== null) commit(liveRef.current);
          }}
          onPointerCancel={cancel}
        >
          {p.label}
        </label>
        <NumberInput
          id={id}
          value={shown}
          min={lo}
          max={hi}
          step={step}
          decimals={decimals}
          unit={p.unit}
          ariaLabel={p.label}
          mixed={p.mixed && live === null}
          length={p.length}
          onPreview={(v) => preview(v)}
          onCommit={commit}
          onCancel={() => {
            setLive(null);
            p.onCancel?.();
          }}
        />
      </div>
      {p.slider && (
        <input
          type="range"
          className="k-slider"
          aria-label={p.label}
          min={p.min}
          max={p.max}
          step={step}
          value={Math.min(p.max, Math.max(p.min, shown))}
          onChange={(e) => {
            sliderDirty.current = true;
            preview(clampStep(Number(e.target.value), lo, hi, decimals));
          }}
          onPointerUp={() => {
            if (sliderDirty.current && liveRef.current !== null) {
              sliderDirty.current = false;
              commit(liveRef.current);
            }
          }}
          onPointerCancel={cancel}
          onKeyUp={() => {
            if (sliderDirty.current && liveRef.current !== null) {
              sliderDirty.current = false;
              commit(liveRef.current);
            }
          }}
          onBlur={() => {
            if (sliderDirty.current && liveRef.current !== null) {
              sliderDirty.current = false;
              commit(liveRef.current);
            }
          }}
        />
      )}
      {p.hint && <div className="k-field-hint">{p.hint}</div>}
    </div>
  );
}

export function FieldRow({ label, children, htmlFor, stacked }: { label: string; children: ReactNode; htmlFor?: string; stacked?: boolean }) {
  return (
    <div className="k-field">
      <div className={stacked ? 'k-field-row stacked' : 'k-field-row'}>
        <label className="k-field-label" htmlFor={htmlFor}>
          {label}
        </label>
        <div className="k-field-control">{children}</div>
      </div>
    </div>
  );
}

export function SwitchRow({
  label,
  checked,
  onChange,
  hint,
  mixed,
  mixedLabel,
}: {
  label: string;
  checked: boolean;
  onChange: (v: boolean) => void;
  hint?: string;
  /** ui-panels (K1/K2): multi-selection with different values; `mixedLabel` is shown next to the switch. */
  mixed?: boolean;
  mixedLabel?: string;
}) {
  return (
    <div className="k-field">
      <div className="k-field-row">
        <span className="k-field-label" title={hint}>
          {label}
        </span>
        {mixed && mixedLabel && <span className="k-mixed-badge">{mixedLabel}</span>}
        <Switch checked={mixed ? false : checked} onChange={(v) => onChange(mixed ? true : v)} label={label} />
      </div>
      {hint && <div className="k-field-hint">{hint}</div>}
    </div>
  );
}

/**
 * ui-fixes (owner report 2026-10-26): set by a fold-away panel group (components/panels/PanelGroup).
 * Inside one, a Section with the group's own title shows only its body (the group header names
 * it); another title becomes a small sub-heading.
 */
export const SectionGroupContext = createContext<{ title: string; flat: string[] } | null>(null);

export function Section({ title, children, actions }: { title: string; children: ReactNode; actions?: ReactNode }) {
  const group = useContext(SectionGroupContext); // ui-fixes (owner report 2026-10-26)
  if (group) {
    const same = group.flat.includes(title);
    return (
      <section className={same ? 'k-group-part' : 'k-subsection'} aria-label={same ? undefined : title}>
        {same ? (
          actions && <div className="k-group-part-actions">{actions}</div>
        ) : (
          <header className="k-subsection-header">
            <h4>{title}</h4>
            {actions}
          </header>
        )}
        <div className="k-section-body">{children}</div>
      </section>
    );
  }
  return (
    <section className="k-section">
      <header className="k-section-header">
        <h3>{title}</h3>
        {actions}
      </header>
      <div className="k-section-body">{children}</div>
    </section>
  );
}

// ----- ui-panels (K1/K2): tile choice ------------------------------------------------------

export interface TileOption<T extends string> {
  value: T;
  /** Short name (the accessible name). */
  label: string;
  /** Small picture of the choice (decorative; aria-hidden is added). */
  icon: ReactNode;
  /** Longer help, announced as the description and shown as the tooltip. */
  description?: string;
  disabled?: boolean;
}

/**
 * A radio group of small picture tiles (stitch types, run styles, open-fill patterns, corners).
 * Arrow keys move the choice (roving tab stop); `value` '' = nothing chosen (mixed selection).
 * `iconOnly` hides the text (still the accessible name and tooltip).
 */
export function TileChoice<T extends string>({
  value,
  options,
  onChange,
  ariaLabel,
  iconOnly = false,
}: {
  value: T | '';
  options: TileOption<T>[];
  onChange: (v: T) => void;
  ariaLabel: string;
  iconOnly?: boolean;
}) {
  const base = useId();
  const refs = useRef<(HTMLButtonElement | null)[]>([]);
  const current = options.findIndex((o) => o.value === value);
  const tabStop = current >= 0 ? current : Math.max(0, options.findIndex((o) => !o.disabled));
  const move = (from: number, dir: number) => {
    for (let k = 1; k <= options.length; k++) {
      const i = (from + dir * k + options.length * k) % options.length;
      if (!options[i].disabled) {
        refs.current[i]?.focus();
        onChange(options[i].value);
        return;
      }
    }
  };
  return (
    <div className={`k-tiles${iconOnly ? ' icon-only' : ''}`} role="radiogroup" aria-label={ariaLabel}>
      {options.map((o, i) => (
        <button
          key={o.value}
          ref={(el) => {
            refs.current[i] = el;
          }}
          type="button"
          role="radio"
          aria-checked={o.value === value}
          aria-label={iconOnly ? o.label : undefined}
          aria-describedby={o.description ? `${base}-d${i}` : undefined}
          title={o.description ? `${o.label} — ${o.description}` : o.label}
          tabIndex={i === tabStop ? 0 : -1}
          disabled={o.disabled}
          className={`k-tile${o.value === value ? ' on' : ''}`}
          onClick={() => onChange(o.value)}
          onKeyDown={(e) => {
            if (e.key === 'ArrowRight' || e.key === 'ArrowDown') move(i, 1);
            else if (e.key === 'ArrowLeft' || e.key === 'ArrowUp') move(i, -1);
            else return;
            e.preventDefault();
          }}
        >
          <span className="k-tile-icon" aria-hidden>
            {o.icon}
          </span>
          {!iconOnly && <span className="k-tile-label">{o.label}</span>}
        </button>
      ))}
      {options.map((o, i) =>
        o.description ? (
          <span key={`d${i}`} id={`${base}-d${i}`} className="k-sr-only">
            {o.description}
          </span>
        ) : null,
      )}
    </div>
  );
}
