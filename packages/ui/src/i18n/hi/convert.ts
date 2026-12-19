// Hindi (beta, machine-translated) strings of convert/i18n.ts; same keys as convertEn, terms in docs/i18n-glossary.md.
import type { Localized } from '../en';
import type { convertEn } from '../../convert/i18n';

export const convertHi: Localized<typeof convertEn> = {
  action: 'ऑब्जेक्ट में बदलें…',
  title: 'ऑब्जेक्ट में बदलें',
  intro: 'Kasnak मशीन फ़ाइल के स्टिच में सैटिन कॉलम, फ़िल और रनिंग लाइनें पहचानता है। फिर आप उनका साइज़ बदल सकते हैं और उन्हें एडिट कर सकते हैं, और स्टिच सही डेंसिटी से दोबारा बनते हैं।',
  keep: 'असली स्टिच डिज़ाइन में छिपे रहते हैं, जब तक आप उन्हें हटा न दें।',
  scope: 'बदलें',
  scopeSelected: 'चुने हुए',
  scopeAll: 'पूरा डिज़ाइन',
  before: 'पहले',
  after: 'बाद में',
  found: 'मिला',
  rows: {
    satins: 'सैटिन कॉलम',
    fills: 'फ़िल',
    runs: 'रनिंग लाइनें',
    triples: 'ट्रिपल रन',
    kept: 'स्टिच ही रहे',
  },
  dropped: 'अंडरले, ट्रैवल और लॉक के {{n}} स्टिच छोड़ दिए गए: Kasnak अपने स्टिच ख़ुद बनाता है।',
  working: 'स्टिच पढ़े जा रहे हैं…',
  nothing: 'बदलने के लिए कुछ नहीं: यहाँ मशीन फ़ाइल के स्टिच नहीं हैं, या उनमें कुछ पहचाना नहीं गया।',
  failed: 'स्टिच पढ़े नहीं जा सके: {{message}}',
  apply: 'बदलें',
  cmd: 'ऑब्जेक्ट में बदलें',
  done: 'बदल दिया। असली स्टिच ऑब्जेक्ट सूची में छिपे हैं।',
};
