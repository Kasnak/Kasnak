// Spanish (beta, machine-translated) strings of builders/i18n.ts; same keys as buildersEn, terms in docs/i18n-glossary.md.
import type { buildersEn } from '../../builders/i18n';

export const buildersEs: typeof buildersEn = {
  pivot: 'Centro de giro: arrástralo para moverlo (se ajusta a puntos y centros) · doble clic: vuelve al centro',
  actions: {
    roundCorners: 'Redondear esquinas…',
    transformAgain: 'Repetir transformación',
    resetPivot: 'Centro de giro de vuelta al centro',
  },
  round: {
    title: 'Redondear esquinas',
    radius: 'Radio',
    radiusHint: 'Cada esquina se redondea solo hasta donde lo permiten sus lados.',
    style: 'Estilo de esquina',
    round: 'Redonda',
    inverted: 'Invertida',
    chamfer: 'Chaflán',
    count_one: '{{count}} esquina aguda',
    count_other: '{{count}} esquinas agudas',
    none: 'Primero selecciona una forma con esquinas agudas entre lados rectos.',
  },
  hints: {
    shapeBuilder: 'Arrastra sobre las áreas para unirlas en una forma · Alt+arrastrar las elimina · haz clic en un área para convertirla en una forma propia',
    shapeBuilderSelect: 'Selecciona dos o más formas cerradas superpuestas (haz clic aquí en las formas para añadirlas)',
    shapeBuilderMany: 'Demasiadas formas para el creador de formas: selecciona 12 como máximo',
    select: 'Arrastra para mover (Ctrl al soltar: deja una copia) · arrastra el manejador redondo para girar (Shift = 15°, Alt al soltar: deja una copia) · haz clic en él para el centro de giro y arrástralo a donde quieras · Ctrl+Shift+D: repetir transformación',
    nodes: 'Arrastra puntos, manejadores o el contorno · haz clic en el contorno para añadir un punto (Alt+clic: curva) · arrastra el pequeño manejador dentro de una esquina para redondearla (Shift = pasos de 0,5 mm) · Delete elimina · C esquina/curva · las flechas mueven · Alt = sin imán · Esc o Enter al terminar',
  },
  cmd: {
    merge: 'Unir áreas',
    remove: 'Eliminar áreas',
    roundCorners: 'Redondear esquinas',
    moveCopy: 'Mover una copia',
    rotateCopy: 'Girar una copia',
    again: 'Repetir transformación',
  },
};
