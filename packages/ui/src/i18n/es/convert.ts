// Spanish (beta, machine-translated) strings of convert/i18n.ts; same keys as convertEn, terms in docs/i18n-glossary.md.
import type { convertEn } from '../../convert/i18n';

export const convertEs: typeof convertEn = {
  action: 'Convertir en objetos…',
  title: 'Convertir en objetos',
  intro: 'Kasnak encuentra las columnas de satén, los rellenos y las líneas de puntada en las puntadas de un archivo de máquina. Después puede cambiar su tamaño y editarlas, y las puntadas se calculan de nuevo con la densidad correcta.',
  keep: 'Las puntadas originales se quedan ocultas en el diseño hasta que las borre.',
  scope: 'Convertir',
  scopeSelected: 'Selección',
  scopeAll: 'Todo el diseño',
  before: 'Antes',
  after: 'Después',
  found: 'Encontrado',
  rows: {
    satins: 'Columnas de satén',
    fills: 'Rellenos',
    runs: 'Líneas de puntada',
    triples: 'Puntadas triples',
    kept: 'Conservado como puntadas',
  },
  dropped: 'Se omiten {{n}} puntadas de base, recorrido y remate: Kasnak cose las suyas.',
  working: 'Leyendo las puntadas…',
  nothing: 'Nada que convertir: aquí no hay puntadas de un archivo de máquina, o no se reconoció nada en ellas.',
  failed: 'No se pudieron leer las puntadas: {{message}}',
  apply: 'Convertir',
  cmd: 'Convertir en objetos',
  done: 'Convertido. Las puntadas originales están ocultas en la lista de objetos.',
};
