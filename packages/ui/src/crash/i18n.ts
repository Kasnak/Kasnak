// MA-15: strings of the crash screen, the "closed unexpectedly" notice and Help › Report a problem.
// English first; Turkish below with the same keys (checked by i18n.test.ts). German, Spanish and
// French are in i18n/<lang>/crash.ts.

export const crashEn = {
  fatal: {
    title: 'Kasnak ran into a problem',
    body: 'Part of the window stopped working. Nothing has been sent anywhere.',
    keptDesktop: 'Your open designs, with their unsaved changes, are kept by Kasnak and come back when you reload.',
    keptWeb: 'Unsaved changes are saved before reloading, and Kasnak offers to restore them.',
    reload: 'Reload',
  },
  notice: {
    text: 'Kasnak closed unexpectedly last time.',
    showLogs: 'Show logs',
  },
  report: {
    action: 'Report a problem…',
    title: 'Report a problem',
    version: 'Version',
    system: 'System',
    include: 'Include the last crash log',
    showLog: 'Show the log',
    noLog: 'There is no crash log.',
    what: 'What happened?',
    whatPlaceholder: 'What were you doing, and what went wrong?',
    copy: 'Copy report',
    showFolder: 'Show logs folder',
    openIssue: 'Open issue page',
    privacy: 'Kasnak sends nothing by itself. “Open issue page” opens GitHub in your browser with the report filled in; you decide whether to post it.',
    public: 'The issue page is public and needs a GitHub account. You can also copy the report and send it by email or message.',
  },
};

export const crashTr: typeof crashEn = {
  fatal: {
    title: 'Kasnak bir sorunla karşılaştı',
    body: 'Pencerenin bir bölümü çalışmayı durdurdu. Hiçbir yere bir şey gönderilmedi.',
    keptDesktop: 'Açık tasarımlarınız, kaydedilmemiş değişiklikleriyle birlikte Kasnak’ta duruyor ve yeniden yüklediğinizde geri gelir.',
    keptWeb: 'Kaydedilmemiş değişiklikler yeniden yüklemeden önce saklanır ve Kasnak bunları geri yüklemeyi önerir.',
    reload: 'Yeniden yükle',
  },
  notice: {
    text: 'Kasnak geçen sefer beklenmedik şekilde kapandı.',
    showLogs: 'Kayıtları göster',
  },
  report: {
    action: 'Sorun bildir…',
    title: 'Sorun bildir',
    version: 'Sürüm',
    system: 'Sistem',
    include: 'Son çökme kaydını ekle',
    showLog: 'Kaydı göster',
    noLog: 'Çökme kaydı yok.',
    what: 'Ne oldu?',
    whatPlaceholder: 'Ne yapıyordunuz, ne ters gitti?',
    copy: 'Raporu kopyala',
    showFolder: 'Kayıt klasörünü göster',
    openIssue: 'Sorun sayfasını aç',
    privacy: 'Kasnak kendiliğinden hiçbir şey göndermez. “Sorun sayfasını aç”, raporu doldurulmuş olarak GitHub’ı tarayıcınızda açar; gönderip göndermemeye siz karar verirsiniz.',
    public: 'Sorun sayfası herkese açıktır ve GitHub hesabı gerektirir. Raporu kopyalayıp e-posta veya mesajla da gönderebilirsiniz.',
  },
};
