// German (beta, machine-translated) strings of builders/i18n.ts; same keys as buildersEn, terms in docs/i18n-glossary.md.
import type { buildersEn } from '../../builders/i18n';

export const buildersDe: typeof buildersEn = {
  pivot: 'Drehpunkt: zum Verschieben ziehen (rastet an Punkten und Mittelpunkten ein) · Doppelklick: zurück in die Mitte',
  actions: {
    roundCorners: 'Ecken abrunden…',
    transformAgain: 'Transformation wiederholen',
    resetPivot: 'Drehpunkt zurück in die Mitte',
  },
  round: {
    title: 'Ecken abrunden',
    radius: 'Radius',
    radiusHint: 'Jede Ecke wird nur so weit abgerundet, wie ihre Seiten es zulassen.',
    style: 'Eckenform',
    round: 'Rund',
    inverted: 'Umgekehrt',
    chamfer: 'Fase',
    count_one: '{{count}} spitze Ecke',
    count_other: '{{count}} spitze Ecken',
    none: 'Wählen Sie zuerst eine Form mit spitzen Ecken zwischen geraden Seiten.',
  },
  hints: {
    shapeBuilder: 'Über Bereiche ziehen, um sie zu einer Form zu vereinen · Alt+Ziehen entfernt sie · einen Bereich anklicken, um ihn zu einer eigenen Form zu machen',
    shapeBuilderSelect: 'Wählen Sie zwei oder mehr sich überlappende geschlossene Formen (hier Formen anklicken, um sie hinzuzufügen)',
    shapeBuilderMany: 'Zu viele Formen für den Formgenerator: höchstens 12 auswählen',
    select: 'Ziehen zum Verschieben (Strg beim Loslassen: Kopie zurücklassen) · den runden Anfasser ziehen zum Drehen (Shift = 15°, Alt beim Loslassen: Kopie zurücklassen) · anklicken für den Drehpunkt, den Sie dann beliebig ziehen · Strg+Shift+D: Transformation wiederholen',
    nodes: 'Punkte, Anfasser oder den Umriss ziehen · Umriss anklicken, um einen Punkt hinzuzufügen (Alt+Klick: Kurve) · den kleinen Anfasser in einer Ecke ziehen, um sie abzurunden (Shift = 0,5-mm-Schritte) · Delete entfernt · C Ecke/Kurve · Pfeiltasten verschieben · Alt = kein Einrasten · Esc oder Enter zum Abschließen',
  },
  cmd: {
    merge: 'Bereiche vereinen',
    remove: 'Bereiche entfernen',
    roundCorners: 'Ecken abrunden',
    moveCopy: 'Kopie verschieben',
    rotateCopy: 'Kopie drehen',
    again: 'Transformation wiederholen',
  },
};
