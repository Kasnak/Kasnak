// Hindi (beta, machine-translated) strings of comments/i18n.ts; same keys as commentsEn, terms in docs/i18n-glossary.md.
import type { commentsEn } from '../../comments/i18n';
import type { Localized } from '../en';

export const commentsHi: Localized<typeof commentsEn> = {
  title: 'टिप्पणियाँ',
  hint: 'टिप्पणी लगाने के लिए क्लिक करें · किसी ऑब्जेक्ट पर लगाने से वह उससे जुड़ जाती है और उसके साथ खिसकती है · पिन को खिसकाने के लिए खींचें',
  pin: 'टिप्पणी {{n}}',
  assistant: 'AI सहायक',
  placeholder: 'अपने लिए या AI सहायक के लिए एक नोट…',
  text: 'टिप्पणी का टेक्स्ट',
  keys: 'Enter सहेजता है · Shift+Enter नई लाइन · Esc रद्द करता है',
  attachedTo: '{{name}} से जुड़ी',
  save: 'सहेजें',
  resolve: 'हल करें',
  reopen: 'फिर खोलें',
  delete: 'हटाएँ',
  button_one: '{{count}} खुली टिप्पणी, सूची दिखाएँ',
  button_other: '{{count}} खुली टिप्पणियाँ, सूची दिखाएँ',
  showPins: 'कैनवास पर दिखाएँ',
  filter: 'कौन-सी टिप्पणियाँ',
  filters: {
    open: 'खुली',
    resolved: 'हल हुई',
    all: 'सभी',
  },
  empty: {
    open: 'कोई खुली टिप्पणी नहीं।',
    resolved: 'कोई हल हुई टिप्पणी नहीं।',
    all: 'अभी कोई टिप्पणी नहीं।',
  },
  cmd: {
    add: 'टिप्पणी जोड़ें',
    edit: 'टिप्पणी बदलें',
    move: 'टिप्पणी खिसकाएँ',
    attach: 'टिप्पणी ऑब्जेक्ट से जोड़ें',
    detach: 'टिप्पणी अलग करें',
    resolve: 'टिप्पणी हल करें',
    reopen: 'टिप्पणी फिर खोलें',
    delete: 'टिप्पणी हटाएँ',
    change: 'टिप्पणियाँ बदलें',
  },
  actions: {
    show: 'टिप्पणियाँ दिखाएँ या छिपाएँ',
  },
};
