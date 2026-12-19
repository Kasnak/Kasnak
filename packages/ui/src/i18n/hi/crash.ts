// Hindi (beta, machine-translated) strings of crash/i18n.ts; same keys as crashEn, terms in docs/i18n-glossary.md.
import type { crashEn } from '../../crash/i18n';
import type { Localized } from '../en';

export const crashHi: Localized<typeof crashEn> = {
  fatal: {
    title: 'Kasnak में एक समस्या आ गई',
    body: 'विंडो के एक हिस्से ने काम करना बंद कर दिया। कहीं कुछ नहीं भेजा गया है।',
    keptDesktop: 'आपके खुले डिज़ाइन, बिना सहेजे बदलावों के साथ, Kasnak ने रख लिए हैं और रीलोड करने पर वापस आ जाएँगे।',
    keptWeb: 'रीलोड से पहले बिना सहेजे बदलाव सहेज लिए जाते हैं, और Kasnak उन्हें वापस लाने का विकल्प देता है।',
    reload: 'रीलोड करें',
  },
  notice: {
    text: 'पिछली बार Kasnak अचानक बंद हो गया था।',
    showLogs: 'लॉग दिखाएँ',
  },
  report: {
    action: 'समस्या बताएँ…',
    title: 'समस्या बताएँ',
    version: 'वर्ज़न',
    system: 'सिस्टम',
    include: 'पिछला क्रैश लॉग साथ में भेजें',
    showLog: 'लॉग दिखाएँ',
    noLog: 'कोई क्रैश लॉग नहीं है।',
    what: 'क्या हुआ?',
    whatPlaceholder: 'आप क्या कर रहे थे, और क्या गड़बड़ हुई?',
    copy: 'रिपोर्ट कॉपी करें',
    showFolder: 'लॉग फ़ोल्डर दिखाएँ',
    openIssue: 'इश्यू पेज खोलें',
    privacy: 'Kasnak अपने आप कुछ नहीं भेजता। “इश्यू पेज खोलें” आपके ब्राउज़र में GitHub खोलता है, जिसमें रिपोर्ट भरी होती है; उसे पोस्ट करना है या नहीं, यह आप तय करते हैं।',
    public: 'इश्यू पेज सार्वजनिक है और इसके लिए GitHub खाता चाहिए। आप रिपोर्ट कॉपी करके ईमेल या मैसेज से भी भेज सकते हैं।',
  },
};
