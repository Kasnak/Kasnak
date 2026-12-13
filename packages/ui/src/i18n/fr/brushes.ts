// French (beta, machine-translated) strings of brushes/i18n.ts; same keys, terms in docs/i18n-glossary.md.
import type { brushesEn, brushHintsEn, brushToolsEn } from '../../brushes/i18n';

export const brushToolsFr: typeof brushToolsEn = {
  fillBrush: 'Pinceau de remplissage',
  smoothBrush: 'Pinceau de lissage',
  pathEraser: 'Gomme de tracé',
  joinBrush: 'Pinceau de jonction',
};

export const brushHintsFr: typeof brushHintsEn = {
  fillBrush: 'Peignez un remplissage avec le fil actif · là où il touche un remplissage du même fil, les deux deviennent une seule forme · Alt+glisser : efface de ces remplissages · [ / ] changent la taille',
  smoothBrush: 'Glissez le long d’une ligne ou d’un contour sélectionné pour en retirer les tremblements · les angles vifs restent · rien de sélectionné : les lignes sous le pinceau · [ / ] changent la taille',
  pathEraser: 'Glissez sur une ligne sélectionnée pour en couper cette partie (les extrémités restent ouvertes) · sur un remplissage, cela découpe une encoche · rien de sélectionné : ce qui est sous le pinceau · [ / ] changent la taille',
  joinBrush: 'Passez le pinceau d’une extrémité ouverte des lignes sélectionnées à une autre pour les joindre · d’une extrémité d’une ligne à l’autre pour la fermer · [ / ] changent la taille',
};

export const brushesFr: typeof brushesEn = {
  size: 'Taille',
  sizeHint: 'Diamètre du pinceau. [ et ] le réduisent ou l’agrandissent.',
  strength: 'Intensité',
  strengthHint: 'Quantité de tremblements retirée : des valeurs élevées lissent de plus grosses bosses.',
  name: 'Remplissage peint',
  nothing: 'Rien à modifier sous le pinceau. Sélectionnez d’abord une ligne ou un contour, ou passez le pinceau dessus.',
  noEnds: 'Passez le pinceau d’une extrémité ouverte d’une ligne à une autre.',
  noSmoother: 'Cette partie est aussi lisse que le permet cette intensité. Augmentez l’intensité pour lisser de plus grosses bosses.',
  cmd: {
    paint: 'Pinceau de remplissage',
    erase: 'Effacer au pinceau de remplissage',
    smooth: 'Pinceau de lissage',
    cut: 'Gomme de tracé',
  },
};
