// Common blank-garment fabric colours (generic names, not any supplier's colour cards).

import type { LocalizedName } from './types';

export interface FabricColor {
  id: string;
  hex: string;
  name: LocalizedName;
}

export const FABRIC_COLORS: FabricColor[] = [
  { id: 'white', hex: '#f7f7f4', name: { en: 'White', tr: 'Beyaz' } },
  { id: 'black', hex: '#1c1c1f', name: { en: 'Black', tr: 'Siyah' } },
  { id: 'heather-grey', hex: '#b4b5b8', name: { en: 'Heather grey', tr: 'Gri melanj' } },
  { id: 'charcoal', hex: '#45474d', name: { en: 'Charcoal', tr: 'Antrasit' } },
  { id: 'navy', hex: '#1f2b4a', name: { en: 'Navy', tr: 'Lacivert' } },
  { id: 'royal-blue', hex: '#2353b8', name: { en: 'Royal blue', tr: 'Saks mavisi' } },
  { id: 'light-blue', hex: '#a3c6e6', name: { en: 'Light blue', tr: 'Açık mavi' } },
  { id: 'red', hex: '#c8202f', name: { en: 'Red', tr: 'Kırmızı' } },
  { id: 'burgundy', hex: '#6b1f2d', name: { en: 'Burgundy', tr: 'Bordo' } },
  { id: 'pink', hex: '#f2aac4', name: { en: 'Pink', tr: 'Pembe' } },
  { id: 'orange', hex: '#ec7424', name: { en: 'Orange', tr: 'Turuncu' } },
  { id: 'yellow', hex: '#f4c51c', name: { en: 'Yellow', tr: 'Sarı' } },
  { id: 'green', hex: '#1f9a4c', name: { en: 'Green', tr: 'Yeşil' } },
  { id: 'forest-green', hex: '#234a35', name: { en: 'Forest green', tr: 'Koyu yeşil' } },
  { id: 'olive', hex: '#66673a', name: { en: 'Olive', tr: 'Haki' } },
  { id: 'purple', hex: '#5b3a8c', name: { en: 'Purple', tr: 'Mor' } },
  { id: 'natural', hex: '#eee5d0', name: { en: 'Natural', tr: 'Natürel (ham)' } },
  { id: 'sand', hex: '#d5c29f', name: { en: 'Sand', tr: 'Bej' } },
];

const byId = new Map(FABRIC_COLORS.map((c) => [c.id, c.hex]));

/** Hex of a palette colour id (throws for unknown ids — used for the built-in defaults). */
export function fabricHex(id: string): string {
  const hex = byId.get(id);
  if (!hex) throw new Error(`@kasnak/garments: unknown fabric colour id ${id}`);
  return hex;
}

export const colors = (...ids: string[]): string[] => ids.map(fabricHex);
