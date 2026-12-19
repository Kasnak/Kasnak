// Hindi (beta, machine-translated) strings of machines/i18n.ts; same keys as machineListEn, terms in docs/i18n-glossary.md.
import type { machineListEn } from '../../machines/i18n';
import type { Localized } from '../en';

export const machineListHi: Localized<typeof machineListEn> = {
  search: 'मशीन खोजें',
  searchPlaceholder: 'ब्रांड या मॉडल, जैसे PE800',
  generic: 'कोई भी मशीन, फ़ाइल फ़ॉर्मेट के हिसाब से',
  class: {
    home: 'घरेलू',
    'home-multi': 'घरेलू मल्टी-नीडल',
    commercial: 'कमर्शियल',
    industrial: 'इंडस्ट्रियल',
    other: 'अन्य',
  },
  largest: 'सबसे बड़ा {{size}}',
  heads_one: '{{count}} हेड',
  heads_other: '{{count}} हेड',
  models_one: '{{count}} मॉडल',
  models_other: '{{count}} मॉडल',
  none: '“{{query}}” से मिलती कोई मशीन नहीं।',
  findModel: 'ब्रांड और मॉडल से अपनी मशीन खोजें',
  customHoop: 'अपना हूप…',
  round: 'गोल',
  diameter: 'व्यास',
  editHoop: 'हूप बदलें',
  editHoopNamed: 'हूप {{name}} बदलें',
  saveHoop: 'हूप सहेजें',
  unverified: 'जाँचा नहीं गया',
  hoopIncluded: 'मशीन के साथ आता है',
  hoopOptional: 'अलग से मिलता है',
  hoopLegacy: 'पुराना साइज़ (जाँचा नहीं गया)',
  sewingField: '{{size}} तक सिलता है।',
  turnHoop: 'हूप 90° घुमाएँ',
  preset: 'यहाँ से शुरू करें',
  presetCustom: 'मेरा अपना साइज़',
};
