// Hindi (beta, machine-translated) strings of swatches/i18n.ts; same keys as swatchesEn, terms in docs/i18n-glossary.md.
import type { swatchesEn } from '../../swatches/i18n';
import type { Localized } from '../en';

export const swatchesHi: Localized<typeof swatchesEn> = {
  action: 'टेस्ट नमूने…',
  title: 'टेस्ट नमूने',
  intro: 'चुने हुए ऑब्जेक्ट की कॉपियाँ एक ग्रिड में; एक सेटिंग एक मान से दूसरे तक कदम-दर-कदम बदलती है और हर कॉपी पर उसका मान लिखा होता है। इन्हें सिलकर देखें और सबसे अच्छा चुनें।',
  setting: 'सेटिंग',
  params: {
    spacing: 'डेंसिटी (दूरी)',
    stitch_length: 'स्टिच की लंबाई',
    pull_comp: 'पुल कम्पेन्सेशन',
    width: 'चौड़ाई',
    angle: 'कोण',
    lean: 'झुकाव',
  },
  from: 'शुरुआत',
  to: 'अंत',
  steps: 'नमूने',
  labels: 'हर नमूने पर उसका मान लिखें',
  count_one: '{{count}} नमूना बनेगा, हर पंक्ति में {{columns}}।',
  count_other: '{{count}} नमूने बनेंगे, हर पंक्ति में {{columns}}।',
  make: 'बनाएँ',
  selectOne: 'पहले एक ऑब्जेक्ट चुनें।',
  none: 'इस स्टिच टाइप में जाँचने लायक कोई सेटिंग नहीं है।',
  failed: 'नमूने नहीं बन सके: {{message}}',
  cmd: 'टेस्ट नमूने',
};
