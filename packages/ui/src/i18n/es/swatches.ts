// Spanish (beta, machine-translated) strings of swatches/i18n.ts; same keys as swatchesEn, terms in docs/i18n-glossary.md.
import type { swatchesEn } from '../../swatches/i18n';

export const swatchesEs: typeof swatchesEn = {
  action: 'Muestras de prueba…',
  title: 'Muestras de prueba',
  intro: 'Copias del objeto seleccionado en una cuadrícula, con un ajuste que va de un valor a otro y cada una rotulada con su valor. Bórdalas y elige la mejor.',
  setting: 'Ajuste',
  params: {
    spacing: 'Densidad (espaciado)',
    stitch_length: 'Largo de puntada',
    pull_comp: 'Compensación de tirón',
    width: 'Ancho',
    angle: 'Ángulo',
    lean: 'Inclinación',
  },
  from: 'Desde',
  to: 'Hasta',
  steps: 'Muestras',
  labels: 'Rotular cada muestra con su valor',
  count_one: 'Crea {{count}} muestra, {{columns}} por fila.',
  count_other: 'Crea {{count}} muestras, {{columns}} por fila.',
  make: 'Crear',
  selectOne: 'Selecciona primero un objeto.',
  none: 'Este tipo de puntada no tiene ningún ajuste que probar.',
  failed: 'No se pudieron crear las muestras: {{message}}',
  cmd: 'Muestras de prueba',
};
