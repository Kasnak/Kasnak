// Strings of the beginner lessons (D-119), mounted as `lessons.*` by addLessonStrings() for English and
// Turkish; every other language falls back to English until it gets its own (D-116 translations).
// `<b>` marks a real button's name; `{{…}}` names come from the app's own labels (lessons.ts `names`).
// English is en-GB (colour, centre).

import type { i18n as I18n } from 'i18next';

export const lessonsEn = {
  menu: 'Lessons for beginners',
  emptyLink: 'New to embroidery? Short lessons',
  card: {
    title: 'Lessons',
    intro: 'Short lessons for your first designs. You do every step yourself, in the real app.',
    offerTitle: 'New to machine embroidery?',
    offerIntro: 'Four short lessons take you from an empty hoop to a file for your machine. Each takes 1 to 3 minutes, and you can stop at any time.',
    start: 'Start',
    again: 'Again',
    minutes: '{{n}} min',
    done: 'Done',
    desktopOnly: 'In the desktop app',
    getDesktop: 'Get the desktop app (free)',
    notNow: 'Not now',
    close: 'Close lessons',
    pause: 'Pause the lesson',
    resume: 'Resume',
    paused: 'Lesson paused',
    skip: 'Skip step',
    restart: 'Start over',
    all: 'All lessons',
    next: 'Next lesson',
    stepOf: 'Step {{n}} of {{total}}',
    finished: 'Well done!',
    lost: 'Can’t see it? Make the window wider, or show the panel on the right.',
    lostSelect: 'Can’t see it? Click your design on the canvas to select it, or open its section in the panel on the right.',
    lostOrder: 'Can’t see it? Open {{order}} at the bottom of the window.',
  },
  first: {
    title: 'Your first design',
    summary: 'Add text, choose a font and size, watch it sew and save it for your machine.',
    finish: 'Your first design is ready. Copy the file to a USB stick or to your machine to sew it.',
    steps: {
      text: { title: 'Add some text', body: 'Click <b>{{addText}}</b> on the empty hoop, or pick the <b>{{tool}}</b> tool on the left and click in the hoop.' },
      type: { title: 'Write your own words', body: 'Type a name or a word in the <b>{{box}}</b> box on the right. Press Ctrl+Enter or click outside the box to use it.' },
      font: { title: 'Choose a font', body: 'Open <b>{{font}}</b> and pick one you like. Point at a font to try it on your design.' },
      size: { title: 'Set the size', body: '<b>{{height}}</b> sets how tall the letters are. 10 mm is small; a name on a T-shirt is often 20 to 30 mm. Kasnak tells you when a font is too small for its size.' },
      sew: { title: 'Watch it sew', body: 'Click <b>{{sew}}</b> at the top. The needle sews your design stitch by stitch, in the order your machine will.' },
      export: { title: 'Save it for your machine', body: 'Click <b>{{export}}</b>. The format your machine reads is ticked already: click the blue button in the window and keep the file.' },
    },
  },
  shapes: {
    title: 'Shapes and fills',
    summary: 'Draw a shape, try fill and satin, turn the stitch angle and change the colour.',
    finish: 'You made a filled shape with a satin border. Try other shapes, or watch it sew.',
    steps: {
      tool: { title: 'Pick a shape', body: 'Choose <b>{{ellipse}}</b>, or any other shape, in the tools on the left.' },
      draw: { title: 'Draw it', body: 'Drag inside the hoop to draw the shape.' },
      satin: { title: 'Try satin', body: 'Under <b>{{type}}</b>, click <b>{{satin}}</b>. Satin stitches go from edge to edge, smooth and shiny. They suit narrow shapes and borders; on a wide shape they get long and loose.' },
      fill: { title: 'Back to fill', body: 'Now click <b>{{fill}}</b>. A fill covers large areas with rows of short stitches.' },
      angle: { title: 'Turn the stitches', body: 'Under <b>{{angle}}</b>, click 90°, or drag the round handle on the canvas. Rows at another angle catch the light differently.' },
      color: { title: 'Pick a colour', body: 'Click a colour under <b>{{thread}}</b>. Each colour is one thread on your machine.' },
      border: { title: 'Add a satin border', body: 'Click <b>{{border}}</b>. Kasnak sews a satin edge right after the fill: the classic patch look.' },
    },
  },
  picture: {
    title: 'From a picture',
    summary: 'Put a picture in, let Kasnak turn it into embroidery, then clean it up.',
    finish: 'Your picture is embroidery now. Small fixes by hand are normal: every digitizer makes them.',
    steps: {
      open: { title: 'Open Image to embroidery', body: 'Click <b>{{image}}</b> on the empty hoop, or the picture button in the tools on the left.' },
      pick: { title: 'Choose a picture', body: 'Click the box to choose a picture. A logo or a drawing with a few flat colours works best.' },
      make: { title: 'Make it embroidery', body: 'Check that the size fits your hoop and keep the colours few. Then click <b>{{make}}</b>.' },
      clean: { title: 'Clean it up', body: 'In <b>{{order}}</b> at the bottom, click a tiny piece you don’t need and press Delete, or pick a piece and change its stitch type.' },
      sew: { title: 'Watch it sew', body: 'Click <b>{{sew}}</b> to check the result before you sew it.' },
    },
  },
  fabric: {
    title: 'Getting it on fabric',
    summary: 'Hoop and machine, fabric, sewing order, the final look and the machine file.',
    finish: 'Hoop the fabric with stabiliser behind it, put the file on your machine and sew in the order shown.',
    steps: {
      design: { title: 'Start with a design', body: 'This lesson needs something in the hoop. Click <b>{{templates}}</b> on the empty hoop, or do one of the first two lessons.' },
      machine: { title: 'Machine and hoop', body: 'Click <b>{{machine}}</b> at the top. Check your machine and choose the hoop you will use: the design must fit inside it.' },
      fabric: { title: 'Fabric', body: 'Click <b>{{fabric}}</b> and choose what you will sew on. Kasnak sets the density, underlay and pull compensation for it: a stretchy T-shirt needs more support than denim.' },
      order: { title: 'Sewing order', body: '<b>{{order}}</b> at the bottom shows what is sewn first. Drag a card to change the order, or click <b>{{auto}}</b> for fewer colour changes.' },
      look: { title: 'The final look', body: 'Click <b>{{look}}</b> to see the finished embroidery on fabric. Close it when you have seen it.' },
      save: { title: 'Save the machine file', body: 'Click <b>{{export}}</b> and keep the file for your machine.' },
    },
  },
};

