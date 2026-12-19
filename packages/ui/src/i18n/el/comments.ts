// Greek (beta, machine-translated) strings of comments/i18n.ts; same keys as commentsEn, terms in docs/i18n-glossary.md.
import type { commentsEn } from '../../comments/i18n';
import type { Localized } from '../en';

export const commentsEl: Localized<typeof commentsEn> = {
  title: 'Σχόλια',
  hint: 'Κάντε κλικ για να καρφιτσώσετε ένα σχόλιο · πάνω σε αντικείμενο συνδέεται με αυτό και μετακινείται μαζί του · σύρετε μια καρφίτσα για να τη μετακινήσετε',
  pin: 'Σχόλιο {{n}}',
  assistant: 'Βοηθός AI',
  placeholder: 'Μια σημείωση για εσάς ή για τον βοηθό AI…',
  text: 'Κείμενο σχολίου',
  keys: 'Enter: αποθήκευση · Shift+Enter: νέα γραμμή · Esc: ακύρωση',
  attachedTo: 'Συνδεδεμένο με: {{name}}',
  save: 'Αποθήκευση',
  resolve: 'Επίλυση',
  reopen: 'Άνοιγμα ξανά',
  delete: 'Διαγραφή',
  button_one: '{{count}} ανοιχτό σχόλιο, εμφάνιση λίστας',
  button_other: '{{count}} ανοιχτά σχόλια, εμφάνιση λίστας',
  showPins: 'Εμφάνιση στον καμβά',
  filter: 'Ποια σχόλια',
  filters: {
    open: 'Ανοιχτά',
    resolved: 'Επιλυμένα',
    all: 'Όλα',
  },
  empty: {
    open: 'Κανένα ανοιχτό σχόλιο.',
    resolved: 'Κανένα επιλυμένο σχόλιο.',
    all: 'Δεν υπάρχουν ακόμη σχόλια.',
  },
  cmd: {
    add: 'Προσθήκη σχολίου',
    edit: 'Επεξεργασία σχολίου',
    move: 'Μετακίνηση σχολίου',
    attach: 'Σύνδεση σχολίου',
    detach: 'Αποσύνδεση σχολίου',
    resolve: 'Επίλυση σχολίου',
    reopen: 'Άνοιγμα σχολίου ξανά',
    delete: 'Διαγραφή σχολίου',
    change: 'Αλλαγή σχολίων',
  },
  actions: {
    show: 'Εμφάνιση ή απόκρυψη σχολίων',
  },
};
