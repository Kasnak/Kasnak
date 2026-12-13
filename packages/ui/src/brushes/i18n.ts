// Strings of the brushes (fill brush, smooth brush, path eraser, join brush). The tool names and
// status-bar hints join `tools.*` / `hints.*` (the tool bar and F1 help look there); the rest is
// mounted as `brushes.*`. English is en-GB; German, Spanish and French live in i18n/{de,es,fr}/brushes.ts.

export const brushToolsEn = {
  fillBrush: 'Fill brush',
  smoothBrush: 'Smooth brush',
  pathEraser: 'Path eraser',
  joinBrush: 'Join brush',
};

export const brushHintsEn = {
  fillBrush: 'Paint a fill in the active thread · where it touches a fill of the same thread, both become one shape · Alt+drag: erase from those fills · [ / ] change the size',
  smoothBrush: 'Drag along a selected line or outline to take the wobble out of that part · sharp corners stay · nothing selected: the lines under the brush · [ / ] change the size',
  pathEraser: 'Drag across a selected line to cut that part away (open ends stay) · on a fill it cuts a notch · nothing selected: what is under the brush · [ / ] change the size',
  joinBrush: 'Brush from one open end of the selected lines to another to join them · from one end of a line to its other end to close it · [ / ] change the size',
};

export const brushesEn = {
  size: 'Size',
  sizeHint: 'Brush diameter. [ and ] make it smaller or larger.',
  strength: 'Strength',
  strengthHint: 'How much wobble is taken out: higher values smooth bigger bumps.',
  name: 'Painted fill',
  nothing: 'Nothing under the brush to change. Select a line or outline first, or brush across one.',
  noEnds: 'Brush from one open end of a line to another.',
  noSmoother: 'This part is as smooth as this strength makes it. Raise the strength to smooth bigger bumps.',
  cmd: {
    paint: 'Fill brush',
    erase: 'Erase with the fill brush',
    smooth: 'Smooth brush',
    cut: 'Path eraser',
  },
};

export const brushToolsTr: typeof brushToolsEn = {
  fillBrush: 'Dolgu fırçası',
  smoothBrush: 'Yumuşatma fırçası',
  pathEraser: 'Çizgi silgisi',
  joinBrush: 'Birleştirme fırçası',
};

export const brushHintsTr: typeof brushHintsEn = {
  fillBrush: 'Etkin iplikle dolgu boyayın · aynı ipliğin bir dolgusuna değdiği yerde ikisi tek şekil olur · Alt+sürükleme: o dolgulardan siler · [ / ] boyutu değiştirir',
  smoothBrush: 'Seçili bir çizgi ya da dış hat boyunca sürükleyin: o kısmın titrekliği gider · keskin köşeler kalır · seçim yoksa: fırçanın altındaki çizgiler · [ / ] boyutu değiştirir',
  pathEraser: 'Seçili bir çizginin üzerinden sürükleyin: o kısım kesilip atılır (açık uçlar kalır) · dolguda bir çentik açar · seçim yoksa: fırçanın altındakiler · [ / ] boyutu değiştirir',
  joinBrush: 'Seçili çizgilerin bir açık ucundan diğerine fırçalayın: birleşirler · bir çizginin bir ucundan öbür ucuna: kapanır · [ / ] boyutu değiştirir',
};

export const brushesTr: typeof brushesEn = {
  size: 'Boyut',
  sizeHint: 'Fırça çapı. [ ve ] küçültür ya da büyütür.',
  strength: 'Güç',
  strengthHint: 'Ne kadar titreklik giderilir: yüksek değerler daha büyük tümsekleri yumuşatır.',
  name: 'Boyanmış dolgu',
  nothing: 'Fırçanın altında değişecek bir şey yok. Önce bir çizgi ya da dış hat seçin veya birinin üzerinden fırçalayın.',
  noEnds: 'Bir çizginin açık ucundan diğerine fırçalayın.',
  noSmoother: 'Bu kısım bu güçle olabildiğince yumuşak. Daha büyük tümsekler için gücü artırın.',
  cmd: {
    paint: 'Dolgu fırçası',
    erase: 'Dolgu fırçasıyla sil',
    smooth: 'Yumuşatma fırçası',
    cut: 'Çizgi silgisi',
  },
};