export const lessonsTr: typeof lessonsEn = {
  menu: 'Yeni başlayanlar için dersler',
  emptyLink: 'Nakışta yeni misiniz? Kısa dersler',
  card: {
    title: 'Dersler',
    intro: 'İlk tasarımlarınız için kısa dersler. Her adımı gerçek uygulamada kendiniz yaparsınız.',
    offerTitle: 'Makine nakışında yeni misiniz?',
    offerIntro: 'Dört kısa ders sizi boş bir kasnaktan makinenize hazır bir dosyaya götürür. Her biri 1-3 dakika sürer, istediğiniz an bırakabilirsiniz.',
    start: 'Başla',
    again: 'Tekrar',
    minutes: '{{n}} dk',
    done: 'Tamamlandı',
    desktopOnly: 'Masaüstü uygulamasında',
    getDesktop: 'Masaüstü uygulamasını edinin (ücretsiz)',
    notNow: 'Şimdi değil',
    close: 'Dersleri kapat',
    pause: 'Dersi duraklat',
    resume: 'Devam et',
    paused: 'Ders duraklatıldı',
    skip: 'Adımı atla',
    restart: 'Baştan başla',
    all: 'Tüm dersler',
    next: 'Sonraki ders',
    stepOf: 'Adım {{n}} / {{total}}',
    finished: 'Tebrikler!',
    lost: 'Göremiyor musunuz? Pencereyi genişletin ya da sağdaki paneli gösterin.',
    lostSelect: 'Göremiyor musunuz? Tuvalde tasarımınıza tıklayıp seçin ya da sağdaki panelde bölümünü açın.',
    lostOrder: 'Göremiyor musunuz? Pencerenin altındaki {{order}} şeridini açın.',
  },
  first: {
    title: 'İlk tasarımınız',
    summary: 'Yazı ekleyin, yazı tipini ve boyutu seçin, dikilişini izleyin ve makineniz için kaydedin.',
    finish: 'İlk tasarımınız hazır. Dikmek için dosyayı bir USB belleğe ya da makinenize kopyalayın.',
    steps: {
      text: { title: 'Yazı ekleyin', body: 'Boş kasnaktaki <b>{{addText}}</b> düğmesine tıklayın ya da soldaki araçlardan <b>{{tool}}</b> aracını seçip kasnağa tıklayın.' },
      type: { title: 'Kendi yazınızı yazın', body: 'Sağdaki <b>{{box}}</b> kutusuna bir isim ya da kelime yazın. Uygulamak için Ctrl+Enter’a basın ya da kutunun dışına tıklayın.' },
      font: { title: 'Yazı tipi seçin', body: '<b>{{font}}</b> listesini açıp beğendiğinizi seçin. Bir yazı tipinin üzerine gelince tasarımınızda denenir.' },
      size: { title: 'Boyutu ayarlayın', body: '<b>{{height}}</b> harflerin boyunu belirler. 10 mm küçüktür; tişört üzerindeki bir isim çoğunlukla 20-30 mm olur. Yazı tipi bu boy için fazla küçükse Kasnak uyarır.' },
      sew: { title: 'Dikilişini izleyin', body: 'Üstteki <b>{{sew}}</b> düğmesine tıklayın. İğne tasarımınızı makinenizin dikeceği sırayla, dikiş dikiş işler.' },
      export: { title: 'Makineniz için kaydedin', body: '<b>{{export}}</b> düğmesine tıklayın. Makinenizin okuduğu biçim zaten işaretli: penceredeki mavi düğmeye tıklayıp dosyayı saklayın.' },
    },
  },
  shapes: {
    title: 'Şekiller ve dolgular',
    summary: 'Bir şekil çizin, dolgu ile saten dikişi deneyin, dikiş açısını ve rengi değiştirin.',
    finish: 'Saten bordürlü, dolgulu bir şekil yaptınız. Başka şekiller deneyin ya da dikilişini izleyin.',
    steps: {
      tool: { title: 'Bir şekil seçin', body: 'Soldaki araçlardan <b>{{ellipse}}</b> aracını ya da başka bir şekli seçin.' },
      draw: { title: 'Çizin', body: 'Şekli çizmek için kasnağın içinde sürükleyin.' },
      satin: { title: 'Saten dikişi deneyin', body: '<b>{{type}}</b> altında <b>{{satin}}</b> seçeneğine tıklayın. Saten dikişler kenardan kenara gider; düz ve parlaktır. Dar şekillere ve bordürlere yakışır, geniş bir şekilde uzar ve gevşer.' },
      fill: { title: 'Dolguya dönün', body: 'Şimdi <b>{{fill}}</b> seçeneğine tıklayın. Dolgu, geniş alanları kısa dikiş sıralarıyla kaplar.' },
      angle: { title: 'Dikişleri çevirin', body: '<b>{{angle}}</b> altında 90°’ye tıklayın ya da tuvaldeki yuvarlak tutamacı sürükleyin. Başka açıdaki sıralar ışığı farklı yansıtır.' },
      color: { title: 'Bir renk seçin', body: '<b>{{thread}}</b> altında bir renge tıklayın. Her renk makinenizde bir iplik demektir.' },
      border: { title: 'Saten bordür ekleyin', body: '<b>{{border}}</b> düğmesine tıklayın. Kasnak dolgunun hemen ardından saten bir kenar diker: klasik arma görünümü.' },
    },
  },
  picture: {
    title: 'Resimden nakışa',
    summary: 'Bir resim koyun, Kasnak onu nakışa dönüştürsün, sonra temizleyin.',
    finish: 'Resminiz artık bir nakış. Elle küçük düzeltmeler normaldir: her nakış tasarımcısı yapar.',
    steps: {
      open: { title: 'Resimden nakışa açın', body: 'Boş kasnaktaki <b>{{image}}</b> düğmesine ya da soldaki araçlardaki resim düğmesine tıklayın.' },
      pick: { title: 'Bir resim seçin', body: 'Resim seçmek için kutuya tıklayın. Az sayıda düz rengi olan bir logo ya da çizim en iyi sonucu verir.' },
      make: { title: 'Nakışa dönüştürün', body: 'Boyutun kasnağınıza sığdığına bakın, renk sayısını az tutun. Sonra <b>{{make}}</b> düğmesine tıklayın.' },
      clean: { title: 'Temizleyin', body: 'Alttaki <b>{{order}}</b> şeridinde gerekmeyen küçük bir parçaya tıklayıp Delete’e basın ya da bir parçayı seçip dikiş türünü değiştirin.' },
      sew: { title: 'Dikilişini izleyin', body: 'Dikmeden önce sonucu görmek için <b>{{sew}}</b> düğmesine tıklayın.' },
    },
  },
  fabric: {
    title: 'Kumaşa hazırlık',
    summary: 'Makine ve kasnak, kumaş, dikiş sırası, son hali ve makine dosyası.',
    finish: 'Kumaşı arkasına tela koyarak kasnağa gerin, dosyayı makinenize aktarın ve gösterilen sırayla dikin.',
    steps: {
      design: { title: 'Bir tasarımla başlayın', body: 'Bu ders için kasnakta bir şey olmalı. Boş kasnaktaki <b>{{templates}}</b> bağlantısına tıklayın ya da ilk iki dersten birini yapın.' },
      machine: { title: 'Makine ve kasnak', body: 'Üstteki <b>{{machine}}</b> düğmesine tıklayın. Makinenizi kontrol edin ve kullanacağınız kasnağı seçin: tasarım kasnağa sığmalı.' },
      fabric: { title: 'Kumaş', body: '<b>{{fabric}}</b> düğmesine tıklayıp üzerine dikeceğiniz kumaşı seçin. Kasnak sıklığı, alt dikişi ve çekme telafisini ona göre ayarlar: esnek bir tişört kottan daha çok destek ister.' },
      order: { title: 'Dikiş sırası', body: 'Alttaki <b>{{order}}</b> şeridi önce neyin dikileceğini gösterir. Sırayı değiştirmek için bir kartı sürükleyin ya da daha az renk değişimi için <b>{{auto}}</b> düğmesine tıklayın.' },
      look: { title: 'Son hali', body: 'Bitmiş nakışı kumaşın üzerinde görmek için <b>{{look}}</b> düğmesine tıklayın. Baktıktan sonra kapatın.' },
      save: { title: 'Makine dosyasını kaydedin', body: '<b>{{export}}</b> düğmesine tıklayıp dosyayı makineniz için saklayın.' },
    },
  },
};

/** Languages the lessons are written in; every other language shows them in English. */
export const LESSON_LANGUAGES = ['en', 'tr'];

/**
 * How the card is marked while the lessons fall back to English: left to right and `lang="en"`, so
 * English sentences keep their order and punctuation inside a right-to-left interface (Arabic,
 * Hebrew). Nothing for a language the lessons are written in.
 */
export function lessonTextAttrs(language: string): { dir?: 'ltr'; lang?: string } {
  return LESSON_LANGUAGES.includes(language.split('-')[0]) ? {} : { dir: 'ltr', lang: 'en' };
}

/** Mounts the lesson strings; call right after the i18n instance is made (before the first render). */
export function addLessonStrings(i18n: I18n): void {
  i18n.addResourceBundle('en', 'translation', { lessons: lessonsEn }, true, true);
  i18n.addResourceBundle('tr', 'translation', { lessons: lessonsTr }, true, true);
}
