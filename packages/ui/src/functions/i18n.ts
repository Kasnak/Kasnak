// ui-fixes (owner report 2026-10-26): strings of the panel layout — the function panel, fold-away
// groups, the selection bar, the transform bar and the sewing-order details. English first;
// Turkish below with the same keys (checked by i18n.test.ts).

export const layoutEn = {
  fn: {
    none: 'No function is open.',
    close: 'Close',
    collapse: 'Hide the function panel',
    expandNamed: 'Show “{{name}}”',
    resize: 'Function panel width',
    underPanel: 'The selection is under this panel.',
    moveView: 'Move the view',
  },
  props: {
    collapse: 'Hide the properties panel',
    expand: 'Show the properties panel',
  },
  actions: {
    toggleProps: 'Show / hide the properties panel',
    toggleFn: 'Show / hide the function panel',
  },
  groups: {
    stitch: 'Thread & stitch',
    pullPush: 'Pull & push',
    advanced: 'Advanced',
    effects: 'Effects',
    locks: 'Tie-in & tie-off',
  },
  header: {
    guide: 'Guide: shown, never stitched',
    guideOff: 'Stitch this object (not a guide)',
  },
  bar: {
    label: 'Selection actions',
    linked: 'Linked copy',
    linkedHint: 'Show the linked copies’ settings',
    motif: 'Motif',
    envelope: 'Envelope',
    envelopeHint: 'Bend into a shape: arch, wave, bulge…',
    // ui-fn (arrange/digitize): the simulator's bar at the needle
    needleLabel: 'At the needle in “{{name}}”',
    split: 'Split here',
    pins: 'Pins',
    pinsHint: 'Pin a trim, a stop or a tie-off where the needle is',
  },
  transform: {
    label: 'Position and size',
    x: 'X (centre)',
    y: 'Y (centre)',
    wShort: 'W',
    hShort: 'H',
  },
  seq: {
    details: 'Sewing of the selection',
    none: 'Select objects to set how they are sewn: what comes after them, entry and exit.',
    after: 'After',
    entry: 'In / out',
    pins: 'Machine functions',
    unit: 'Unit',
    chipOpen: 'Sewing details are set for the selection: open the sewing order',
    chip: {
      trim: 'trim',
      travel: 'travel',
      stop: 'stop',
      entry: 'own start / end',
      pins_one: '{{count}} function',
      pins_other: '{{count}} functions',
      unit: 'unit {{n}}',
    },
  },
};

export const layoutTr: typeof layoutEn = {
  fn: {
    none: 'Açık bir işlev yok.',
    close: 'Kapat',
    collapse: 'İşlev panelini gizle',
    expandNamed: '“{{name}}” panelini göster',
    resize: 'İşlev paneli genişliği',
    underPanel: 'Seçim bu panelin altında kalıyor.',
    moveView: 'Görünümü kaydır',
  },
  props: {
    collapse: 'Özellikler panelini gizle',
    expand: 'Özellikler panelini göster',
  },
  actions: {
    toggleProps: 'Özellikler panelini göster / gizle',
    toggleFn: 'İşlev panelini göster / gizle',
  },
  groups: {
    stitch: 'İplik ve dikiş',
    pullPush: 'Çekme ve itme',
    advanced: 'Gelişmiş',
    effects: 'Efektler',
    locks: 'Düğümler',
  },
  header: {
    guide: 'Kılavuz: görünür, hiç dikilmez',
    guideOff: 'Bu nesneyi dik (kılavuz olmasın)',
  },
  bar: {
    label: 'Seçim işlemleri',
    linked: 'Bağlı kopya',
    linkedHint: 'Bağlı kopyaların ayarlarını göster',
    motif: 'Motif',
    envelope: 'Zarf',
    envelopeHint: 'Bir biçime bük: kemer, dalga, şişkinlik…',
    // ui-fn (arrange/digitize): the simulator's bar at the needle
    needleLabel: '“{{name}}” içinde iğnenin olduğu yerde',
    split: 'Burada böl',
    pins: 'Makine işlevi',
    pinsHint: 'İğnenin olduğu yere kesme, durdurma veya düğüm ekle',
  },
  transform: {
    label: 'Konum ve boyut',
    x: 'X (merkez)',
    y: 'Y (merkez)',
    wShort: 'Gen',
    hShort: 'Yük',
  },
  seq: {
    details: 'Seçimin dikilişi',
    none: 'Nasıl dikileceklerini ayarlamak için nesne seçin: sonrasında ne olacağı, giriş ve çıkış.',
    after: 'Sonra',
    entry: 'Giriş / çıkış',
    pins: 'Makine işlevleri',
    unit: 'Birim',
    chipOpen: 'Seçim için dikiş ayrıntıları var: dikiş sırasını aç',
    chip: {
      trim: 'kes',
      travel: 'geçiş',
      stop: 'dur',
      entry: 'kendi başlangıç / bitişi',
      pins_one: '{{count}} işlev',
      pins_other: '{{count}} işlev',
      unit: 'birim {{n}}',
    },
  },
};
