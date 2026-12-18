// French (beta, machine-translated) strings of convert/i18n.ts; same keys as convertEn, terms in docs/i18n-glossary.md.
import type { convertEn } from '../../convert/i18n';

export const convertFr: typeof convertEn = {
  action: 'Convertir en objets…',
  title: 'Convertir en objets',
  intro: 'Kasnak retrouve les colonnes de satin, les remplissages et les lignes de points dans les points d’un fichier machine. Vous pouvez ensuite les redimensionner et les modifier, et les points sont recalculés avec la bonne densité.',
  keep: 'Les points d’origine restent masqués dans le motif jusqu’à ce que vous les supprimiez.',
  scope: 'Convertir',
  scopeSelected: 'Sélection',
  scopeAll: 'Tout le motif',
  before: 'Avant',
  after: 'Après',
  found: 'Trouvé',
  rows: {
    satins: 'Colonnes de satin',
    fills: 'Remplissages',
    runs: 'Lignes de points',
    triples: 'Points triples',
    kept: 'Gardé en points',
  },
  dropped: '{{n}} points de sous-couche, de déplacement et d’arrêt sont laissés de côté : Kasnak brode les siens.',
  working: 'Lecture des points…',
  nothing: 'Rien à convertir : aucun point de fichier machine ici, ou rien n’y a été reconnu.',
  failed: 'Les points n’ont pas pu être lus : {{message}}',
  apply: 'Convertir',
  cmd: 'Convertir en objets',
  done: 'Converti. Les points d’origine sont masqués dans la liste des objets.',
};
