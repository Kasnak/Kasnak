// Hindi (beta, machine-translated) strings of builders/i18n.ts; same keys as buildersEn, terms in docs/i18n-glossary.md.
import type { buildersEn } from '../../builders/i18n';
import type { Localized } from '../en';

export const buildersHi: Localized<typeof buildersEn> = {
  pivot: 'घुमाव केंद्र: खिसकाने के लिए खींचें (यह पॉइंट और केंद्रों पर चिपकता है) · डबल-क्लिक: वापस बीच में',
  actions: {
    roundCorners: 'कोने गोल करें…',
    transformAgain: 'फिर वही बदलाव',
    resetPivot: 'घुमाव केंद्र वापस बीच में',
  },
  round: {
    title: 'कोने गोल करें',
    radius: 'रेडियस',
    radiusHint: 'हर कोना उतना ही गोल होता है जितना उसकी भुजाएँ जगह देती हैं।',
    style: 'कोने का स्टाइल',
    round: 'गोल',
    inverted: 'उल्टा गोल',
    chamfer: 'तिरछा कट',
    count_one: '{{count}} नुकीला कोना',
    count_other: '{{count}} नुकीले कोने',
    none: 'पहले ऐसी आकृति चुनें जिसमें सीधी भुजाओं के बीच नुकीले कोने हों।',
  },
  hints: {
    shapeBuilder: 'हिस्सों को एक आकृति में मिलाने के लिए उन पर खींचें · Alt+खींचें उन्हें हटाता है · किसी हिस्से को अलग आकृति बनाने के लिए उस पर क्लिक करें',
    shapeBuilderSelect: 'एक-दूसरे पर चढ़ी दो या ज़्यादा बंद आकृतियाँ चुनें (जोड़ने के लिए यहाँ आकृतियों पर क्लिक करें)',
    shapeBuilderMany: 'शेप बिल्डर के लिए बहुत ज़्यादा आकृतियाँ: ज़्यादा से ज़्यादा 12 चुनें',
    select: 'खिसकाने के लिए खींचें (छोड़ते समय Ctrl: एक कॉपी छोड़ें) · घुमाने के लिए गोल हैंडल खींचें (Shift = 15°, छोड़ते समय Alt: एक कॉपी छोड़ें) · घुमाव केंद्र के लिए उस पर क्लिक करें, फिर उसे कहीं भी खींचें · Ctrl+Shift+D: फिर वही बदलाव',
    nodes: 'पॉइंट, हैंडल या रूपरेखा खींचें · पॉइंट जोड़ने के लिए रूपरेखा पर क्लिक करें (Alt+क्लिक: कर्व) · कोना गोल करने के लिए उसके अंदर का छोटा हैंडल खींचें (Shift = 0.5 mm के कदम) · Delete हटाता है · C कोना/कर्व · तीर कुंजियाँ थोड़ा खिसकाती हैं · Alt = स्नैप नहीं · हो जाने पर Esc या Enter',
  },
  cmd: {
    merge: 'हिस्से मिलाएँ',
    remove: 'हिस्से हटाएँ',
    roundCorners: 'कोने गोल करें',
    moveCopy: 'कॉपी खिसकाएँ',
    rotateCopy: 'कॉपी घुमाएँ',
    again: 'फिर वही बदलाव',
  },
};
