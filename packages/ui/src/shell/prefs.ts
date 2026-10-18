// Shell preferences (waves K1/K2, ui-shell): custom shortcuts (CU-03), quick strip (CU-05), UI
// scale and large-touch mode (CU-09), grid spacing (CV-04), display filters (CV-10), flat thread
// look (CV-09), density map (CV-23) and the garment underlay (CV-16). Pure types, defaults and
// sanitizers for values read back from host settings (never trust stored JSON).

import { GARMENTS, getGarment, isFabricColor } from '@kasnak/garments';

/** Host setting keys (`host.saveSetting`). */
export const SHELL_SETTINGS = {
  shortcuts: 'ui.shortcuts',
  quickStrip: 'ui.quickStrip',
  uiScale: 'ui.scale',
  touchMode: 'ui.touch',
  grid: 'ui.grid',
  display: 'ui.display',
  garment: 'ui.garment',
  historyOpen: 'ui.historyOpen',
} as const;

// ----- shortcuts (CU-03) --------------------------------------------------------------------------

/**
 * User key bindings: action id → combos (normalised like `eventCombo`, e.g. 'mod+shift+z'). An
 * entry replaces the registry's default keys of that action; `[]` removes its shortcut. Actions
 * without an entry keep their defaults.
 */
export type ShortcutOverrides = Readonly<Record<string, readonly string[]>>;
export const EMPTY_OVERRIDES: ShortcutOverrides = Object.freeze({});

/** Normalised like `eventCombo`: modifiers in the order mod, alt, shift, then one key (a character or a key name). */
const COMBO_RE = /^(mod\+)?(alt\+)?(shift\+)?([^\s+A-Z]|\+|[a-z][a-z0-9]{1,15})$/;

/** Is `combo` a well-formed normalised shortcut? */
export function isCombo(combo: unknown): combo is string {
  return typeof combo === 'string' && combo.length <= 32 && COMBO_RE.test(combo);
}

export function sanitizeOverrides(v: unknown): ShortcutOverrides {
  if (!v || typeof v !== 'object' || Array.isArray(v)) return EMPTY_OVERRIDES;
  const out: Record<string, string[]> = {};
  for (const [id, keys] of Object.entries(v as Record<string, unknown>)) {
    if (!/^[\w.-]{1,64}$/.test(id) || !Array.isArray(keys)) continue;
    out[id] = [...new Set(keys.filter(isCombo))].slice(0, 4);
  }
  return out;
}

// ----- quick strip (CU-05) ------------------------------------------------------------------------

export const MAX_QUICK = 12;
export const DEFAULT_QUICK_STRIP: readonly string[] = [];

export function sanitizeQuickStrip(v: unknown): string[] {
  if (!Array.isArray(v)) return [];
  return [...new Set(v.filter((x): x is string => typeof x === 'string' && /^[\w.-]{1,64}$/.test(x)))].slice(0, MAX_QUICK);
}

// ----- UI scale / touch (CU-09) -------------------------------------------------------------------

export const UI_SCALE_MIN = 0.9;
export const UI_SCALE_MAX = 1.5;
export const UI_SCALE_STEPS = [0.9, 1, 1.1, 1.25, 1.4, 1.5] as const;

export function sanitizeScale(v: unknown): number {
  if (typeof v !== 'number' || !Number.isFinite(v)) return 1;
  return Math.round(Math.min(UI_SCALE_MAX, Math.max(UI_SCALE_MIN, v)) * 100) / 100;
}

// ----- grid (CV-04) -------------------------------------------------------------------------------

/**
 * Grid preference. `auto` = adaptive spacing that follows the zoom (as before); otherwise `spacing`
 * (mm, minor lines) with a major line every `majorEvery` minor lines. Origin = hoop centre. Inch
 * users get inch-based spacing through the units preference (lib/units.ts).
 */
export interface GridPrefs {
  auto: boolean;
  /** Minor spacing in mm (0.5 … 100). */
  spacing: number;
  /** Major line every n minor lines (2 … 20). */
  majorEvery: number;
}

