// Strings of the precise drawing features (smart guides CV-06, pen and point tools IN-04 / IN-17),
// mounted as `draw.*` in i18n/en.ts and tr.ts. English is en-GB.

export const drawEn = {
  snap: {
    anchor: 'anchor',
    centre: 'centre',
    intersection: 'intersection',
    onPath: 'on path',
    align: 'align',
  },
  actions: {
    smartGuides: 'Smart guides',
    pen: 'Pen',
    addPoint: 'Add point',
    deletePoint: 'Delete point',
    convertPoint: 'Convert point',
  },
  flyout: {
    title: 'Pen and point tools',
    open: 'More pen tools (long-press, right click or →)',
  },
  hints: {
    pen: 'Click: corner · right click: curve point (automatic) · drag: smooth curve · Alt+drag: one handle (corner) · Shift = 0/45/90° · click the first point to close · click an end of a selected line to join · Enter to finish',
    addPoint: 'Click an outline to add a point there (the shape stays the same)',
    deletePoint: 'Click a point to remove it (the curve is refitted to keep the shape)',
    convertPoint: 'Click a point: corner ↔ smooth · drag a point: new symmetric handles · drag a handle: move it alone (corner)',
  },
  cmd: {
    join: 'Join lines',
    close: 'Close line',
  },
};

export const drawTr: typeof drawEn = {
  snap: {
    anchor: 'nokta',
    centre: 'merkez',
    intersection: 'kesişim',
    onPath: 'çizgi üzerinde',
    align: 'hizalı',
  },
  actions: {
    smartGuides: 'Akıllı kılavuzlar',
    pen: 'Kalem',
    addPoint: 'Nokta ekle',
    deletePoint: 'Nokta sil',
    convertPoint: 'Noktayı dönüştür',
  },
  flyout: {
    title: 'Kalem ve nokta araçları',
    open: 'Diğer kalem araçları (basılı tutun, sağ tıklayın ya da →)',
  },
  hints: {
    pen: 'Tıklayın: köşe · sağ tıklama: eğri noktası (otomatik) · sürükleyin: yumuşak eğri · Alt+sürükleme: tek tutamaç (köşe) · Shift = 0/45/90° · kapatmak için ilk noktaya tıklayın · birleştirmek için seçili bir çizginin ucuna tıklayın · bitirmek için Enter',
    addPoint: 'Oraya nokta eklemek için bir dış hatta tıklayın (şekil değişmez)',
    deletePoint: 'Kaldırmak için bir noktaya tıklayın (eğri, şekli koruyacak biçimde yeniden oturtulur)',
    convertPoint: 'Noktaya tıklayın: köşe ↔ yumuşak · noktayı sürükleyin: yeni simetrik tutamaçlar · tutamacı sürükleyin: yalnız onu taşır (köşe)',
  },
  cmd: {
    join: 'Çizgileri birleştir',
    close: 'Çizgiyi kapat',
  },
};
