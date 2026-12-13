// Strings of the shaping builders (shape builder, round corners, transform again, rotation centre),
// mounted as `builders.*` in i18n/en.ts and tr.ts (de / es / fr: i18n/<lang>/builders.ts). The tool
// name itself is `tools.shapeBuilder`. English is en-GB.

export const buildersEn = {
  pivot: 'Rotation centre: drag to move it (it snaps to points and centres) · double-click: back to the middle',
  actions: {
    roundCorners: 'Round corners…',
    transformAgain: 'Transform again',
    resetPivot: 'Rotation centre back to the middle',
  },
  round: {
    title: 'Round corners',
    radius: 'Radius',
    radiusHint: 'Each corner rounds only as far as its sides allow.',
    style: 'Corner style',
    round: 'Round',
    inverted: 'Inverted',
    chamfer: 'Chamfer',
    count_one: '{{count}} sharp corner',
    count_other: '{{count}} sharp corners',
    none: 'Select a shape with sharp corners between straight sides first.',
  },
  hints: {
    shapeBuilder: 'Drag across areas to merge them into one shape · Alt+drag removes them · click an area to make it a shape of its own',
    shapeBuilderSelect: 'Select two or more overlapping closed shapes (click shapes here to add them)',
    shapeBuilderMany: 'Too many shapes for the shape builder: select up to 12',
    select: 'Drag to move (Ctrl on release: leave a copy) · drag the round handle to rotate (Shift = 15°, Alt on release: leave a copy) · click it for the rotation centre, then drag that anywhere · Ctrl+Shift+D: transform again',
    nodes: 'Drag points, handles or the outline · click the outline to add a point (Alt+click: curve) · drag the small handle inside a corner to round it (Shift = 0.5 mm steps) · Delete removes · C corner/curve · arrows nudge · Alt = no snapping · Esc or Enter when done',
  },
  cmd: {
    merge: 'Merge areas',
    remove: 'Remove areas',
    roundCorners: 'Round corners',
    moveCopy: 'Move a copy',
    rotateCopy: 'Rotate a copy',
    again: 'Transform again',
  },
};

export const buildersTr: typeof buildersEn = {
  pivot: 'Döndürme merkezi: taşımak için sürükleyin (noktalara ve merkezlere yapışır) · çift tıklama: ortaya geri',
  actions: {
    roundCorners: 'Köşeleri yuvarla…',
    transformAgain: 'Dönüşümü yinele',
    resetPivot: 'Döndürme merkezini ortaya al',
  },
  round: {
    title: 'Köşeleri yuvarla',
    radius: 'Yarıçap',
    radiusHint: 'Her köşe yalnızca kenarlarının izin verdiği kadar yuvarlanır.',
    style: 'Köşe biçimi',
    round: 'Yuvarlak',
    inverted: 'Ters',
    chamfer: 'Pah',
    count_one: '{{count}} keskin köşe',
    count_other: '{{count}} keskin köşe',
    none: 'Önce düz kenarlar arasında keskin köşesi olan bir şekil seçin.',
  },
  hints: {
    shapeBuilder: 'Alanları tek şekilde birleştirmek için üzerlerinden sürükleyin · Alt+sürükleme onları kaldırır · bir alanı ayrı bir şekil yapmak için tıklayın',
    shapeBuilderSelect: 'Üst üste binen iki veya daha fazla kapalı şekil seçin (eklemek için burada şekillere tıklayın)',
    shapeBuilderMany: 'Şekil oluşturucu için çok fazla şekil: en fazla 12 seçin',
    select: 'Taşımak için sürükleyin (bırakırken Ctrl: kopya bırakır) · döndürmek için yuvarlak tutamacı sürükleyin (Shift = 15°, bırakırken Alt: kopya bırakır) · döndürme merkezi için ona tıklayın, sonra merkezi istediğiniz yere sürükleyin · Ctrl+Shift+D: dönüşümü yinele',
    nodes: 'Noktaları, tutamaçları veya çizgiyi sürükleyin · nokta eklemek için çizgiye tıklayın (Alt+tıklama: eğri) · yuvarlamak için köşenin içindeki küçük tutamacı sürükleyin (Shift = 0,5 mm adım) · Delete siler · C köşe/eğri · ok tuşları kaydırır · Alt = yapışma yok · bitince Esc veya Enter',
  },
  cmd: {
    merge: 'Alanları birleştir',
    remove: 'Alanları kaldır',
    roundCorners: 'Köşeleri yuvarla',
    moveCopy: 'Kopyasını taşı',
    rotateCopy: 'Kopyasını döndür',
    again: 'Dönüşümü yinele',
  },
};
