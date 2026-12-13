// Spanish (beta, machine-translated) strings of brushes/i18n.ts; same keys, terms in docs/i18n-glossary.md.
import type { brushesEn, brushHintsEn, brushToolsEn } from '../../brushes/i18n';

export const brushToolsEs: typeof brushToolsEn = {
  fillBrush: 'Pincel de relleno',
  smoothBrush: 'Pincel suavizador',
  pathEraser: 'Borrador de trazados',
  joinBrush: 'Pincel de unión',
};

export const brushHintsEs: typeof brushHintsEn = {
  fillBrush: 'Pinta un relleno con el hilo activo · donde toca un relleno del mismo hilo, ambos pasan a ser una sola forma · Alt+arrastrar: borra de esos rellenos · [ / ] cambian el tamaño',
  smoothBrush: 'Arrastra a lo largo de una línea o contorno seleccionado para quitar el temblor de esa parte · las esquinas marcadas se mantienen · sin selección: las líneas bajo el pincel · [ / ] cambian el tamaño',
  pathEraser: 'Arrastra sobre una línea seleccionada para cortar esa parte (quedan extremos abiertos) · en un relleno recorta una muesca · sin selección: lo que está bajo el pincel · [ / ] cambian el tamaño',
  joinBrush: 'Pasa el pincel de un extremo abierto de las líneas seleccionadas a otro para unirlos · de un extremo de una línea a su otro extremo para cerrarla · [ / ] cambian el tamaño',
};

export const brushesEs: typeof brushesEn = {
  size: 'Tamaño',
  sizeHint: 'Diámetro del pincel. [ y ] lo reducen o lo agrandan.',
  strength: 'Intensidad',
  strengthHint: 'Cuánto temblor se elimina: los valores altos suavizan irregularidades mayores.',
  name: 'Relleno pintado',
  nothing: 'No hay nada que cambiar bajo el pincel. Selecciona primero una línea o un contorno, o pasa el pincel por encima de uno.',
  noEnds: 'Pasa el pincel de un extremo abierto de una línea a otro.',
  noSmoother: 'Esta parte ya está tan suave como permite esta intensidad. Sube la intensidad para suavizar irregularidades mayores.',
  cmd: {
    paint: 'Pincel de relleno',
    erase: 'Borrar con el pincel de relleno',
    smooth: 'Pincel suavizador',
    cut: 'Borrador de trazados',
  },
};
