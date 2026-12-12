// Spanish (beta, machine-translated) strings of draw/i18n.ts; same keys as drawEn, terms in docs/i18n-glossary.md.
import type { drawEn } from '../../draw/i18n';

export const drawEs: typeof drawEn = {
  snap: {
    anchor: 'ancla',
    centre: 'centro',
    intersection: 'intersección',
    onPath: 'en el trazado',
    align: 'alinear',
  },
  actions: {
    smartGuides: 'Guías inteligentes',
    pen: 'Pluma',
    addPoint: 'Añadir punto',
    deletePoint: 'Eliminar punto',
    convertPoint: 'Convertir punto',
  },
  flyout: {
    title: 'Herramientas de pluma y de puntos',
    open: 'Más herramientas de pluma (pulsación larga, clic derecho o →)',
  },
  hints: {
    pen: 'Clic: esquina · clic derecho: punto de curva (automático) · arrastrar: curva suave · Alt+arrastrar: un manejador (esquina) · Shift = 0/45/90° · clic en el primer punto para cerrar · clic en un extremo de una línea seleccionada para unir · Enter para terminar',
    addPoint: 'Haz clic en un contorno para añadir un punto ahí (la forma no cambia)',
    deletePoint: 'Haz clic en un punto para quitarlo (la curva se reajusta para mantener la forma)',
    convertPoint: 'Clic en un punto: esquina ↔ suave · arrastrar un punto: nuevos manejadores simétricos · arrastrar un manejador: moverlo solo (esquina)',
  },
  cmd: {
    join: 'Unir líneas',
    close: 'Cerrar línea',
  },
};
