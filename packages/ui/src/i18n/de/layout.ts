// German (beta, machine-translated) strings of functions/i18n.ts; same keys as layoutEn, terms in docs/i18n-glossary.md.
import type { layoutEn } from '../../functions/i18n';

export const layoutDe: typeof layoutEn = {
  fn: {
    none: 'Es ist keine Funktion geöffnet.',
    close: 'Schließen',
    collapse: 'Funktionsfeld ausblenden',
    expandNamed: '„{{name}}“ anzeigen',
    resize: 'Breite des Funktionsfelds',
    underPanel: 'Die Auswahl liegt unter diesem Feld.',
    moveView: 'Ansicht verschieben',
  },
  props: {
    collapse: 'Eigenschaftenfeld ausblenden',
    expand: 'Eigenschaftenfeld anzeigen',
  },
  actions: {
    toggleProps: 'Eigenschaftenfeld ein-/ausblenden',
    toggleFn: 'Funktionsfeld ein-/ausblenden',
  },
  groups: {
    stitch: 'Garn & Stich',
    pullPush: 'Zug & Schub',
    advanced: 'Erweitert',
    effects: 'Effekte',
    locks: 'Anfangs- & Endvernähung',
  },
  header: {
    guide: 'Hilfslinie: wird angezeigt, aber nie gestickt',
    guideOff: 'Dieses Objekt sticken (keine Hilfslinie)',
  },
  bar: {
    label: 'Auswahlaktionen',
    linked: 'Verknüpfte Kopie',
    linkedHint: 'Einstellungen der verknüpften Kopien anzeigen',
    motif: 'Motiv',
    envelope: 'Hülle',
    envelopeHint: 'In eine Form biegen: Bogen, Welle, Wölbung…',
    // ui-fn (arrange/digitize): the simulator's bar at the needle
    needleLabel: 'An der Nadel in „{{name}}“',
    split: 'Hier teilen',
    pins: 'Pins',
    pinsHint: 'Einen Fadenschnitt, Stopp oder eine Endvernähung dort setzen, wo die Nadel steht',
  },
  transform: {
    label: 'Position und Größe',
    x: 'X (Mitte)',
    y: 'Y (Mitte)',
    wShort: 'B',
    hShort: 'H',
  },
  seq: {
    details: 'Stickablauf der Auswahl',
    none: 'Wählen Sie Objekte aus, um festzulegen, wie sie gestickt werden: was danach kommt, Einstieg und Ausstieg.',
    after: 'Danach',
    entry: 'Ein / Aus',
    pins: 'Maschinenfunktionen',
    unit: 'Einheit',
    chipOpen: 'Für die Auswahl sind Stickdetails festgelegt: Stickreihenfolge öffnen',
    chip: {
      trim: 'Fadenschnitt',
      travel: 'Verbindungsstich',
      stop: 'Stopp',
      entry: 'eigener Start / eigenes Ende',
      pins_one: '{{count}} Funktion',
      pins_other: '{{count}} Funktionen',
      unit: 'Einheit {{n}}',
    },
  },
};
