// Hindi (beta, machine-translated) strings of functions/i18n.ts; same keys as layoutEn, terms in docs/i18n-glossary.md.
import type { layoutEn } from '../../functions/i18n';
import type { Localized } from '../en';

export const layoutHi: Localized<typeof layoutEn> = {
  fn: {
    none: 'कोई फ़ंक्शन खुला नहीं है।',
    close: 'बंद करें',
    collapse: 'फ़ंक्शन पैनल छिपाएँ',
    expandNamed: '“{{name}}” दिखाएँ',
    resize: 'फ़ंक्शन पैनल की चौड़ाई',
    underPanel: 'चुना हुआ हिस्सा इस पैनल के नीचे है।',
    moveView: 'व्यू खिसकाएँ',
  },
  props: {
    collapse: 'प्रॉपर्टी पैनल छिपाएँ',
    expand: 'प्रॉपर्टी पैनल दिखाएँ',
  },
  actions: {
    toggleProps: 'प्रॉपर्टी पैनल दिखाएँ / छिपाएँ',
    toggleFn: 'फ़ंक्शन पैनल दिखाएँ / छिपाएँ',
  },
  groups: {
    stitch: 'धागा और स्टिच',
    pullPush: 'पुल और पुश',
    advanced: 'एडवांस्ड',
    effects: 'इफ़ेक्ट',
    locks: 'शुरुआत और अंत के लॉक',
  },
  header: {
    guide: 'गाइड: दिखता है, कभी सिला नहीं जाता',
    guideOff: 'यह ऑब्जेक्ट सिलें (गाइड नहीं)',
  },
  bar: {
    label: 'चुने हुए पर काम',
    linked: 'लिंक की गई कॉपी',
    linkedHint: 'लिंक की गई कॉपियों की सेटिंग दिखाएँ',
    motif: 'मोटिफ़',
    envelope: 'एनवेलप',
    envelopeHint: 'किसी आकार में मोड़ें: आर्च, लहर, उभार…',
    needleLabel: '“{{name}}” में सुई पर',
    split: 'यहाँ बाँटें',
    pins: 'पिन',
    pinsHint: 'जहाँ सुई है वहाँ ट्रिम, स्टॉप या अंत का लॉक लगाएँ',
  },
  transform: {
    label: 'जगह और साइज़',
    x: 'X (केंद्र)',
    y: 'Y (केंद्र)',
    wShort: 'चौ',
    hShort: 'ऊँ',
  },
  seq: {
    details: 'चुने हुए की सिलाई',
    none: 'ऑब्जेक्ट चुनें और तय करें कि वे कैसे सिले जाएँ: उनके बाद क्या आए, प्रवेश और निकास।',
    after: 'बाद में',
    entry: 'प्रवेश / निकास',
    pins: 'मशीन फ़ंक्शन',
    unit: 'यूनिट',
    chipOpen: 'चुने हुए के लिए सिलाई की सेटिंग तय है: सिलाई क्रम खोलें',
    chip: {
      trim: 'ट्रिम',
      travel: 'ट्रैवल',
      stop: 'स्टॉप',
      entry: 'अपनी शुरुआत / अंत',
      pins_one: '{{count}} फ़ंक्शन',
      pins_other: '{{count}} फ़ंक्शन',
      unit: 'यूनिट {{n}}',
    },
  },
};
