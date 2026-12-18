// Greek (beta, machine-translated) strings of functions/i18n.ts; same keys as layoutEn, terms in docs/i18n-glossary.md.
import type { layoutEn } from '../../functions/i18n';
import type { Localized } from '../en';

export const layoutEl: Localized<typeof layoutEn> = {
  fn: {
    none: 'Δεν είναι ανοιχτή καμία λειτουργία.',
    close: 'Κλείσιμο',
    collapse: 'Απόκρυψη του πίνακα λειτουργιών',
    expandNamed: 'Εμφάνιση «{{name}}»',
    resize: 'Πλάτος πίνακα λειτουργιών',
    underPanel: 'Η επιλογή βρίσκεται κάτω από αυτόν τον πίνακα.',
    moveView: 'Μετακίνηση της προβολής',
  },
  props: {
    collapse: 'Απόκρυψη του πίνακα ιδιοτήτων',
    expand: 'Εμφάνιση του πίνακα ιδιοτήτων',
  },
  actions: {
    toggleProps: 'Εμφάνιση / απόκρυψη πίνακα ιδιοτήτων',
    toggleFn: 'Εμφάνιση / απόκρυψη πίνακα λειτουργιών',
  },
  groups: {
    stitch: 'Κλωστή & βελονιά',
    pullPush: 'Έλξη & ώθηση',
    advanced: 'Προχωρημένα',
    effects: 'Εφέ',
    locks: 'Ασφάλιση αρχής & τέλους',
  },
  header: {
    guide: 'Οδηγός: εμφανίζεται, δεν κεντιέται ποτέ',
    guideOff: 'Κέντημα αυτού του αντικειμένου (όχι οδηγός)',
  },
  bar: {
    label: 'Ενέργειες επιλογής',
    linked: 'Συνδεδεμένο αντίγραφο',
    linkedHint: 'Εμφάνιση των ρυθμίσεων των συνδεδεμένων αντιγράφων',
    motif: 'Μοτίβο',
    envelope: 'Περίβλημα',
    envelopeHint: 'Λύγισμα σε σχήμα: τόξο, κύμα, διόγκωση…',
    needleLabel: 'Στη βελόνα στο «{{name}}»',
    split: 'Διαίρεση εδώ',
    pins: 'Καρφίτσες',
    pinsHint: 'Καρφιτσώστε κόψιμο κλωστής, στάση ή βελονιά ασφάλισης τέλους εκεί που είναι η βελόνα',
  },
  transform: {
    label: 'Θέση και μέγεθος',
    x: 'X (κέντρο)',
    y: 'Y (κέντρο)',
    wShort: 'Π',
    hShort: 'Υ',
  },
  seq: {
    details: 'Κέντημα της επιλογής',
    none: 'Επιλέξτε αντικείμενα για να ορίσετε πώς κεντιούνται: τι ακολουθεί μετά από αυτά, είσοδος και έξοδος.',
    after: 'Μετά',
    entry: 'Είσοδος / έξοδος',
    pins: 'Λειτουργίες μηχανής',
    unit: 'Μονάδα',
    chipOpen: 'Έχουν οριστεί λεπτομέρειες κεντήματος για την επιλογή: άνοιγμα της σειράς κεντήματος',
    chip: {
      trim: 'κόψιμο',
      travel: 'μετάβαση',
      stop: 'στάση',
      entry: 'δική του αρχή / τέλος',
      pins_one: '{{count}} λειτουργία',
      pins_other: '{{count}} λειτουργίες',
      unit: 'μονάδα {{n}}',
    },
  },
};
