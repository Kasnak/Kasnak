// Ukrainian (beta, machine-translated) strings of simplify/i18n.ts; same keys as simplifyEn, terms in docs/i18n-glossary.md.
import type { simplifyEn } from '../../simplify/i18n';
import type { Localized } from '../en';

export const simplifyUk: Localized<typeof simplifyEn> = {
  action: 'Пришвидшити вишивання…',
  title: 'Швидше вишивання',
  intro: 'Менше ниток, без дрібних деталей, менше обрізань. Підсумки показують, що зміниться, ще до застосування.',
  threads: 'Об’єднати нитки',
  threadsHint: 'Найсхожіші нитки об’єднуються, доки їх не залишиться стільки.',
  threadsLeft: 'Залишиться ниток',
  details: 'Видалити дрібні деталі',
  detailsHint: 'Фігури, менші за це значення в обох напрямках, буде пропущено.',
  detailsSize: 'Менші за',
  connect: 'Прошивати проміжки',
  connectHint: 'Проміжки однієї нитки до такої довжини прошиваються, а не обрізаються.',
  connectSize: 'Проміжки до',
  group: 'Вишивати кожну нитку за один раз',
  groupHint: 'Вишиває все однією ниткою разом; те, що лежить зверху, залишається зверху.',
  unite: 'Об’єднати дотичні фігури однієї нитки',
  uniteNone: 'Ні',
  uniteSame: 'Той самий стібок',
  uniteAll: 'Усі',
  totals: 'До → після',
  rows: {
    threads: 'Нитки',
    colorChanges: 'Зміни кольору',
    trims: 'Обрізання',
    stitches: 'Стібки',
    time: 'Час вишивання',
  },
  working: 'Підрахунок підсумків…',
  nothing: 'З цими налаштуваннями нічого не зміниться.',
  failed: 'Не вдалося підрахувати підсумки: {{message}}',
  apply: 'Застосувати',
  cmd: 'Пришвидшення вишивання',
};
