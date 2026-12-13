// Wave K2 fields (D-45) as the panels read them. A field missing in an older design shows its
// **old** behaviour (satin auto-spacing off, push compensation 0, fan corners, …); new objects get
// the recommended values from `defaultStitch` instead. The panels only ever write the field the
// user changed, so opening and editing an old design never adds untouched fields.
// Also: helpers for multi-selections (common value or "mixed").

import type { Anchor, Connector, DesignSettings, DensityProfile, KObject, Point, RoughEdge, RunStyle, StitchKindName } from '@kasnak/engine-api';
import { removesOverlaps, skipsHiddenEdgeRun } from '@kasnak/engine-api';

/** Value of a K2 field when it is missing (old designs). */
export const LEGACY_DEFAULTS: Partial<Record<StitchKindName, Record<string, unknown>>> = {
  run: { style: { type: 'plain' }, passes: 1 },
  satin: {
    auto_spacing: false,
    pull_comp_sides: null,
    push_comp: 0,
    corner: 'fan',
    layers: 1,
    along: false,
    keep_long: false,
    rough_edge: null,
    density_profile: null,
  },
  fill: { random_offset: 0, rough_edge: null, density_profile: null },
  applique: { cover: 'satin', cut_line: false },
};

/** A stitch parameter of `o` (legacy value when missing). */
export function stitchParam(o: KObject, key: string): unknown {
  const v = (o.stitch as unknown as Record<string, unknown>)[key];
  return v === undefined ? LEGACY_DEFAULTS[o.stitch.type]?.[key] : v;
}

export function runStyleOf(o: KObject): RunStyle {
  return (o.stitch.type === 'run' ? o.stitch.style : undefined) ?? { type: 'plain' };
}

export function roughEdgeOf(o: KObject): RoughEdge | null {
  return o.stitch.type === 'fill' || o.stitch.type === 'satin' ? (o.stitch.rough_edge ?? null) : null;
}

export function densityProfileOf(o: KObject): DensityProfile | null {
  return o.stitch.type === 'fill' || o.stitch.type === 'satin' ? (o.stitch.density_profile ?? null) : null;
}

export function connectorOf(o: KObject): Connector {
  return o.connector ?? 'auto';
}

/** Effective "Remove hidden stitching" `(o, defaultsVersion)`: missing is on from defaults v6 (off for shading), off before. */
export const removeOverlapsOf = removesOverlaps;

/** Effective "Skip hidden edge runs" (fills), same rule. */
export const skipHiddenEdgeRunOf = skipsHiddenEdgeRun;

/** The design's defaults version as the hidden-stitching rule reads it (missing = oldest). */
export function defaultsVersionOf(s: { design: { settings: DesignSettings } | null }): number {
  return s.design?.settings.defaults_version ?? 0;
}

export function angleLinesOf(o: KObject): [Point, Point][] {
  return o.angle_lines ?? [];
}

export const AUTO_ANCHOR: Anchor = { type: 'auto' };

export function anchorOf(s: DesignSettings, which: 'start' | 'end'): Anchor {
  return s[which] ?? AUTO_ANCHOR;
}

/** Longest hidden-travel stitch (SQ-07); missing = 2.5 mm. */
export const LEGACY_TRAVEL_LENGTH = 2.5;

export function travelLengthOf(s: DesignSettings): number {
  return s.travel_length ?? LEGACY_TRAVEL_LENGTH;
}

/** One value shared by all `objs`, or `mixed` (deep comparison). */
export function common<T>(objs: KObject[], get: (o: KObject) => T): { value: T; mixed: boolean } {
  const value = get(objs[0]);
  const key = JSON.stringify(value);
  return { value, mixed: objs.some((o) => JSON.stringify(get(o)) !== key) };
}

/** `o` with stitch field `key` = `value`, only when `o` has stitch type `type`. */
export function withStitchField(o: KObject, type: StitchKindName, key: string, value: unknown): KObject {
  if (o.stitch.type !== type) return o;
  return { ...o, stitch: { ...o.stitch, [key]: value } } as KObject;
}
