// Hindi (beta, machine-translated) strings of draw/i18n.ts; same keys as drawEn, terms in docs/i18n-glossary.md.
import type { drawEn } from '../../draw/i18n';
import type { Localized } from '../en';

export const drawHi: Localized<typeof drawEn> = {
  snap: {
    anchor: 'एंकर',
    centre: 'केंद्र',
    intersection: 'कटान',
    onPath: 'लाइन पर',
    align: 'सीध',
  },
  actions: {
    smartGuides: 'स्मार्ट गाइड',
    pen: 'पेन',
    addPoint: 'पॉइंट जोड़ें',
    deletePoint: 'पॉइंट हटाएँ',
    convertPoint: 'पॉइंट बदलें',
  },
  flyout: {
    title: 'पेन और पॉइंट टूल',
    open: 'और पेन टूल (देर तक दबाएँ, राइट क्लिक या →)',
  },
  hints: {
    pen: 'क्लिक: कोना · राइट क्लिक: कर्व पॉइंट (अपने आप) · खींचें: चिकना कर्व · Alt+खींचें: एक हैंडल (कोना) · Shift = 0/45/90° · बंद करने के लिए पहले पॉइंट पर क्लिक करें · जोड़ने के लिए चुनी गई लाइन के सिरे पर क्लिक करें · पूरा करने के लिए Enter',
    addPoint: 'वहाँ पॉइंट जोड़ने के लिए रूपरेखा पर क्लिक करें (आकृति वैसी ही रहती है)',
    deletePoint: 'हटाने के लिए पॉइंट पर क्लिक करें (आकृति बनाए रखने के लिए कर्व फिर से बैठाया जाता है)',
    convertPoint: 'पॉइंट पर क्लिक: कोना ↔ चिकना · पॉइंट खींचें: नए बराबर हैंडल · हैंडल खींचें: सिर्फ़ उसे खिसकाएँ (कोना)',
  },
  cmd: {
    join: 'लाइनें जोड़ें',
    close: 'लाइन बंद करें',
  },
};
