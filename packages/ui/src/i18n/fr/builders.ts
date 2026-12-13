// French (beta, machine-translated) strings of builders/i18n.ts; same keys as buildersEn, terms in docs/i18n-glossary.md.
import type { buildersEn } from '../../builders/i18n';

export const buildersFr: typeof buildersEn = {
  pivot: 'Centre de rotation : glissez-le pour le déplacer (il s’aimante aux points et aux centres) · double-clic : retour au milieu',
  actions: {
    roundCorners: 'Arrondir les angles…',
    transformAgain: 'Répéter la transformation',
    resetPivot: 'Centre de rotation au milieu',
  },
  round: {
    title: 'Arrondir les angles',
    radius: 'Rayon',
    radiusHint: 'Chaque angle s’arrondit seulement autant que ses côtés le permettent.',
    style: 'Style d’angle',
    round: 'Arrondi',
    inverted: 'Inversé',
    chamfer: 'Chanfrein',
    count_one: '{{count}} angle vif',
    count_other: '{{count}} angles vifs',
    none: 'Sélectionnez d’abord une forme avec des angles vifs entre des côtés droits.',
  },
  hints: {
    shapeBuilder: 'Glissez sur des zones pour les unir en une forme · Alt+glisser les supprime · cliquez sur une zone pour en faire une forme à part',
    shapeBuilderSelect: 'Sélectionnez au moins deux formes fermées qui se chevauchent (cliquez ici sur des formes pour les ajouter)',
    shapeBuilderMany: 'Trop de formes pour le générateur de formes : sélectionnez-en 12 au plus',
    select: 'Glisser pour déplacer (Ctrl au relâchement : laisser une copie) · glissez la poignée ronde pour tourner (Shift = 15°, Alt au relâchement : laisser une copie) · cliquez-la pour le centre de rotation, puis glissez-le où vous voulez · Ctrl+Shift+D : répéter la transformation',
    nodes: 'Glissez les nœuds, les poignées ou le contour · cliquez sur le contour pour ajouter un nœud (Alt+clic : courbe) · glissez la petite poignée dans un angle pour l’arrondir (Shift = pas de 0,5 mm) · Delete supprime · C angle/courbe · les flèches décalent · Alt = sans magnétisme · Esc ou Enter pour terminer',
  },
  cmd: {
    merge: 'Unir des zones',
    remove: 'Supprimer des zones',
    roundCorners: 'Arrondir les angles',
    moveCopy: 'Déplacer une copie',
    rotateCopy: 'Tourner une copie',
    again: 'Répéter la transformation',
  },
};
