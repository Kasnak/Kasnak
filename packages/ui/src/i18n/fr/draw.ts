// French (beta, machine-translated) strings of draw/i18n.ts; same keys as drawEn, terms in docs/i18n-glossary.md.
import type { drawEn } from '../../draw/i18n';
export const drawFr: typeof drawEn = {
  snap: {
    anchor: 'ancrage',
    centre: 'centre',
    intersection: 'intersection',
    onPath: 'sur le tracé',
    align: 'alignement',
  },
  actions: {
    smartGuides: 'Guides intelligents',
    pen: 'Plume',
    addPoint: 'Ajouter un nœud',
    deletePoint: 'Supprimer un nœud',
    convertPoint: 'Convertir un nœud',
  },
  flyout: {
    title: 'Outils plume et nœuds',
    open: 'Plus d’outils plume (appui long, clic droit ou →)',
  },
  hints: {
    pen: 'Clic : angle · clic droit : nœud de courbe (automatique) · glisser : courbe lisse · Alt+glisser : une poignée (angle) · Shift = 0/45/90° · cliquez sur le premier nœud pour fermer · cliquez sur une extrémité d’une ligne sélectionnée pour joindre · Enter pour terminer',
    addPoint: 'Cliquez sur un contour pour y ajouter un nœud (la forme reste la même)',
    deletePoint: 'Cliquez sur un nœud pour le supprimer (la courbe est ajustée pour garder la forme)',
    convertPoint: 'Cliquez sur un nœud : angle ↔ lisse · glisser un nœud : nouvelles poignées symétriques · glisser une poignée : la déplacer seule (angle)',
  },
  cmd: {
    join: 'Joindre les lignes',
    close: 'Fermer la ligne',
  },
};
