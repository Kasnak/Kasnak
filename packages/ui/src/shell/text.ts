// Text matching for searches (quick strip picker, shortcut editor): lower case, Turkish-aware,
// without diacritics ("Şekil" matches "sekil", "İ"/"ı" match "i").

export function normText(s: string): string {
  return s
    .toLocaleLowerCase('tr')
    .replace(/ı/g, 'i')
    .normalize('NFD')
    .replace(/[̀-ͯ]/g, '');
}
