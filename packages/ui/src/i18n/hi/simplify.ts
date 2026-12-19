// Hindi (beta, machine-translated) strings of simplify/i18n.ts; same keys as simplifyEn, terms in docs/i18n-glossary.md.
import type { simplifyEn } from '../../simplify/i18n';
import type { Localized } from '../en';

export const simplifyHi: Localized<typeof simplifyEn> = {
  action: 'जल्दी सिलने लायक बनाएँ…',
  title: 'जल्दी सिलाई',
  intro: 'कम धागे, कोई बारीक डिटेल नहीं, कम ट्रिम। लागू करने से पहले ही कुल आँकड़े दिखाते हैं कि क्या बदलेगा।',
  threads: 'धागे मिलाएँ',
  threadsHint: 'सबसे मिलते-जुलते धागे तब तक मिलाए जाते हैं जब तक इतने न रह जाएँ।',
  threadsLeft: 'बचे धागे',
  details: 'छोटी डिटेल हटाएँ',
  detailsHint: 'जो आकृतियाँ दोनों दिशाओं में इससे छोटी हैं, वे छोड़ दी जाती हैं।',
  detailsSize: 'इससे छोटी',
  connect: 'गैप पार सिलें',
  connectHint: 'एक ही धागे के इतने लंबे तक के गैप ट्रिम की जगह सिलकर पार किए जाते हैं।',
  connectSize: 'इतने तक के गैप',
  group: 'हर धागा एक बार में सिलें',
  groupHint: 'एक धागे का सब कुछ साथ में सिलता है, जो ऊपर है वह ऊपर ही रहता है।',
  unite: 'एक धागे की छूती आकृतियाँ जोड़ें',
  uniteNone: 'नहीं',
  uniteSame: 'एक जैसा स्टिच',
  uniteAll: 'सभी',
  totals: 'पहले → बाद में',
  rows: {
    threads: 'धागे',
    colorChanges: 'रंग बदलना',
    trims: 'ट्रिम',
    stitches: 'स्टिच',
    time: 'सिलाई का समय',
  },
  working: 'कुल आँकड़े निकाले जा रहे हैं…',
  nothing: 'इन सेटिंग से कुछ नहीं बदलता।',
  failed: 'कुल आँकड़े नहीं निकल सके: {{message}}',
  apply: 'लागू करें',
  cmd: 'जल्दी सिलने लायक बनाएँ',
};
