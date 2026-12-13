// Strings of "Break into columns" (MA-16), mounted as `columns.*` in i18n/en.ts and tr.ts.

export const columnsEn = {
  actions: { breakIntoColumns: 'Break into columns' },
  done: 'Broken into {{count}} objects; each column can be edited on its own.',
};

export type ColumnsStrings = typeof columnsEn;

export const columnsTr: ColumnsStrings = {
  actions: { breakIntoColumns: 'Sütunlara ayır' },
  done: '{{count}} nesneye ayrıldı; her sütun ayrı düzenlenebilir.',
};