export const DEFAULT_GRID_PREFS: GridPrefs = { auto: true, spacing: 5, majorEvery: 5 };

export function sanitizeGrid(v: unknown): GridPrefs {
  const o = (v && typeof v === 'object' ? v : {}) as Partial<GridPrefs>;
  const spacing = typeof o.spacing === 'number' && Number.isFinite(o.spacing) ? Math.min(100, Math.max(0.5, o.spacing)) : DEFAULT_GRID_PREFS.spacing;
  const majorEvery = typeof o.majorEvery === 'number' && Number.isFinite(o.majorEvery) ? Math.round(Math.min(20, Math.max(2, o.majorEvery))) : DEFAULT_GRID_PREFS.majorEvery;
  return { auto: typeof o.auto === 'boolean' ? o.auto : DEFAULT_GRID_PREFS.auto, spacing, majorEvery };
}

// ----- display filters (CV-10, CV-09, CV-23) ----------------------------------------------------

/** What the canvas shows (per tab; new tabs start with the last choice). */
export interface DisplayFilters {
  stitches: boolean;
  /** Vector outlines of every object (wireframe). */
  outlines: boolean;
  needlePoints: boolean;
  /** Connectors: jumps and travel between objects (same as View ▸ Jumps). */
  connectors: boolean;
  /** Trim, stop and colour-change markers. */
  markers: boolean;
  /** Flat view: shaded round thread at high zoom instead of solid lines (CV-09). */
  threadLook: boolean;
  /** Density heat map (CV-23); not remembered for new tabs (it costs an engine call per edit). */
  density: boolean;
}

export const DEFAULT_DISPLAY: DisplayFilters = {
  stitches: true,
  outlines: false,
  needlePoints: false,
  connectors: false,
  markers: false,
  threadLook: true,
  density: false,
};

export function sanitizeDisplay(v: unknown, connectorsDefault = false): DisplayFilters {
  const o = (v && typeof v === 'object' ? v : {}) as Partial<Record<keyof DisplayFilters, unknown>>;
  const b = (k: keyof DisplayFilters, d: boolean) => (typeof o[k] === 'boolean' ? (o[k] as boolean) : d);
  return {
    stitches: b('stitches', true),
    outlines: b('outlines', false),
    needlePoints: b('needlePoints', false),
    connectors: b('connectors', connectorsDefault),
    markers: b('markers', false),
    threadLook: b('threadLook', true),
    density: false,
  };
}

// ----- garment underlay (CV-16) ------------------------------------------------------------------

/**
 * A product picture from @kasnak/garments under the design at true size: the chosen placement's
 * centre sits on the hoop centre (design origin) and the placement is upright.
 */
export interface GarmentUnderlay {
  on: boolean;
  garmentId: string;
  placementId: string;
  /** Fabric colour of the item ('#rrggbb'). */
  color: string;
  /** 0.2 … 1 */
  opacity: number;
}

export function defaultGarment(): GarmentUnderlay {
  const g = GARMENTS[0];
  return { on: false, garmentId: g.id, placementId: g.placements[0]?.id ?? '', color: g.defaultColors[0] ?? '#ffffff', opacity: 1 };
}

export function sanitizeGarment(v: unknown): GarmentUnderlay {
  const d = defaultGarment();
  const o = (v && typeof v === 'object' ? v : {}) as Partial<Record<keyof GarmentUnderlay, unknown>>;
  const g = typeof o.garmentId === 'string' ? getGarment(o.garmentId) : undefined;
  if (!g) return { ...d, on: o.on === true };
  const placementId = typeof o.placementId === 'string' && g.placements.some((p) => p.id === o.placementId) ? o.placementId : (g.placements[0]?.id ?? '');
  const color = typeof o.color === 'string' && isFabricColor(o.color) ? o.color : (g.defaultColors[0] ?? '#ffffff');
  const opacity = typeof o.opacity === 'number' && Number.isFinite(o.opacity) ? Math.min(1, Math.max(0.2, o.opacity)) : 1;
  return { on: o.on === true, garmentId: g.id, placementId, color, opacity };
}
