// ui-lettering (K4) state: the store slice `lettering` (all tabs), host settings and sanitizers.

export const LETTERING_SETTINGS = {
  /** Favourite fonts (font keys, LT-02). */
  favourites: 'ui.fontFavourites',
  /** My embroidery fonts made with "Make embroidery font" (LT-04). */
  myFonts: 'ui.myFonts',
  /** Last roster export choices (LT-22). */
  rosterExport: 'ui.rosterExport',
} as const;

/** A user's own embroidery font (LT-04, D-55): `.kasfont` bytes kept by the app, embedded in designs when used. */
export interface MyFont {
  id: string;
  name: string;
  /** Base64 of the `.kasfont` bytes. */
  data: string;
  /** Size of the bytes. */
  size: number;
  /** The converter's notes (automatic fixes). */
  notes: string[];
  /** File the font was made from. */
  source: string;
  /** RFC 3339. */
  created: string;
  /** Asset name the bytes got last time they were embedded (content addressed). */
  asset?: string;
}

export interface RosterExportPrefs {
  format: string | null;
  combined: boolean;
}

export interface LetteringState {
  loaded: boolean;
  favourites: string[];
  myFonts: MyFont[];
  /** Letters tool (LT-10): the selected letters of the text being adjusted. */
  letterSel: { id: string; indices: number[] } | null;
  /** Roster row previewed on the canvas (LT-22); null = the template text. */
  rosterRow: number | null;
  rosterExport: RosterExportPrefs;
}

export const INITIAL_LETTERING: LetteringState = {
  loaded: false,
  favourites: [],
  myFonts: [],
  letterSel: null,
  rosterRow: null,
  rosterExport: { format: null, combined: false },
};

/** Dialogs of the lettering features (store `dialog` kind 'lettering'). */
export type LetteringView = { id: 'roster' } | { id: 'fontWizard' };

export const MAX_MY_FONTS = 40;
/** Largest `.kasfont` kept in the settings (bytes). */
export const MAX_FONT_BYTES = 6 * 1024 * 1024;

export function sanitizeFavourites(raw: unknown): string[] {
  if (!Array.isArray(raw)) return [];
  return [...new Set(raw.filter((x): x is string => typeof x === 'string' && x.length > 2 && x.length < 300))].slice(0, 300);
}

export function sanitizeMyFonts(raw: unknown): MyFont[] {
  if (!Array.isArray(raw)) return [];
  const out: MyFont[] = [];
  for (const r of raw) {
    if (!r || typeof r !== 'object') continue;
    const f = r as Record<string, unknown>;
    if (typeof f.id !== 'string' || typeof f.name !== 'string' || typeof f.data !== 'string' || !f.name.trim()) continue;
    if (f.data.length > (MAX_FONT_BYTES * 4) / 3 + 8) continue;
    out.push({
      id: f.id,
      name: f.name.trim().slice(0, 80),
      data: f.data,
      size: typeof f.size === 'number' ? f.size : Math.floor((f.data.length * 3) / 4),
      notes: Array.isArray(f.notes) ? f.notes.filter((n): n is string => typeof n === 'string').slice(0, 50) : [],
      source: typeof f.source === 'string' ? f.source : '',
      created: typeof f.created === 'string' ? f.created : '',
      ...(typeof f.asset === 'string' ? { asset: f.asset } : {}),
    });
    if (out.length >= MAX_MY_FONTS) break;
  }
  return out;
}

export function sanitizeRosterExport(raw: unknown): RosterExportPrefs {
  const r = (raw && typeof raw === 'object' ? raw : {}) as Record<string, unknown>;
  return { format: typeof r.format === 'string' ? r.format : null, combined: r.combined === true };
}

// ----- base64 (font bytes in host settings) ------------------------------------------------------

export function toBase64(bytes: Uint8Array): string {
  let s = '';
  const chunk = 0x8000;
  for (let i = 0; i < bytes.length; i += chunk) s += String.fromCharCode(...bytes.subarray(i, i + chunk));
  return btoa(s);
}

export function fromBase64(text: string): Uint8Array {
  const s = atob(text);
  const out = new Uint8Array(s.length);
  for (let i = 0; i < s.length; i++) out[i] = s.charCodeAt(i);
  return out;
}
