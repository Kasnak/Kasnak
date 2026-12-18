// Greek (beta, machine-translated) strings of draw/i18n.ts; same keys as drawEn, terms in docs/i18n-glossary.md.
import type { drawEn } from '../../draw/i18n';
import type { Localized } from '../en';

export const drawEl: Localized<typeof drawEn> = {
  snap: {
    anchor: 'κόμβος',
    centre: 'κέντρο',
    intersection: 'τομή',
    onPath: 'στη διαδρομή',
    align: 'ευθυγράμμιση',
  },
  actions: {
    smartGuides: 'Έξυπνοι οδηγοί',
    pen: 'Πένα',
    addPoint: 'Προσθήκη κόμβου',
    deletePoint: 'Διαγραφή κόμβου',
    convertPoint: 'Μετατροπή κόμβου',
  },
  flyout: {
    title: 'Εργαλεία πένας και κόμβων',
    open: 'Περισσότερα εργαλεία πένας (παρατεταμένο πάτημα, δεξί κλικ ή →)',
  },
  hints: {
    pen: 'Κλικ: γωνία · δεξί κλικ: σημείο καμπύλης (αυτόματο) · σύρσιμο: ομαλή καμπύλη · Alt+σύρσιμο: μία λαβή (γωνία) · Shift = 0/45/90° · κλικ στον πρώτο κόμβο για κλείσιμο · κλικ σε άκρο επιλεγμένης γραμμής για ένωση · Enter για ολοκλήρωση',
    addPoint: 'Κάντε κλικ σε ένα περίγραμμα για να προσθέσετε εκεί κόμβο (το σχήμα μένει ίδιο)',
    deletePoint: 'Κάντε κλικ σε έναν κόμβο για να τον αφαιρέσετε (η καμπύλη προσαρμόζεται ώστε να διατηρηθεί το σχήμα)',
    convertPoint: 'Κλικ σε κόμβο: γωνία ↔ ομαλός · σύρσιμο κόμβου: νέες συμμετρικές λαβές · σύρσιμο λαβής: μετακινείται μόνη της (γωνία)',
  },
  cmd: {
    join: 'Ένωση γραμμών',
    close: 'Κλείσιμο γραμμής',
  },
};
