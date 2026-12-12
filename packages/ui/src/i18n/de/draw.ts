// German (beta, machine-translated) strings of draw/i18n.ts; same keys as drawEn, terms in docs/i18n-glossary.md.
import type { drawEn } from '../../draw/i18n';

export const drawDe: typeof drawEn = {
  snap: {
    anchor: 'Ankerpunkt',
    centre: 'Mitte',
    intersection: 'Schnittpunkt',
    onPath: 'auf Pfad',
    align: 'ausrichten',
  },
  actions: {
    smartGuides: 'Intelligente Hilfslinien',
    pen: 'Zeichenstift',
    addPoint: 'Punkt hinzufügen',
    deletePoint: 'Punkt löschen',
    convertPoint: 'Punkt umwandeln',
  },
  flyout: {
    title: 'Zeichenstift- und Punktwerkzeuge',
    open: 'Weitere Zeichenstift-Werkzeuge (lang drücken, Rechtsklick oder →)',
  },
  hints: {
    pen: 'Klick: Eckpunkt · Rechtsklick: Kurvenpunkt (automatisch) · Ziehen: glatte Kurve · Alt+Ziehen: ein Anfasser (Eckpunkt) · Shift = 0/45/90° · ersten Punkt anklicken zum Schließen · Ende einer gewählten Linie anklicken zum Verbinden · Enter zum Beenden',
    addPoint: 'Klicken Sie auf einen Umriss, um dort einen Punkt hinzuzufügen (die Form bleibt gleich)',
    deletePoint: 'Klicken Sie auf einen Punkt, um ihn zu entfernen (die Kurve wird neu angepasst, damit die Form erhalten bleibt)',
    convertPoint: 'Punkt anklicken: Eckpunkt ↔ glatt · Punkt ziehen: neue symmetrische Anfasser · Anfasser ziehen: einzeln verschieben (Eckpunkt)',
  },
  cmd: {
    join: 'Linien verbinden',
    close: 'Linie schließen',
  },
};
