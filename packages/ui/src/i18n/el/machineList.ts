// Greek (beta, machine-translated) strings of machines/i18n.ts; same keys as machineListEn, terms in docs/i18n-glossary.md.
import type { machineListEn } from '../../machines/i18n';
import type { Localized } from '../en';

export const machineListEl: Localized<typeof machineListEn> = {
  search: 'Αναζήτηση μηχανών',
  searchPlaceholder: 'Μάρκα ή μοντέλο, π.χ. PE800',
  generic: 'Οποιαδήποτε μηχανή, κατά μορφή αρχείου',
  class: {
    home: 'Οικιακή',
    'home-multi': 'Οικιακή πολυβελονική',
    commercial: 'Επαγγελματική',
    industrial: 'Βιομηχανική',
    other: 'Άλλη',
  },
  largest: 'μέγιστο {{size}}',
  heads_one: '{{count}} κεφαλή',
  heads_other: '{{count}} κεφαλές',
  models_one: '{{count}} μοντέλο',
  models_other: '{{count}} μοντέλα',
  none: 'Καμία μηχανή δεν ταιριάζει με «{{query}}».',
  findModel: 'Εύρεση της μηχανής μου κατά μάρκα και μοντέλο',
  customHoop: 'Προσαρμοσμένο τελάρο…',
  round: 'Στρογγυλό',
  diameter: 'Διάμετρος',
  editHoop: 'Επεξεργασία τελάρου',
  editHoopNamed: 'Επεξεργασία τελάρου {{name}}',
  saveHoop: 'Αποθήκευση τελάρου',
  unverified: 'μη επαληθευμένο',
  hoopIncluded: 'Συνοδεύει τη μηχανή',
  hoopOptional: 'Πωλείται χωριστά',
  hoopLegacy: 'Παλαιότερο μέγεθος (μη επαληθευμένο)',
  sewingField: 'Κεντάει έως {{size}}.',
  turnHoop: 'Περιστροφή τελάρου κατά 90°',
  preset: 'Αφετηρία',
  presetCustom: 'Δικό μου μέγεθος',
};
