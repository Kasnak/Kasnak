// Greek (beta, machine-translated) strings of simplify/i18n.ts; same keys as simplifyEn, terms in docs/i18n-glossary.md.
import type { simplifyEn } from '../../simplify/i18n';
import type { Localized } from '../en';

export const simplifyEl: Localized<typeof simplifyEn> = {
  action: 'Ταχύτερο κέντημα…',
  title: 'Ταχύτερο κέντημα',
  intro: 'Λιγότερες κλωστές, χωρίς μικροσκοπικές λεπτομέρειες, λιγότερα κοψίματα κλωστής. Τα σύνολα δείχνουν τι αλλάζει πριν το εφαρμόσετε.',
  threads: 'Συγχώνευση κλωστών',
  threadsHint: 'Οι πιο όμοιες κλωστές συγχωνεύονται μέχρι να μείνουν τόσες.',
  threadsLeft: 'Κλωστές που μένουν',
  details: 'Αφαίρεση μικρών λεπτομερειών',
  detailsHint: 'Τα σχήματα που είναι μικρότερα από αυτό και στις δύο διαστάσεις παραλείπονται.',
  detailsSize: 'Μικρότερα από',
  connect: 'Κέντημα πάνω από κενά',
  connectHint: 'Τα κενά της ίδιας κλωστής έως αυτό το μήκος κεντιούνται από πάνω αντί να κόβεται η κλωστή.',
  connectSize: 'Κενά έως',
  group: 'Κάθε κλωστή με μία φορά',
  groupHint: 'Κεντάει μαζί ό,τι έχει την ίδια κλωστή, κρατώντας από πάνω ό,τι βρίσκεται από πάνω.',
  unite: 'Ένωση σχημάτων της ίδιας κλωστής που αγγίζονται',
  uniteNone: 'Όχι',
  uniteSame: 'Ίδια βελονιά',
  uniteAll: 'Όλα',
  totals: 'Πριν → μετά',
  rows: {
    threads: 'Κλωστές',
    colorChanges: 'Αλλαγές χρώματος',
    trims: 'Κοψίματα κλωστής',
    stitches: 'Βελονιές',
    time: 'Χρόνος κεντήματος',
  },
  working: 'Υπολογισμός συνόλων…',
  nothing: 'Τίποτα δεν αλλάζει με αυτές τις ρυθμίσεις.',
  failed: 'Δεν ήταν δυνατός ο υπολογισμός των συνόλων: {{message}}',
  apply: 'Εφαρμογή',
  cmd: 'Ταχύτερο κέντημα',
};
