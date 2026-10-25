// Stable ids for element data: object and group ids are UUIDs in the engine (kasnak-core), so the
// built-in elements use name-derived UUIDs (FNV-1a, version nibble 8 = "custom", RFC 9562 variant).
// The same element always produces the same ids; inserting it gives the copies fresh ids.

function fnv1a(text: string, seed: number): number {
  let h = (0x811c9dc5 ^ seed) >>> 0;
  for (let i = 0; i < text.length; i++) {
    h ^= text.charCodeAt(i);
    h = Math.imul(h, 0x01000193) >>> 0;
  }
  return h >>> 0;
}

const hex8 = (n: number) => n.toString(16).padStart(8, '0');

/** A deterministic UUID-format id for `name`. */
export function stableUuid(name: string): string {
  const h = [fnv1a(name, 0x9e3779b9), fnv1a(name, 0x7f4a7c15), fnv1a(name, 0x94d049bb), fnv1a(name, 0x2545f491)].map(hex8).join('');
  const variant = ((parseInt(h[16], 16) & 0x3) | 0x8).toString(16);
  return `${h.slice(0, 8)}-${h.slice(8, 12)}-8${h.slice(13, 16)}-${variant}${h.slice(17, 20)}-${h.slice(20, 32)}`;
}

export const UUID_RE = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/;

/** Id generator for the objects of one element: `<prefix>#0`, `<prefix>#1`, … */
export function idSeq(prefix: string): () => string {
  let n = 0;
  return () => stableUuid(`${prefix}#${n++}`);
}
