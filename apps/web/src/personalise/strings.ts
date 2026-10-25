// Texts of the personalisation mode (LT-23), English and Turkish. The language follows the
// editor's choice (host setting `ui.language`), else the browser.

export type Lang = 'en' | 'tr';

const en = {
  title: 'Personalise',
  subtitle: 'Names on a ready design',
  open: 'Open design…',
  openHint: 'Open a Kasnak design (.kas) that has name fields, or drop it here.',
  templates: 'My templates',
  noTemplates: 'Designs you save as templates in the editor appear here.',
  editor: 'Open the full editor',
  loading: 'Reading the design…',
  fields: 'Name fields',
  noFields: 'This design has no name fields yet.',
  makeFields: 'Use its texts as name fields',
  noTexts: 'This design has no text. Add a text in the editor and mark it as a name field.',
  names: 'Names',
  addRow: 'Add a name',
  remove: 'Remove',
  paste: 'Paste names',
  pastePlaceholder: 'One name per line. Several fields: separate them with a tab, ; or , (a first line with the field names maps the columns).',
  pasteAdd: 'Add to the list',
  importCsv: 'Import CSV…',
  added: '{n} names added',
  stitches: 'Stitches',
  time: 'Time',
  total: 'Total',
  preview: 'Preview',
  previewOf: 'Name {n} of {count}',
  template: 'Template text',
  tooLarge: 'Too large for Kasnak Web',
  failed: 'Cannot be sewn',
  export: 'Export',
  format: 'Machine format',
  perName: 'One file per name',
  combined: 'One file, stop between names',
  download: 'Download',
  exporting: 'Exporting…',
  exported: '{n} files saved',
  exportedOne: '{name} saved',
  emptyList: 'Type a name or paste a list to start.',
  error: 'Something went wrong: {message}',
  language: 'Türkçe',
  handoverMissing: 'The design from the editor is no longer here (the page was reloaded?). Choose Personalise names… in the editor again, or open the design.',
};

const tr: typeof en = {
  title: 'Kişiselleştir',
  subtitle: 'Hazır tasarıma isim',
  open: 'Tasarım aç…',
  openHint: 'İsim alanları olan bir Kasnak tasarımı (.kas) açın ya da buraya bırakın.',
  templates: 'Şablonlarım',
  noTemplates: 'Düzenleyicide şablon olarak kaydettiğiniz tasarımlar burada görünür.',
  editor: 'Tam düzenleyiciyi aç',
  loading: 'Tasarım okunuyor…',
  fields: 'İsim alanları',
  noFields: 'Bu tasarımda henüz isim alanı yok.',
  makeFields: 'Yazılarını isim alanı yap',
  noTexts: 'Bu tasarımda yazı yok. Düzenleyicide bir yazı ekleyip isim alanı yapın.',
  names: 'İsimler',
  addRow: 'İsim ekle',
  remove: 'Sil',
  paste: 'İsimleri yapıştır',
  pastePlaceholder: 'Her satıra bir isim. Birden çok alan: sekme, ; ya da , ile ayırın (alan adlarını içeren ilk satır sütunları eşler).',
  pasteAdd: 'Listeye ekle',
  importCsv: 'CSV içe aktar…',
  added: '{n} isim eklendi',
  stitches: 'Dikiş',
  time: 'Süre',
  total: 'Toplam',
  preview: 'Önizleme',
  previewOf: 'İsim {n} / {count}',
  template: 'Şablon yazısı',
  tooLarge: 'Kasnak Web için çok büyük',
  failed: 'Dikilemiyor',
  export: 'Dışa aktar',
  format: 'Makine biçimi',
  perName: 'Her isim ayrı dosya',
  combined: 'Tek dosya, isimler arası durdur',
  download: 'İndir',
  exporting: 'Dışa aktarılıyor…',
  exported: '{n} dosya kaydedildi',
  exportedOne: '{name} kaydedildi',
  emptyList: 'Başlamak için bir isim yazın ya da liste yapıştırın.',
  error: 'Bir sorun oluştu: {message}',
  language: 'English',
  handoverMissing: 'Düzenleyiciden gelen tasarım artık burada değil (sayfa yenilendi mi?). Düzenleyicide yeniden İsimleri kişiselleştir… seçin ya da tasarımı açın.',
};

export type Strings = typeof en;
export type StringKey = keyof Strings;

export const STRINGS: Record<Lang, Strings> = { en, tr };

/** The text of `key` in `lang` with `{name}` arguments filled in. */
export function t(lang: Lang, key: StringKey, args: Record<string, string | number> = {}): string {
  return STRINGS[lang][key].replace(/\{(\w+)\}/g, (_, k: string) => (k in args ? String(args[k]) : `{${k}}`));
}

/** The language for a stored choice ('en', 'tr', 'system', null) and the browser languages. */
export function pickLanguage(stored: unknown, browser: readonly string[]): Lang {
  if (stored === 'tr' || stored === 'en') return stored;
  return browser.some((l) => l.toLowerCase().startsWith('tr')) ? 'tr' : 'en';
}
