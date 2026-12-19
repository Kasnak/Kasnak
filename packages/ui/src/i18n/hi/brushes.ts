// Hindi (beta, machine-translated) strings of brushes/i18n.ts; same keys as brushesEn, terms in docs/i18n-glossary.md.
import type { brushesEn, brushHintsEn, brushToolsEn } from '../../brushes/i18n';
import type { Localized } from '../en';

export const brushToolsHi: Localized<typeof brushToolsEn> = {
  fillBrush: 'फ़िल ब्रश',
  smoothBrush: 'स्मूद ब्रश',
  pathEraser: 'लाइन रबर',
  joinBrush: 'जोड़ ब्रश',
};

export const brushHintsHi: Localized<typeof brushHintsEn> = {
  fillBrush: 'चालू धागे में फ़िल पेंट करें · जहाँ यह उसी धागे के फ़िल को छूता है, दोनों एक आकृति बन जाते हैं · Alt+खींचें: उन फ़िल से मिटाएँ · [ / ] से साइज़ बदलें',
  smoothBrush: 'चुनी गई लाइन या रूपरेखा के साथ खींचें, उस हिस्से का टेढ़ापन निकल जाएगा · नुकीले कोने वैसे ही रहते हैं · कुछ नहीं चुना: ब्रश के नीचे की लाइनें · [ / ] से साइज़ बदलें',
  pathEraser: 'चुनी गई लाइन के आर-पार खींचें, वह हिस्सा कट जाएगा (खुले सिरे बचे रहते हैं) · फ़िल पर यह एक खाँचा काटता है · कुछ नहीं चुना: ब्रश के नीचे जो है · [ / ] से साइज़ बदलें',
  joinBrush: 'चुनी गई लाइनों के एक खुले सिरे से दूसरे तक ब्रश चलाएँ, वे जुड़ जाएँगी · एक लाइन के एक सिरे से उसके दूसरे सिरे तक: लाइन बंद हो जाती है · [ / ] से साइज़ बदलें',
};

export const brushesHi: Localized<typeof brushesEn> = {
  size: 'साइज़',
  sizeHint: 'ब्रश का व्यास। [ और ] इसे छोटा या बड़ा करते हैं।',
  strength: 'ताकत',
  strengthHint: 'कितना टेढ़ापन निकाला जाए: ज़्यादा मान बड़े उभार भी समतल करते हैं।',
  name: 'पेंट किया फ़िल',
  nothing: 'ब्रश के नीचे बदलने को कुछ नहीं है। पहले कोई लाइन या रूपरेखा चुनें, या किसी पर ब्रश चलाएँ।',
  noEnds: 'किसी लाइन के एक खुले सिरे से दूसरे तक ब्रश चलाएँ।',
  noSmoother: 'इस ताकत पर यह हिस्सा जितना हो सकता है उतना समतल है। बड़े उभार समतल करने के लिए ताकत बढ़ाएँ।',
  cmd: {
    paint: 'फ़िल ब्रश',
    erase: 'फ़िल ब्रश से मिटाएँ',
    smooth: 'स्मूद ब्रश',
    cut: 'लाइन रबर',
  },
};
