// German (beta, machine-translated) strings of brushes/i18n.ts; same keys, terms in docs/i18n-glossary.md.
import type { brushesEn, brushHintsEn, brushToolsEn } from '../../brushes/i18n';

export const brushToolsDe: typeof brushToolsEn = {
  fillBrush: 'Füllpinsel',
  smoothBrush: 'Glättungspinsel',
  pathEraser: 'Pfad-Radierer',
  joinBrush: 'Verbindungspinsel',
};

export const brushHintsDe: typeof brushHintsEn = {
  fillBrush: 'Füllung im aktiven Garn malen · wo sie eine Füllung desselben Garns berührt, werden beide zu einer Form · Alt+Ziehen: aus diesen Füllungen radieren · [ / ] ändern die Größe',
  smoothBrush: 'Entlang einer gewählten Linie oder Kontur ziehen, um dort das Zittern zu entfernen · scharfe Ecken bleiben · nichts gewählt: die Linien unter dem Pinsel · [ / ] ändern die Größe',
  pathEraser: 'Über eine gewählte Linie ziehen, um diesen Teil wegzuschneiden (offene Enden bleiben) · bei einer Füllung entsteht eine Kerbe · nichts gewählt: was unter dem Pinsel liegt · [ / ] ändern die Größe',
  joinBrush: 'Von einem offenen Ende der gewählten Linien zu einem anderen streichen, um sie zu verbinden · von einem Ende einer Linie zu ihrem anderen Ende, um sie zu schließen · [ / ] ändern die Größe',
};

export const brushesDe: typeof brushesEn = {
  size: 'Größe',
  sizeHint: 'Pinseldurchmesser. [ und ] machen ihn kleiner oder größer.',
  strength: 'Stärke',
  strengthHint: 'Wie viel Zittern entfernt wird: höhere Werte glätten größere Unebenheiten.',
  name: 'Gemalte Füllung',
  nothing: 'Unter dem Pinsel gibt es nichts zu ändern. Wählen Sie zuerst eine Linie oder Kontur, oder streichen Sie über eine.',
  noEnds: 'Streichen Sie von einem offenen Linienende zu einem anderen.',
  noSmoother: 'Dieser Teil ist mit dieser Stärke so glatt wie möglich. Erhöhen Sie die Stärke, um größere Unebenheiten zu glätten.',
  cmd: {
    paint: 'Füllpinsel',
    erase: 'Mit dem Füllpinsel radieren',
    smooth: 'Glättungspinsel',
    cut: 'Pfad-Radierer',
  },
};
