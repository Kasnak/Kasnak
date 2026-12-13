// Strings of the selection bar's Quick zone (stitch type, thread, edit points, simplify, duplicate,
// More = the command palette for the selection) and its setting, mounted as `quickbar.*` in
// i18n/en.ts and tr.ts. English is en-GB.

export const quickbarEn = {
  zone: 'Quick actions',
  stitch: 'Stitch type: {{type}}',
  mixed: 'Mixed',
  thread: 'Thread: {{name}}',
  threadMixed: 'Different threads',
  editPoints: 'Edit points',
  simplify: 'Simplify the path',
  duplicate: 'Duplicate',
  more: 'More for the selection…',
  scope: {
    chip: 'For the selection',
    clear: 'Show all commands, not only those for the selection',
  },
  settings: {
    title: 'Canvas',
    quick: 'Quick actions above the selection',
    quickHint: 'Stitch type, thread, edit points, simplify, duplicate and More, in the bar above the selection.',
  },
};

export const quickbarTr: typeof quickbarEn = {
  zone: 'Hızlı işlemler',
  stitch: 'Dikiş türü: {{type}}',
  mixed: 'Karışık',
  thread: 'İplik: {{name}}',
  threadMixed: 'Farklı iplikler',
  editPoints: 'Noktaları düzenle',
  simplify: 'Yolu sadeleştir',
  duplicate: 'Çoğalt',
  more: 'Seçim için diğerleri…',
  scope: {
    chip: 'Seçim için',
    clear: 'Yalnız seçim için olanları değil, bütün komutları göster',
  },
  settings: {
    title: 'Tuval',
    quick: 'Seçimin üstünde hızlı işlemler',
    quickHint: 'Seçimin üstündeki çubukta dikiş türü, iplik, noktaları düzenle, sadeleştir, çoğalt ve Diğerleri.',
  },
};
