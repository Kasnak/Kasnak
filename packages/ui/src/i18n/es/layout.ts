// Spanish (beta, machine-translated) strings of functions/i18n.ts; same keys as layoutEn, terms in docs/i18n-glossary.md.
import type { layoutEn } from '../../functions/i18n';

export const layoutEs: typeof layoutEn = {
  fn: {
    none: 'No hay ninguna función abierta.',
    close: 'Cerrar',
    collapse: 'Ocultar el panel de funciones',
    expandNamed: 'Mostrar “{{name}}”',
    resize: 'Ancho del panel de funciones',
    underPanel: 'La selección queda bajo este panel.',
    moveView: 'Mover la vista',
  },
  props: {
    collapse: 'Ocultar el panel de propiedades',
    expand: 'Mostrar el panel de propiedades',
  },
  actions: {
    toggleProps: 'Mostrar / ocultar el panel de propiedades',
    toggleFn: 'Mostrar / ocultar el panel de funciones',
  },
  groups: {
    stitch: 'Hilo y puntada',
    pullPush: 'Tirón y empuje',
    advanced: 'Avanzado',
    effects: 'Efectos',
    locks: 'Remate inicial y final',
  },
  header: {
    guide: 'Guía: se muestra, nunca se borda',
    guideOff: 'Bordar este objeto (no es una guía)',
  },
  bar: {
    label: 'Acciones de la selección',
    linked: 'Copia vinculada',
    linkedHint: 'Mostrar los ajustes de las copias vinculadas',
    motif: 'Motivo',
    envelope: 'Envolvente',
    envelopeHint: 'Curvar en una forma: arco, onda, abombado…',
    // ui-fn (arrange/digitize): the simulator's bar at the needle
    needleLabel: 'En la aguja en “{{name}}”',
    split: 'Dividir aquí',
    pins: 'Marcas',
    pinsHint: 'Fijar un corte, una parada o un remate donde está la aguja',
  },
  transform: {
    label: 'Posición y tamaño',
    x: 'X (centro)',
    y: 'Y (centro)',
    wShort: 'An',
    hShort: 'Al',
  },
  seq: {
    details: 'Bordado de la selección',
    none: 'Selecciona objetos para definir cómo se bordan: qué va después, entrada y salida.',
    after: 'Después',
    entry: 'Entrada / salida',
    pins: 'Funciones de máquina',
    unit: 'Unidad',
    chipOpen: 'Hay detalles de bordado definidos para la selección: abrir el orden de bordado',
    chip: {
      trim: 'corte',
      travel: 'recorrido',
      stop: 'parada',
      entry: 'inicio / final propios',
      pins_one: '{{count}} función',
      pins_other: '{{count}} funciones',
      unit: 'unidad {{n}}',
    },
  },
};
