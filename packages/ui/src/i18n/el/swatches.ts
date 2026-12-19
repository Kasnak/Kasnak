// Greek (beta, machine-translated) strings of swatches/i18n.ts; same keys as swatchesEn, terms in docs/i18n-glossary.md.
import type { swatchesEn } from '../../swatches/i18n';
import type { Localized } from '../en';

export const swatchesEl: Localized<typeof swatchesEn> = {
  action: 'Δοκιμαστικά δείγματα…',
  title: 'Δοκιμαστικά δείγματα',
  intro: 'Αντίγραφα του επιλεγμένου αντικειμένου σε πλέγμα, με μία ρύθμιση να αλλάζει βήμα-βήμα από μια τιμή σε μια άλλη, το καθένα με ετικέτα την τιμή του. Κεντήστε τα και διαλέξτε το καλύτερο.',
  setting: 'Ρύθμιση',
  params: {
    spacing: 'Πυκνότητα (απόσταση)',
    stitch_length: 'Μήκος βελονιάς',
    pull_comp: 'Αντιστάθμιση έλξης',
    width: 'Πλάτος',
    angle: 'Γωνία',
    lean: 'Κλίση',
  },
  from: 'Από',
  to: 'Έως',
  steps: 'Δείγματα',
  labels: 'Ετικέτα με την τιμή σε κάθε δείγμα',
  count_one: 'Δημιουργεί {{count}} δείγμα, {{columns}} ανά σειρά.',
  count_other: 'Δημιουργεί {{count}} δείγματα, {{columns}} ανά σειρά.',
  make: 'Δημιουργία',
  selectOne: 'Επιλέξτε πρώτα ένα αντικείμενο.',
  none: 'Αυτός ο τύπος βελονιάς δεν έχει ρύθμιση για δοκιμή.',
  failed: 'Δεν ήταν δυνατή η δημιουργία των δειγμάτων: {{message}}',
  cmd: 'Δοκιμαστικά δείγματα',
};
