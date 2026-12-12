// French (beta, machine-translated) strings of functions/i18n.ts; same keys as layoutEn, terms in docs/i18n-glossary.md.
import type { layoutEn } from '../../functions/i18n';
export const layoutFr: typeof layoutEn = {
  fn: {
    none: 'Aucune fonction n’est ouverte.',
    close: 'Fermer',
    collapse: 'Masquer le panneau de fonction',
    expandNamed: 'Afficher « {{name}} »',
    resize: 'Largeur du panneau de fonction',
    underPanel: 'La sélection se trouve sous ce panneau.',
    moveView: 'Déplacer la vue',
  },
  props: {
    collapse: 'Masquer le panneau des propriétés',
    expand: 'Afficher le panneau des propriétés',
  },
  actions: {
    toggleProps: 'Afficher / masquer le panneau des propriétés',
    toggleFn: 'Afficher / masquer le panneau de fonction',
  },
  groups: {
    stitch: 'Fil et point',
    pullPush: 'Traction et poussée',
    advanced: 'Avancé',
    effects: 'Effets',
    locks: 'Arrêts de début et de fin',
  },
  header: {
    guide: 'Guide : affiché, jamais brodé',
    guideOff: 'Broder cet objet (pas un guide)',
  },
  bar: {
    label: 'Actions sur la sélection',
    linked: 'Copie liée',
    linkedHint: 'Afficher les réglages des copies liées',
    motif: 'Motif',
    envelope: 'Enveloppe',
    envelopeHint: 'Courber en une forme : arche, vague, bombé…',
    // ui-fn (arrange/digitize): the simulator's bar at the needle
    needleLabel: 'À l’aiguille dans « {{name}} »',
    split: 'Couper ici',
    pins: 'Repères',
    pinsHint: 'Placer une coupe, un arrêt ou un arrêt de fin là où se trouve l’aiguille',
  },
  transform: {
    label: 'Position et taille',
    x: 'X (centre)',
    y: 'Y (centre)',
    wShort: 'L',
    hShort: 'H',
  },
  seq: {
    details: 'Broderie de la sélection',
    none: 'Sélectionnez des objets pour définir comment ils sont brodés : ce qui vient après eux, entrée et sortie.',
    after: 'Après',
    entry: 'Entrée / sortie',
    pins: 'Fonctions machine',
    unit: 'Unité',
    chipOpen: 'Des détails de broderie sont définis pour la sélection : ouvrir l’ordre de broderie',
    chip: {
      trim: 'coupe',
      travel: 'déplacement',
      stop: 'arrêt',
      entry: 'début / fin propres',
      pins_one: '{{count}} fonction',
      pins_other: '{{count}} fonctions',
      unit: 'unité {{n}}',
    },
  },
};
