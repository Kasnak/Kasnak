// wave Z (D-66): strings of "Test swatches". English first; Turkish below with the same keys
// (checked by i18n.test.ts).

export const swatchesEn = {
  action: 'Test swatches…',
  title: 'Test swatches',
  intro: 'Copies of the selected object in a grid, one setting stepped from one value to another, each labelled with its value. Sew them out and pick the best.',
  setting: 'Setting',
  params: {
    spacing: 'Density (spacing)',
    stitch_length: 'Stitch length',
    pull_comp: 'Pull compensation',
    width: 'Width',
    angle: 'Angle',
    lean: 'Lean',
  },
  from: 'From',
  to: 'To',
  steps: 'Swatches',
  labels: 'Label each swatch with its value',
  count_one: 'Makes {{count}} swatch, {{columns}} per row.',
  count_other: 'Makes {{count}} swatches, {{columns}} per row.',
  make: 'Make',
  selectOne: 'Select one object first.',
  none: 'This stitch type has no setting to test.',
  failed: 'The swatches could not be made: {{message}}',
  cmd: 'Test swatches',
};

export const swatchesTr: typeof swatchesEn = {
  action: 'Deneme örnekleri…',
  title: 'Deneme örnekleri',
  intro: 'Seçili nesnenin bir ızgaradaki kopyaları; bir ayar bir değerden diğerine adım adım değişir, her örnek değeriyle etiketlenir. Dikin ve en iyisini seçin.',
  setting: 'Ayar',
  params: {
    spacing: 'Sıklık (aralık)',
    stitch_length: 'Dikiş uzunluğu',
    pull_comp: 'Çekme payı',
    width: 'Genişlik',
    angle: 'Açı',
    lean: 'Eğim',
  },
  from: 'Başlangıç',
  to: 'Bitiş',
  steps: 'Örnek sayısı',
  labels: 'Her örneği değeriyle etiketle',
  count_one: '{{count}} örnek yapılır, satırda {{columns}} tane.',
  count_other: '{{count}} örnek yapılır, satırda {{columns}} tane.',
  make: 'Yap',
  selectOne: 'Önce bir nesne seçin.',
  none: 'Bu dikiş türünde denenecek bir ayar yok.',
  failed: 'Örnekler yapılamadı: {{message}}',
  cmd: 'Deneme örnekleri',
};
