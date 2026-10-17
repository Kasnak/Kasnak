// The catalogue: every product view, in display order.

import type { Garment, GarmentCategory, LocalizedName } from './types';
import { apronFront } from './items/apron';
import { beanieFront } from './items/beanie';
import { bodysuitFront } from './items/bodysuit';
import { capFront } from './items/cap';
import { cushionFront } from './items/cushion';
import { dressFront } from './items/dress';
import { hoodieBack, hoodieFront } from './items/hoodie';
import { jacketBack } from './items/jacket';
import { napkinFront } from './items/napkin';
import { poloFront } from './items/polo';
import { sweatshirtFront } from './items/sweatshirt';
import { toteFront } from './items/tote';
import { towelCorner } from './items/towel';
import { tshirtBack, tshirtFront } from './items/tshirt';

/** Every product view, in display order. */
export const GARMENTS: Garment[] = [
  tshirtFront,
  tshirtBack,
  poloFront,
  sweatshirtFront,
  hoodieFront,
  hoodieBack,
  jacketBack,
  dressFront,
  bodysuitFront,
  capFront,
  beanieFront,
  toteFront,
  apronFront,
  towelCorner,
  cushionFront,
  napkinFront,
];

const byId = new Map(GARMENTS.map((g) => [g.id, g]));

/** The view with this id, or `undefined`. */
export function getGarment(id: string): Garment | undefined {
  return byId.get(id);
}

/** All views of one product (e.g. `tshirt` → front, back), in catalogue order. */
export function productViews(productId: string): Garment[] {
  return GARMENTS.filter((g) => g.productId === productId);
}

export const CATEGORY_NAMES: Record<GarmentCategory, LocalizedName> = {
  tops: { en: 'Tops', tr: 'Üst giyim' },
  outerwear: { en: 'Outerwear', tr: 'Dış giyim' },
  dresses: { en: 'Dresses', tr: 'Elbiseler' },
  headwear: { en: 'Headwear', tr: 'Şapka ve bere' },
  bags: { en: 'Bags', tr: 'Çantalar' },
  baby: { en: 'Baby', tr: 'Bebek' },
  home: { en: 'Home and kitchen', tr: 'Ev ve mutfak' },
};
