# Translation glossary (beta languages)

Kasnak's German, Spanish and French interface texts (D-66) and its Simplified and Traditional
Chinese, Japanese, Korean, Russian, Ukrainian, Greek, Vietnamese, Arabic, Hebrew, Hindi and Thai
texts (D-116) were machine-made (December 2026) and are marked **beta** in Settings ▸ Language.
**No native speaker has checked any of them yet**, neither the words nor how the screens look.
This page holds the terms every translation uses, so a native speaker can correct a term once here
and then in the language's files.

- Strings: `packages/ui/src/i18n/<lang>/` — `index.ts` (main texts, mirrors `i18n/en.ts`) and one
  file per feature module (mirrors `<module>/i18n.ts`). English (`en.ts`) is the source; Turkish
  (`tr.ts`) is the other complete translation.
- A test (`packages/ui/src/i18n/i18n.test.ts`) checks that every language has exactly the English
  keys and the same `{{placeholders}}`. A key missing at runtime shows the English text.
- Counts use the language's own plural forms (`key_one`, `key_few`, `key_many`…, as
  `Intl.PluralRules` names them): Russian and Ukrainian have one / few / many / other, Arabic
  zero / one / two / few / many / other, Hebrew one / two / other, Chinese, Japanese, Korean,
  Vietnamese and Thai only other. The test checks that each language has its forms.
- Kept as they are in every language: the name **Kasnak** (and Kasnak Web), font names, file formats (DST, PES,
  VP3, JEF, EXP, SVG, PNG, CSV, TTF, OTF), MCP / WebMCP, Claude Desktop, AGPL-3.0, units (mm, in, %),
  key names in shortcuts (Ctrl, Shift, Alt, Cmd, Enter, Esc, Space, Tab, Delete, Backspace) and the
  symbols `…`, `·`, `→`, `↔`, `×`. Numbers stay in Western digits (0–9), also in Arabic and Hindi.
- Arabic and Hebrew turn the whole interface right to left (`dir="rtl"`); the design canvas,
  rulers and the stitch player stay left to right.
- The lessons for beginners (D-119) are in `<lang>/lessons.ts` (English source: `lessons/i18n.ts`).
  A button name stays `<b>{{name}}</b>`: the app fills in the real button's own name. The English
  text says "the panel on the right" and "the tools on the left"; Arabic and Hebrew say the
  opposite, because their interface is mirrored.
- What touch screens say instead of a text about the mouse or keys is in `<lang>/touch.ts` (English and
  Turkish: `i18n/touch.ts`), under the same key.
- Corrections: open an issue or a pull request that changes this page and the strings together.

## German (Deutsch, `de`)

Formal "Sie"; buttons and menu items in the infinitive ("Speichern", "Abbrechen"); German quotes
„…“.

| English | Deutsch |
|---|---|
| embroidery / machine embroidery | Stickerei / Maschinenstickerei |
| design (the embroidery document) | Design (das Design) |
| stitch / stitches | Stich / Stiche |
| needle drop (needle point) | Nadeleinstich |
| running stitch (run) | Steppstich |
| triple run (bean stitch) | dreifacher Steppstich |
| satin, satin column | Plattstich, Plattstichsäule |
| satin border / satin line | Plattstichrand / Plattstichlinie |
| fill (tatami) | Füllung (Tatami-Füllung) |
| contour fill | Konturfüllung |
| motif fill / motif run | Motivfüllung / Motivlinie |
| stipple | Mäanderfüllung |
| cross-stitch | Kreuzstich |
| open fill | offene Füllung |
| appliqué · placement line · tack-down · cover | Applikation · Positionierlinie · Heftstich · Abdeckung |
| underlay (centre run, edge run, zig-zag, double zig-zag) | Unterlage (Mittellinie, Randlinie, Zickzack, Doppel-Zickzack) |
| pull compensation / push compensation | Zugausgleich / Schubausgleich |
| density (stitch spacing / row spacing) | Dichte (Stichabstand / Reihenabstand) |
| stitch length | Stichlänge |
| short stitches | kurze Stiche |
| split satin | geteilter Plattstich |
| stagger | Versatz |
| lock stitch (tie-in / tie-off) | Vernähstich (Anfangs- / Endvernähung) |
| jump | Sprungstich |
| trim (thread cut) | Fadenschnitt |
| colour change / thread change | Farbwechsel |
| stop | Stopp |
| thread · thread chart · palette | Garn · Garnkarte · Garnpalette |
| hoop | Stickrahmen (Rahmen) |
| hooping (one hoop position of a large design) · multi-hooping | Einspannung · Mehrfacheinspannung |
| registration marks | Passermarken |
| fabric · stabiliser (backing) · knockdown stitch | Stoff · Stickvlies · Niederhaltestich |
| tear-away / cut-away · topping | Abreißvlies / Schneidvlies · Deckfolie |
| backstitch · stem stitch · blanket stitch · basting | Rückstich · Stielstich · Langettenstich · Heften |
| colourway · template | Farbvariante · Vorlage |
| lettering · font · monogram · kerning · baseline | Beschriftung · Schriftart · Monogramm · Unterschneidung · Grundlinie |
| digitize · auto-digitize · trace | digitalisieren · automatisch digitalisieren · nachzeichnen |
| object · shape · outline · hole | Objekt · Form · Umriss · Loch |
| point (node) · handle | Punkt · Anfasser |
| click (mouse) · tap (finger) | klicken · tippen |
| sewing order · travel run · entry / exit point | Stickreihenfolge · Verbindungsstich · Einstiegs- / Ausstiegspunkt |
| sew-out · simulator | Probestickerei · Sticksimulation |
| machine file · export · import | Maschinendatei · exportieren · importieren |
| tracing image (backdrop) · canvas | Vorlagenbild · Arbeitsfläche |
| density map | Dichtekarte |
| free-standing lace (FSL) | freistehende Spitze |
| frame (decorative) · element library | Zierrahmen · Elementbibliothek |
| envelope · mirror · wreath (radial copies) · array | Hülle · Spiegeln · Kranz · Raster |
| weld · subtract · intersect · divide | Vereinen · Subtrahieren · Schnittmenge · Teilen |
| linked copy · test swatch | verknüpfte Kopie · Testmuster |
| redwork · branching | Redwork · Verzweigung |

## Spanish (Español, `es`)

Neutral international Spanish, informal "tú" in instructions ("Selecciona primero un objeto");
buttons and menu items in the infinitive ("Guardar", "Cancelar"); quotes “…”.

| English | Español |
|---|---|
| embroidery / machine embroidery | bordado / bordado a máquina |
| design (the embroidery document) | diseño |
| stitch / stitches | puntada / puntadas |
| needle drop (needle point) | penetración de aguja |
| running stitch (run) | puntada recta |
| triple run (bean stitch) | puntada recta triple |
| satin, satin column | puntada satén, columna de satén |
| satin border / satin line | borde satén / línea satén |
| fill (tatami) | relleno (relleno tatami) |
| contour fill | relleno de contorno |
| motif fill / motif run | relleno de motivos / línea de motivos |
| stipple | relleno meandro |
| cross-stitch | punto de cruz |
| open fill | relleno abierto |
| appliqué · placement line · tack-down · cover | aplicación · línea de colocación · puntada de sujeción · cubierta |
| underlay (centre run, edge run, zig-zag, double zig-zag) | refuerzo / base (central, de borde, zigzag, doble zigzag) |
| pull compensation / push compensation | compensación de tirón / compensación de empuje |
| density (stitch spacing / row spacing) | densidad (espaciado de puntadas / de filas) |
| stitch length | largo de puntada |
| short stitches | puntadas cortas |
| split satin | satén dividido |
| stagger | escalonado |
| lock stitch (tie-in / tie-off) | puntada de remate (remate inicial / final) |
| jump | salto |
| trim (thread cut) | corte de hilo |
| colour change / thread change | cambio de color |
| stop | parada |
| thread · thread chart · palette | hilo · carta de hilos · paleta |
| hoop | bastidor |
| hooping (one hoop position of a large design) · multi-hooping | colocación (del bastidor) · varias colocaciones |
| registration marks | marcas de registro |
| fabric · stabiliser (backing) · knockdown stitch | tela · entretela (estabilizador) · puntada de aplanado |
| tear-away / cut-away · topping | rasgable / recortable · cubierta superior |
| backstitch · stem stitch · blanket stitch · basting | pespunte · punto de tallo · punto de festón · hilvanado |
| colourway · template | variante de color · plantilla |
| lettering · font · monogram · kerning · baseline | letras · fuente · monograma · interletraje · línea base |
| digitize · auto-digitize · trace | digitalizar · autodigitalizar · calcar |
| object · shape · outline · hole | objeto · forma · contorno · agujero |
| point (node) · handle | punto · manejador |
| click (mouse) · tap (finger) | hacer clic · tocar |
| sewing order · travel run · entry / exit point | orden de bordado · puntada de recorrido · punto de entrada / salida |
| sew-out · simulator | prueba de bordado · simulador de bordado |
| machine file · export · import | archivo de máquina · exportar · importar |
| tracing image (backdrop) · canvas | imagen de referencia · lienzo |
| density map | mapa de densidad |
| free-standing lace (FSL) | encaje independiente |
| frame (decorative) · element library | marco decorativo · biblioteca de elementos |
| envelope · mirror · wreath (radial copies) · array | envolvente · reflejar · corona · matriz |
| weld · subtract · intersect · divide | unir · restar · intersecar · dividir |
| linked copy · test swatch | copia vinculada · muestra de prueba |
| redwork · branching | redwork · ramificación |

## French (Français, `fr`)

"Vous"; buttons and menu items in the infinitive ("Enregistrer", "Annuler"); quotes « … ».
"Point" means a stitch, so a point of a path is a **nœud**.

| English | Français |
|---|---|
| embroidery / machine embroidery | broderie / broderie machine |
| design (the embroidery document) | dessin (de broderie) |
| stitch / stitches | point / points |
| needle drop (needle point) | pénétration de l’aiguille |
| running stitch (run) | point droit |
| triple run (bean stitch) | point droit triple |
| satin, satin column | satin (point bourdon), colonne satin |
| satin border / satin line | bordure satin / ligne satin |
| fill (tatami) | remplissage (remplissage tatami) |
| contour fill | remplissage contour |
| motif fill / motif run | remplissage à motifs / ligne de motifs |
| stipple | remplissage pointillé |
| cross-stitch | point de croix |
| open fill | remplissage ajouré |
| appliqué · placement line · tack-down · cover | appliqué · ligne de placement · point de fixation · recouvrement |
| underlay (centre run, edge run, zig-zag, double zig-zag) | sous-couche (ligne centrale, ligne de bord, zigzag, double zigzag) |
| pull compensation / push compensation | compensation de traction / compensation de poussée |
| density (stitch spacing / row spacing) | densité (espacement des points / des rangs) |
| stitch length | longueur de point |
| short stitches | points courts |
| split satin | satin fractionné |
| stagger | décalage |
| lock stitch (tie-in / tie-off) | point d’arrêt (arrêt de début / de fin) |
| jump | saut |
| trim (thread cut) | coupe de fil |
| colour change / thread change | changement de couleur |
| stop | arrêt |
| thread · thread chart · palette | fil · nuancier · palette |
| hoop | cadre (de broderie) |
| hooping (one hoop position of a large design) · multi-hooping | cadrage · multi-cadrage |
| registration marks | repères d’alignement |
| fabric · stabiliser (backing) · knockdown stitch | tissu · stabilisateur · point d’écrasement |
| tear-away / cut-away · topping | déchirable / à découper · film de surface |
| backstitch · stem stitch · blanket stitch · basting | point arrière · point de tige · point de feston · faufilage |
| colourway · template | variante de couleurs · modèle |
| lettering · font · monogram · kerning · baseline | lettrage · police · monogramme · crénage · ligne de base |
| digitize · auto-digitize · trace | digitaliser · digitalisation automatique · décalquer |
| object · shape · outline · hole | objet · forme · contour · trou |
| point (node) · handle | nœud · poignée |
| click (mouse) · tap (finger) | cliquer · toucher (appui) |
| sewing order · travel run · entry / exit point | ordre de broderie · point de déplacement · point d’entrée / de sortie |
| sew-out · simulator | essai de broderie · simulateur de broderie |
| machine file · export · import | fichier machine · exporter · importer |
| tracing image (backdrop) · canvas | image de calque · plan de travail |
| density map | carte de densité |
| free-standing lace (FSL) | dentelle autoportante |
| frame (decorative) · element library | cadre décoratif · bibliothèque d’éléments |
| envelope · mirror · wreath (radial copies) · array | enveloppe · miroir · couronne · grille |
| weld · subtract · intersect · divide | unir · soustraire · intersection · diviser |
| linked copy · test swatch | copie liée · échantillon test |
| redwork · branching | redwork · embranchement |

## Simplified Chinese (中文（简体）, `zh-Hans`) and Traditional Chinese (中文（繁體）, `zh-Hant`)

Mainland usage for `zh-Hans`, Taiwan usage for `zh-Hant`. Short, plain sentences; buttons as
verbs ("保存", "取消"). Full-width punctuation in sentences (，。：；？！（）); quotes “…” in
`zh-Hans`, 「…」 in `zh-Hant`. No spaces between Chinese characters; a space only around Latin
words and numbers where it reads better ("3 个对象" is fine without it too).

| English | 简体 | 繁體 |
|---|---|---|
| embroidery / machine embroidery | 刺绣 / 电脑绣花 | 刺繡 / 電腦刺繡 |
| design (the embroidery document) | 花样 | 花樣 |
| stitch / stitches | 针迹 / 针（针数） | 針跡 / 針（針數） |
| needle drop (needle point) | 落针点 | 落針點 |
| running stitch (run) | 平针 | 平針 |
| triple run (bean stitch) | 三重平针 | 三重平針 |
| satin, satin column | 缎纹（包针），缎纹柱 | 緞紋（包針），緞紋柱 |
| satin border / satin line | 缎纹边 / 缎纹线 | 緞紋邊 / 緞紋線 |
| fill (tatami) | 填充（塔塔米） | 填充（榻榻米） |
| contour fill | 轮廓填充 | 輪廓填充 |
| motif fill / motif run | 图案填充 / 图案线 | 圖案填充 / 圖案線 |
| stipple | 蜿蜒填充 | 蜿蜒填充 |
| cross-stitch | 十字绣 | 十字繡 |
| open fill | 稀疏填充 | 稀疏填充 |
| appliqué · placement line · tack-down · cover | 贴布绣 · 定位线 · 固定线 · 包边 | 貼布繡 · 定位線 · 固定線 · 包邊 |
| underlay (centre run, edge run, zig-zag, double zig-zag) | 打底（中心线、边缘线、之字形、双之字形） | 打底（中心線、邊緣線、之字形、雙之字形） |
| pull compensation / push compensation | 拉力补偿 / 推力补偿 | 拉力補償 / 推力補償 |
| density (stitch spacing / row spacing) | 密度（针距 / 行距） | 密度（針距 / 行距） |
| stitch length | 针长 | 針長 |
| short stitches | 短针 | 短針 |
| split satin | 分割缎纹 | 分割緞紋 |
| stagger | 交错 | 交錯 |
| lock stitch (tie-in / tie-off) | 锁针（起针锁 / 收针锁） | 鎖針（起針鎖 / 收針鎖） |
| jump | 跳针 | 跳針 |
| trim (thread cut) | 剪线 | 剪線 |
| colour change / thread change | 换色 | 換色 |
| stop | 停车 | 停止 |
| thread · thread chart · palette | 绣线 · 色卡 · 调色板 | 繡線 · 色卡 · 調色盤 |
| hoop | 绣框 | 繡框 |
| hooping · multi-hooping | 框位 · 多框位（分框） | 框位 · 多框位（分框） |
| registration marks | 对位标记 | 對位標記 |
| fabric · stabiliser (backing) · knockdown stitch | 面料 · 衬布（稳定衬） · 压底针 | 布料 · 襯布（穩定襯） · 壓底針 |
| tear-away / cut-away · topping | 易撕衬 / 剪裁衬 · 面膜（水溶膜） | 易撕襯 / 剪裁襯 · 面膜（水溶膜） |
| backstitch · stem stitch · blanket stitch · basting | 回针 · 茎针 · 毯边针 · 疏缝 | 回針 · 莖針 · 毛毯繡 · 疏縫 |
| colourway · template | 配色方案 · 模板 | 配色方案 · 範本 |
| lettering · font · monogram · kerning · baseline | 文字 · 字体 · 组合字母 · 字距调整 · 基线 | 文字 · 字型 · 組合字母 · 字距調整 · 基線 |
| digitize · auto-digitize · trace | 打版 · 自动打版 · 描图 | 打版 · 自動打版 · 描圖 |
| object · shape · outline · hole | 对象 · 形状 · 轮廓 · 孔洞 | 物件 · 形狀 · 輪廓 · 孔洞 |
| point (node) · handle | 节点 · 控制柄 | 節點 · 控制桿 |
| click (mouse) · tap (finger) | 单击 · 点按 | 按一下 · 輕觸 |
| sewing order · travel run · entry / exit point | 绣制顺序 · 走线 · 起针点 / 收针点 | 刺繡順序 · 走線 · 入針點 / 出針點 |
| sew-out · simulator | 试绣 · 模拟器 | 試繡 · 模擬器 |
| machine file · export · import | 机器文件 · 导出 · 导入 | 機器檔案 · 匯出 · 匯入 |
| tracing image (backdrop) · canvas | 描图底图 · 画布 | 描圖底圖 · 畫布 |
| density map | 密度图 | 密度圖 |
| free-standing lace (FSL) | 独立蕾丝（水溶蕾丝） | 獨立蕾絲（水溶蕾絲） |
| frame (decorative) · element library | 装饰边框 · 元素库 | 裝飾外框 · 元素庫 |
| envelope · mirror · wreath (radial copies) · array | 封套 · 镜像 · 花环（环形复制） · 阵列 | 封套 · 鏡像 · 花環（環狀複製） · 陣列 |
| weld · subtract · intersect · divide | 合并 · 减去 · 相交 · 分割 | 合併 · 減去 · 交集 · 分割 |
| linked copy · test swatch | 链接副本 · 试绣样 | 連結複本 · 試繡樣品 |
| redwork · branching | 红线绣 · 分支 | 紅線繡 · 分支 |

## Japanese (日本語, `ja`)

です・ます in sentences; buttons and menu items short ("保存", "キャンセル"). Full-width
punctuation (、。：（）) and quotes 「…」. Katakana for the loan words Japanese embroidery
users know (サテン, フィル, ジャンプ); Japanese words where they are the usual ones (下縫い,
糸切り, 色替え, 刺しゅう枠).

| English | 日本語 |
|---|---|
| embroidery / machine embroidery | 刺しゅう / ミシン刺しゅう |
| design (the embroidery document) | デザイン |
| stitch / stitches | ステッチ（針目）、針数 |
| needle drop (needle point) | 針落ち点 |
| running stitch (run) | ランニングステッチ |
| triple run (bean stitch) | トリプルステッチ |
| satin, satin column | サテン、サテンコラム |
| satin border / satin line | サテン縁取り / サテンライン |
| fill (tatami) | フィル（タタミ） |
| contour fill | 輪郭フィル |
| motif fill / motif run | モチーフフィル / モチーフライン |
| stipple | スティップル |
| cross-stitch | クロスステッチ |
| open fill | オープンフィル |
| appliqué · placement line · tack-down · cover | アップリケ · 配置線 · 仮止め · カバー |
| underlay (centre run, edge run, zig-zag, double zig-zag) | 下縫い（中心線、縁線、ジグザグ、ダブルジグザグ） |
| pull compensation / push compensation | 縮み補正 / 押し補正 |
| density (stitch spacing / row spacing) | 密度（針目間隔 / 列間隔） |
| stitch length | 針目の長さ |
| short stitches | 短い針目 |
| split satin | 分割サテン |
| stagger | ずらし |
| lock stitch (tie-in / tie-off) | 止め縫い（縫い始め / 縫い終わり） |
| jump | ジャンプ |
| trim (thread cut) | 糸切り |
| colour change / thread change | 色替え |
| stop | 停止 |
| thread · thread chart · palette | 糸 · 糸色表 · パレット |
| hoop | 刺しゅう枠 |
| hooping · multi-hooping | 枠位置 · 分割刺しゅう |
| registration marks | 位置合わせマーク |
| fabric · stabiliser (backing) · knockdown stitch | 生地 · 刺しゅう用シート（スタビライザー） · 押さえ縫い |
| tear-away / cut-away · topping | ティアウェイ / カットアウェイ · トッピング（水溶性シート） |
| backstitch · stem stitch · blanket stitch · basting | 返し縫い · ステムステッチ · ブランケットステッチ · しつけ |
| colourway · template | 配色 · テンプレート |
| lettering · font · monogram · kerning · baseline | 文字 · フォント · モノグラム · カーニング · ベースライン |
| digitize · auto-digitize · trace | デジタイズ · 自動デジタイズ · トレース |
| object · shape · outline · hole | オブジェクト · 図形 · 輪郭 · 穴 |
| point (node) · handle | ポイント · ハンドル |
| click (mouse) · tap (finger) | クリック · タップ |
| sewing order · travel run · entry / exit point | 縫い順 · 移動縫い · 縫い始め点 / 縫い終わり点 |
| sew-out · simulator | 試し縫い · シミュレーター |
| machine file · export · import | ミシン用ファイル · 書き出し · 読み込み |
| tracing image (backdrop) · canvas | 下絵 · キャンバス |
| density map | 密度マップ |
| free-standing lace (FSL) | フリースタンディングレース（FSL） |
| frame (decorative) · element library | 飾り枠 · 素材ライブラリ |
| envelope · mirror · wreath (radial copies) · array | エンベロープ · ミラー · リース（円形コピー） · 配列 |
| weld · subtract · intersect · divide | 結合 · 型抜き · 交差 · 分割 |
| linked copy · test swatch | リンクコピー · 試し縫いサンプル |
| redwork · branching | レッドワーク · 分岐 |

## Korean (한국어, `ko`)

합니다/하세요 style in sentences; buttons short ("저장", "취소"). Quotes “…”. Usual Korean
spacing between words.

| English | 한국어 |
|---|---|
| embroidery / machine embroidery | 자수 / 기계 자수 |
| design (the embroidery document) | 디자인 |
| stitch / stitches | 스티치(땀) / 땀 수 |
| needle drop (needle point) | 바늘땀 위치 |
| running stitch (run) | 러닝 스티치 |
| triple run (bean stitch) | 3중 러닝 |
| satin, satin column | 새틴, 새틴 컬럼 |
| satin border / satin line | 새틴 테두리 / 새틴 라인 |
| fill (tatami) | 채우기(타타미) |
| contour fill | 윤곽 채우기 |
| motif fill / motif run | 모티프 채우기 / 모티프 라인 |
| stipple | 스티플 |
| cross-stitch | 십자수 |
| open fill | 오픈 채우기 |
| appliqué · placement line · tack-down · cover | 아플리케 · 배치선 · 고정 땀 · 덮기 |
| underlay (centre run, edge run, zig-zag, double zig-zag) | 언더레이(중심선, 가장자리선, 지그재그, 이중 지그재그) |
| pull compensation / push compensation | 당김 보정 / 밀림 보정 |
| density (stitch spacing / row spacing) | 밀도(땀 간격 / 줄 간격) |
| stitch length | 땀 길이 |
| short stitches | 짧은 땀 |
| split satin | 분할 새틴 |
| stagger | 엇갈림 |
| lock stitch (tie-in / tie-off) | 매듭 땀(시작 / 끝) |
| jump | 점프 |
| trim (thread cut) | 실 자르기 |
| colour change / thread change | 색상 변경 |
| stop | 정지 |
| thread · thread chart · palette | 실 · 실 색상표 · 팔레트 |
| hoop | 자수틀 |
| hooping · multi-hooping | 자수틀 위치 · 다중 자수틀 |
| registration marks | 맞춤 표시 |
| fabric · stabiliser (backing) · knockdown stitch | 원단 · 심지(안정지) · 눌림 땀 |
| tear-away / cut-away · topping | 찢는 심지 / 자르는 심지 · 토핑(수용성 필름) |
| backstitch · stem stitch · blanket stitch · basting | 박음질 · 스템 스티치 · 블랭킷 스티치 · 시침질 |
| colourway · template | 색 조합 · 템플릿 |
| lettering · font · monogram · kerning · baseline | 글자 · 글꼴 · 모노그램 · 자간 · 기준선 |
| digitize · auto-digitize · trace | 디지타이징 · 자동 디지타이징 · 따라 그리기 |
| object · shape · outline · hole | 개체 · 도형 · 윤곽선 · 구멍 |
| point (node) · handle | 점 · 핸들 |
| click (mouse) · tap (finger) | 클릭 · 탭 |
| sewing order · travel run · entry / exit point | 자수 순서 · 이동 땀 · 시작점 / 끝점 |
| sew-out · simulator | 시험 자수 · 시뮬레이터 |
| machine file · export · import | 기계 파일 · 내보내기 · 가져오기 |
| tracing image (backdrop) · canvas | 밑그림 이미지 · 캔버스 |
| density map | 밀도 맵 |
| free-standing lace (FSL) | 프리스탠딩 레이스(FSL) |
| frame (decorative) · element library | 장식 프레임 · 요소 라이브러리 |
| envelope · mirror · wreath (radial copies) · array | 엔벨로프 · 대칭 · 원형 복제 · 배열 |
| weld · subtract · intersect · divide | 합치기 · 빼기 · 교차 · 나누기 |
| linked copy · test swatch | 연결된 복사본 · 시험 견본 |
| redwork · branching | 레드워크 · 분기 |

## Russian (Русский, `ru`) and Ukrainian (Українська, `uk`)

Formal "вы" / "ви" (lower case); buttons and menu items in the infinitive ("Сохранить",
"Зберегти"); quotes «…». Ukrainian apostrophe ’ (U+2019).

| English | Русский | Українська |
|---|---|---|
| embroidery / machine embroidery | вышивка / машинная вышивка | вишивка / машинна вишивка |
| design (the embroidery document) | дизайн | дизайн |
| stitch / stitches | стежок / стежки | стібок / стібки |
| needle drop (needle point) | прокол иглы | прокол голки |
| running stitch (run) | бегущий стежок | біжучий стібок |
| triple run (bean stitch) | тройной стежок | потрійний стібок |
| satin, satin column | гладь, столбик глади | гладь, стовпчик гладі |
| satin border / satin line | гладевая окантовка / гладевая линия | гладева облямівка / гладева лінія |
| fill (tatami) | заливка (татами) | заливка (татамі) |
| contour fill | контурная заливка | контурна заливка |
| motif fill / motif run | заливка мотивом / линия мотивом | заливка мотивом / лінія мотивом |
| stipple | меандр (стиппл) | меандр (стіпл) |
| cross-stitch | вышивка крестиком | вишивка хрестиком |
| open fill | открытая заливка | відкрита заливка |
| appliqué · placement line · tack-down · cover | аппликация · линия размещения · прихватка · обметка | аплікація · лінія розміщення · прихоплення · обметування |
| underlay (centre run, edge run, zig-zag, double zig-zag) | подложка (по центру, по краю, зигзаг, двойной зигзаг) | підкладка (по центру, по краю, зигзаг, подвійний зигзаг) |
| pull compensation / push compensation | компенсация стягивания / компенсация выталкивания | компенсація стягування / компенсація виштовхування |
| density (stitch spacing / row spacing) | плотность (шаг стежков / шаг рядов) | щільність (крок стібків / крок рядів) |
| stitch length | длина стежка | довжина стібка |
| short stitches | короткие стежки | короткі стібки |
| split satin | разделённая гладь | розділена гладь |
| stagger | смещение | зміщення |
| lock stitch (tie-in / tie-off) | закрепка (начальная / конечная) | закріпка (початкова / кінцева) |
| jump | перескок | перескок |
| trim (thread cut) | обрезка нити | обрізання нитки |
| colour change / thread change | смена цвета | зміна кольору |
| stop | остановка | зупинка |
| thread · thread chart · palette | нить · карта нитей · палитра | нитка · карта ниток · палітра |
| hoop | пяльцы | п’яльця |
| hooping · multi-hooping | позиция пялец · вышивка в несколько пялец | позиція п’ялець · вишивка в кількох п’яльцях |
| registration marks | метки совмещения | мітки суміщення |
| fabric · stabiliser (backing) · knockdown stitch | ткань · стабилизатор (флизелин) · прибивочный шов | тканина · стабілізатор (флізелін) · прибивний шов |
| tear-away / cut-away · topping | отрывной / отрезной стабилизатор · верхняя плёнка | відривний / відрізний стабілізатор · верхня плівка |
| backstitch · stem stitch · blanket stitch · basting | шов «назад иголку» · стебельчатый шов · петельный шов · намётка | шов «назад голку» · стебловий шов · петельний шов · зметування |
| colourway · template | цветовой вариант · шаблон | колірний варіант · шаблон |
| lettering · font · monogram · kerning · baseline | надпись · шрифт · монограмма · кернинг · базовая линия | напис · шрифт · монограма · кернінг · базова лінія |
| digitize · auto-digitize · trace | оцифровка · автоматическая оцифровка · трассировка | оцифрування · автоматичне оцифрування · трасування |
| object · shape · outline · hole | объект · фигура · контур · отверстие | об’єкт · фігура · контур · отвір |
| point (node) · handle | узел · маркер | вузол · маркер |
| click (mouse) · tap (finger) | щёлкнуть · коснуться (касание) | клацнути · торкнутися (дотик) |
| sewing order · travel run · entry / exit point | порядок вышивки · переходный стежок · точка входа / выхода | порядок вишивання · перехідний стібок · точка входу / виходу |
| sew-out · simulator | пробная вышивка · симулятор | пробна вишивка · симулятор |
| machine file · export · import | файл для машины · экспорт · импорт | файл для машини · експорт · імпорт |
| tracing image (backdrop) · canvas | фоновое изображение · рабочая область | фонове зображення · робоча область |
| density map | карта плотности | карта щільності |
| free-standing lace (FSL) | кружево FSL | мереживо FSL |
| frame (decorative) · element library | декоративная рамка · библиотека элементов | декоративна рамка · бібліотека елементів |
| envelope · mirror · wreath (radial copies) · array | оболочка · зеркало · венок (круговые копии) · массив | оболонка · дзеркало · вінок (колові копії) · масив |
| weld · subtract · intersect · divide | объединить · вычесть · пересечь · разделить | об’єднати · відняти · перетнути · розділити |
| linked copy · test swatch | связанная копия · тестовый образец | пов’язана копія · тестовий зразок |
| redwork · branching | redwork (вышивка контуром) · ветвление | redwork (вишивка контуром) · розгалуження |

## Greek (Ελληνικά, `el`)

Polite plural in sentences; buttons as nouns or verbs as Greek apps do ("Αποθήκευση",
"Ακύρωση"). Quotes «…»; the Greek question mark is `;`.

| English | Ελληνικά |
|---|---|
| embroidery / machine embroidery | κέντημα / μηχανικό κέντημα |
| design (the embroidery document) | σχέδιο |
| stitch / stitches | βελονιά / βελονιές |
| needle drop (needle point) | σημείο βελόνας |
| running stitch (run) | τρέχουσα βελονιά |
| triple run (bean stitch) | τριπλή βελονιά |
| satin, satin column | σατέν, στήλη σατέν |
| satin border / satin line | περίγραμμα σατέν / γραμμή σατέν |
| fill (tatami) | γέμισμα (τατάμι) |
| contour fill | γέμισμα περιγράμματος |
| motif fill / motif run | γέμισμα μοτίβου / γραμμή μοτίβου |
| stipple | γέμισμα μαιάνδρου |
| cross-stitch | σταυροβελονιά |
| open fill | ανοιχτό γέμισμα |
| appliqué · placement line · tack-down · cover | απλικέ · γραμμή τοποθέτησης · βελονιά στερέωσης · κάλυψη |
| underlay (centre run, edge run, zig-zag, double zig-zag) | υπόστρωμα (κεντρική γραμμή, γραμμή άκρης, ζιγκ-ζαγκ, διπλό ζιγκ-ζαγκ) |
| pull compensation / push compensation | αντιστάθμιση έλξης / αντιστάθμιση ώθησης |
| density (stitch spacing / row spacing) | πυκνότητα (απόσταση βελονιών / απόσταση σειρών) |
| stitch length | μήκος βελονιάς |
| short stitches | κοντές βελονιές |
| split satin | διαιρεμένο σατέν |
| stagger | μετατόπιση |
| lock stitch (tie-in / tie-off) | βελονιά ασφάλισης (αρχής / τέλους) |
| jump | άλμα |
| trim (thread cut) | κόψιμο κλωστής |
| colour change / thread change | αλλαγή χρώματος |
| stop | στάση |
| thread · thread chart · palette | κλωστή · χάρτης κλωστών · παλέτα |
| hoop | τελάρο |
| hooping · multi-hooping | θέση τελάρου · πολλαπλές θέσεις τελάρου |
| registration marks | σημάδια ευθυγράμμισης |
| fabric · stabiliser (backing) · knockdown stitch | ύφασμα · σταθεροποιητής · βελονιά συμπίεσης |
| tear-away / cut-away · topping | αποσπώμενος / κοπτόμενος σταθεροποιητής · επικάλυψη (υδροδιαλυτή μεμβράνη) |
| backstitch · stem stitch · blanket stitch · basting | πισωβελονιά · βελονιά μίσχου · βελονιά κουβέρτας · τρύπωμα |
| colourway · template | χρωματική παραλλαγή · πρότυπο |
| lettering · font · monogram · kerning · baseline | γράμματα · γραμματοσειρά · μονόγραμμα · απόσταση γραμμάτων · γραμμή βάσης |
| digitize · auto-digitize · trace | ψηφιοποίηση · αυτόματη ψηφιοποίηση · ιχνηλάτηση |
| object · shape · outline · hole | αντικείμενο · σχήμα · περίγραμμα · οπή |
| point (node) · handle | κόμβος · λαβή |
| click (mouse) · tap (finger) | κάνω κλικ · πατάω (πάτημα) |
| sewing order · travel run · entry / exit point | σειρά κεντήματος · βελονιά μετάβασης · σημείο εισόδου / εξόδου |
| sew-out · simulator | δοκιμαστικό κέντημα · προσομοιωτής |
| machine file · export · import | αρχείο μηχανής · εξαγωγή · εισαγωγή |
| tracing image (backdrop) · canvas | εικόνα αναφοράς · καμβάς |
| density map | χάρτης πυκνότητας |
| free-standing lace (FSL) | αυτοστήρικτη δαντέλα (FSL) |
| frame (decorative) · element library | διακοσμητικό πλαίσιο · βιβλιοθήκη στοιχείων |
| envelope · mirror · wreath (radial copies) · array | περίβλημα · κατοπτρισμός · στεφάνι (κυκλικά αντίγραφα) · διάταξη |
| weld · subtract · intersect · divide | ένωση · αφαίρεση · τομή · διαίρεση |
| linked copy · test swatch | συνδεδεμένο αντίγραφο · δοκιμαστικό δείγμα |
| redwork · branching | redwork · διακλάδωση |

## Vietnamese (Tiếng Việt, `vi`)

Polite, neutral; buttons short ("Lưu", "Hủy"). Quotes “…”. Words of the Vietnamese embroidery
trade where they exist (mũi thêu, khung thêu, cắt chỉ, giấy lót / mex); "satin" and "tatami"
stay as the trade says them.

| English | Tiếng Việt |
|---|---|
| embroidery / machine embroidery | thêu / thêu vi tính |
| design (the embroidery document) | mẫu thêu |
| stitch / stitches | mũi thêu |
| needle drop (needle point) | điểm kim |
| running stitch (run) | mũi chạy |
| triple run (bean stitch) | mũi chạy ba lần |
| satin, satin column | satin (mũi bọc), cột satin |
| satin border / satin line | viền satin / đường satin |
| fill (tatami) | lấp nền (tatami) |
| contour fill | lấp theo đường viền |
| motif fill / motif run | lấp hoa văn / đường hoa văn |
| stipple | lấp ngoằn ngoèo |
| cross-stitch | thêu chữ thập |
| open fill | lấp thưa |
| appliqué · placement line · tack-down · cover | đắp vải · đường định vị · mũi chặn · mũi phủ |
| underlay (centre run, edge run, zig-zag, double zig-zag) | mũi lót (đường giữa, đường mép, zigzag, zigzag kép) |
| pull compensation / push compensation | bù co / bù giãn |
| density (stitch spacing / row spacing) | mật độ (khoảng cách mũi / khoảng cách hàng) |
| stitch length | độ dài mũi |
| short stitches | mũi ngắn |
| split satin | satin chia đoạn |
| stagger | so le |
| lock stitch (tie-in / tie-off) | mũi khóa (khóa đầu / khóa cuối) |
| jump | mũi nhảy |
| trim (thread cut) | cắt chỉ |
| colour change / thread change | đổi màu |
| stop | dừng |
| thread · thread chart · palette | chỉ · bảng màu chỉ · bảng màu |
| hoop | khung thêu |
| hooping · multi-hooping | vị trí khung · thêu nhiều khung |
| registration marks | dấu căn chỉnh |
| fabric · stabiliser (backing) · knockdown stitch | vải · giấy lót (mex) · mũi đè nền |
| tear-away / cut-away · topping | giấy lót xé / giấy lót cắt · màng phủ mặt |
| backstitch · stem stitch · blanket stitch · basting | mũi đột · mũi thân cây · mũi viền mền · khâu lược |
| colourway · template | phối màu · mẫu dựng sẵn |
| lettering · font · monogram · kerning · baseline | chữ thêu · phông chữ · chữ lồng · khoảng cách chữ · đường cơ sở |
| digitize · auto-digitize · trace | số hóa (đục mẫu) · tự động số hóa · đồ theo |
| object · shape · outline · hole | đối tượng · hình · đường viền · lỗ |
| point (node) · handle | điểm (nút) · tay cầm |
| click (mouse) · tap (finger) | nhấp · chạm |
| sewing order · travel run · entry / exit point | thứ tự thêu · đường chạy nối · điểm vào / điểm ra |
| sew-out · simulator | thêu thử · trình mô phỏng |
| machine file · export · import | file máy thêu · xuất · nhập |
| tracing image (backdrop) · canvas | ảnh nền để đồ · khung vẽ |
| density map | bản đồ mật độ |
| free-standing lace (FSL) | ren độc lập (FSL) |
| frame (decorative) · element library | khung trang trí · thư viện thành phần |
| envelope · mirror · wreath (radial copies) · array | biến dạng bao · lật đối xứng · vòng hoa (sao chép tròn) · lưới lặp |
| weld · subtract · intersect · divide | hợp nhất · trừ · giao · chia |
| linked copy · test swatch | bản sao liên kết · mẫu thử |
| redwork · branching | redwork · phân nhánh |

## Arabic (العربية, `ar`) and Hebrew (עברית, `he`)

Both read right to left. Arabic: Modern Standard Arabic, polite imperative; buttons short
("حفظ", "إلغاء"); Arabic comma ، and question mark ؟; quotes «…». Hebrew: gender-neutral where
possible (infinitive or noun for buttons and instructions: "שמירה", "ביטול", "יש לבחור…"); quotes
“…”. Latin words, numbers and shortcuts stay inside the sentence as they are.

| English | العربية | עברית |
|---|---|---|
| embroidery / machine embroidery | تطريز / تطريز آلي | רקמה / רקמה ממוחשבת |
| design (the embroidery document) | تصميم | עיצוב |
| stitch / stitches | غرزة / غرز | תפר / תפרים |
| needle drop (needle point) | نقطة الإبرة | נקודת מחט |
| running stitch (run) | غرزة جارية | תפר ריצה |
| triple run (bean stitch) | غرزة جارية ثلاثية | תפר ריצה משולש |
| satin, satin column | ساتان، عمود ساتان | סאטן, עמודת סאטן |
| satin border / satin line | حد ساتان / خط ساتان | גבול סאטן / קו סאטן |
| fill (tatami) | تعبئة (تاتامي) | מילוי (טטאמי) |
| contour fill | تعبئة محيطية | מילוי קווי מתאר |
| motif fill / motif run | تعبئة بزخارف / خط زخرفي | מילוי מוטיב / קו מוטיב |
| stipple | تعبئة متعرجة | מילוי מתפתל |
| cross-stitch | غرزة الصليب | תפר צלב |
| open fill | تعبئة مفتوحة | מילוי פתוח |
| appliqué · placement line · tack-down · cover | أبليك · خط التموضع · غرزة التثبيت · التغطية | אפליקציה · קו מיקום · תפר הצמדה · כיסוי |
| underlay (centre run, edge run, zig-zag, double zig-zag) | طبقة أساس (خط مركزي، خط حافة، متعرج، متعرج مزدوج) | שכבת בסיס (מרכז, שוליים, זיגזג, זיגזג כפול) |
| pull compensation / push compensation | تعويض الشد / تعويض الدفع | פיצוי משיכה / פיצוי דחיפה |
| density (stitch spacing / row spacing) | الكثافة (تباعد الغرز / تباعد الصفوف) | צפיפות (מרווח תפרים / מרווח שורות) |
| stitch length | طول الغرزة | אורך תפר |
| short stitches | غرز قصيرة | תפרים קצרים |
| split satin | ساتان مقسّم | סאטן מפוצל |
| stagger | إزاحة | היסט |
| lock stitch (tie-in / tie-off) | غرزة قفل (قفل البداية / قفل النهاية) | תפר נעילה (נעילת התחלה / סיום) |
| jump | قفزة | קפיצה |
| trim (thread cut) | قص الخيط | חיתוך חוט |
| colour change / thread change | تغيير اللون | החלפת צבע |
| stop | توقف | עצירה |
| thread · thread chart · palette | خيط · دليل الخيوط · لوحة الألوان | חוט · טבלת חוטים · פלטה |
| hoop | طارة | חישוק |
| hooping · multi-hooping | وضعية الطارة · طارات متعددة | מיקום חישוק · ריבוי מיקומי חישוק |
| registration marks | علامات المحاذاة | סימני יישור |
| fabric · stabiliser (backing) · knockdown stitch | القماش · الداعم (المثبّت) · غرزة تسطيح الوبر | בד · מייצב · תפר שיטוח |
| tear-away / cut-away · topping | داعم يُمزّق / داعم يُقص · غشاء علوي | מייצב נקרע / מייצב נחתך · שכבה עליונה |
| backstitch · stem stitch · blanket stitch · basting | الغرزة الخلفية · غرزة الساق · غرزة البطانية · التسريج | תפר אחורי · תפר גבעול · תפר שמיכה · הכלבה |
| colourway · template | تشكيلة ألوان · قالب | ערכת צבעים · תבנית |
| lettering · font · monogram · kerning · baseline | نصوص مطرّزة · خط · مونوغرام · المسافة بين الحروف · خط الأساس | כיתוב · גופן · מונוגרמה · ריווח אותיות · קו בסיס |
| digitize · auto-digitize · trace | الرقمنة · الرقمنة التلقائية · التتبّع | דיגיטציה · דיגיטציה אוטומטית · עיקוב |
| object · shape · outline · hole | كائن · شكل · محيط · ثقب | אובייקט · צורה · קו מתאר · חור |
| point (node) · handle | نقطة · مقبض | נקודה · ידית |
| click (mouse) · tap (finger) | نقر · ضغط | לחיצה · הקשה |
| sewing order · travel run · entry / exit point | ترتيب التطريز · غرزة انتقال · نقطة الدخول / الخروج | סדר רקמה · תפר מעבר · נקודת כניסה / יציאה |
| sew-out · simulator | تطريز تجريبي · محاكي | רקמת ניסיון · סימולטור |
| machine file · export · import | ملف الماكينة · تصدير · استيراد | קובץ מכונה · ייצוא · ייבוא |
| tracing image (backdrop) · canvas | صورة مرجعية · لوحة الرسم | תמונת עיקוב · קנבס |
| density map | خريطة الكثافة | מפת צפיפות |
| free-standing lace (FSL) | دانتيل قائم بذاته (FSL) | תחרה עצמאית (FSL) |
| frame (decorative) · element library | إطار زخرفي · مكتبة العناصر | מסגרת דקורטיבית · ספריית רכיבים |
| envelope · mirror · wreath (radial copies) · array | غلاف · انعكاس · إكليل (نسخ دائرية) · مصفوفة | מעטפת · שיקוף · זר (עותקים מעגליים) · מערך |
| weld · subtract · intersect · divide | دمج · طرح · تقاطع · تقسيم | איחוד · חיסור · חיתוך · חלוקה |
| linked copy · test swatch | نسخة مرتبطة · عيّنة اختبار | עותק מקושר · דוגמת בדיקה |
| redwork · branching | ريدوورك (تطريز بخط واحد) · تفرّع | רדוורק · הסתעפות |

## Hindi (हिन्दी, `hi`)

Polite "आप" forms ("चुनें", "सहेजें"). Indian embroidery shops use the English trade words, so
those are written in Devanagari (सैटिन, फ़िल, हूप, जंप, ट्रिम) and digitizing is **पंचिंग**, as the
trade calls it; plain Hindi words where people use them (धागा, कपड़ा, रंग). Quotes “…”; full stop ।
only where a sentence would end in Hindi prose, else plain punctuation.

| English | हिन्दी |
|---|---|
| embroidery / machine embroidery | कढ़ाई / मशीन कढ़ाई |
| design (the embroidery document) | डिज़ाइन |
| stitch / stitches | स्टिच / स्टिच |
| needle drop (needle point) | सुई बिंदु |
| running stitch (run) | रनिंग स्टिच |
| triple run (bean stitch) | ट्रिपल रन |
| satin, satin column | सैटिन, सैटिन कॉलम |
| satin border / satin line | सैटिन बॉर्डर / सैटिन लाइन |
| fill (tatami) | फ़िल (टाटामी) |
| contour fill | कंटूर फ़िल |
| motif fill / motif run | मोटिफ़ फ़िल / मोटिफ़ रन |
| stipple | स्टिपल फ़िल |
| cross-stitch | क्रॉस-स्टिच |
| open fill | ओपन फ़िल |
| appliqué · placement line · tack-down · cover | ऐप्लिके · प्लेसमेंट लाइन · टैक-डाउन · कवर |
| underlay (centre run, edge run, zig-zag, double zig-zag) | अंडरले (सेंटर रन, एज रन, ज़िग-ज़ैग, डबल ज़िग-ज़ैग) |
| pull compensation / push compensation | पुल कम्पेन्सेशन / पुश कम्पेन्सेशन |
| density (stitch spacing / row spacing) | डेंसिटी (स्टिच की दूरी / पंक्ति की दूरी) |
| stitch length | स्टिच की लंबाई |
| short stitches | छोटे स्टिच |
| split satin | स्प्लिट सैटिन |
| stagger | स्टैगर |
| lock stitch (tie-in / tie-off) | लॉक स्टिच (शुरुआत / अंत) |
| jump | जंप |
| trim (thread cut) | ट्रिम (धागा काटना) |
| colour change / thread change | रंग बदलना |
| stop | स्टॉप |
| thread · thread chart · palette | धागा · धागा चार्ट · पैलेट |
| hoop | हूप |
| hooping · multi-hooping | हूप स्थिति · मल्टी-हूपिंग |
| registration marks | रजिस्ट्रेशन मार्क |
| fabric · stabiliser (backing) · knockdown stitch | कपड़ा · स्टेबलाइज़र (बैकिंग) · नॉकडाउन स्टिच |
| tear-away / cut-away · topping | टियर-अवे / कट-अवे · टॉपिंग |
| backstitch · stem stitch · blanket stitch · basting | बैकस्टिच · स्टेम स्टिच · ब्लैंकेट स्टिच · कच्ची सिलाई |
| colourway · template | रंग संयोजन · टेम्पलेट |
| lettering · font · monogram · kerning · baseline | लेटरिंग · फ़ॉन्ट · मोनोग्राम · कर्निंग · बेसलाइन |
| digitize · auto-digitize · trace | पंचिंग · ऑटो पंचिंग · ट्रेस करना |
| object · shape · outline · hole | ऑब्जेक्ट · आकृति · रूपरेखा · छेद |
| point (node) · handle | पॉइंट · हैंडल |
| click (mouse) · tap (finger) | क्लिक · टैप |
| sewing order · travel run · entry / exit point | सिलाई क्रम · ट्रैवल रन · प्रवेश / निकास बिंदु |
| sew-out · simulator | टेस्ट सिलाई · सिम्युलेटर |
| machine file · export · import | मशीन फ़ाइल · एक्सपोर्ट · इम्पोर्ट |
| tracing image (backdrop) · canvas | ट्रेसिंग इमेज · कैनवास |
| density map | डेंसिटी मैप |
| free-standing lace (FSL) | फ़्री-स्टैंडिंग लेस (FSL) |
| frame (decorative) · element library | सजावटी फ़्रेम · एलिमेंट लाइब्रेरी |
| envelope · mirror · wreath (radial copies) · array | एनवेलप · मिरर · माला (गोल प्रतियाँ) · ऐरे |
| weld · subtract · intersect · divide | जोड़ें · घटाएँ · इंटरसेक्ट · विभाजित करें |
| linked copy · test swatch | लिंक की गई कॉपी · टेस्ट नमूना |
| redwork · branching | रेडवर्क · शाखा |

## Thai (ไทย, `th`)

Polite, neutral, no ending particles (ครับ/ค่ะ); buttons short ("บันทึก", "ยกเลิก"). Thai has
no spaces between words: a space separates phrases and sentences. Quotes “…”. Words of the Thai
embroidery trade (ฝีเข็ม, สะดึง, ตัดด้าย, ผ้ารองปัก); digitizing is **ตีลาย**.

| English | ไทย |
|---|---|
| embroidery / machine embroidery | งานปัก / งานปักด้วยจักร |
| design (the embroidery document) | ลายปัก |
| stitch / stitches | ฝีเข็ม |
| needle drop (needle point) | จุดแทงเข็ม |
| running stitch (run) | ฝีเข็มเดินเส้น |
| triple run (bean stitch) | เดินเส้นสามทับ |
| satin, satin column | ซาติน, แถบซาติน |
| satin border / satin line | ขอบซาติน / เส้นซาติน |
| fill (tatami) | ถมพื้น (ตาตามิ) |
| contour fill | ถมตามรูปทรง |
| motif fill / motif run | ถมลวดลาย / เส้นลวดลาย |
| stipple | ถมแบบคดเคี้ยว |
| cross-stitch | ครอสติช |
| open fill | ถมแบบโปร่ง |
| appliqué · placement line · tack-down · cover | ปะผ้า (แอปพลิเก) · เส้นวางตำแหน่ง · ฝีเข็มยึด · ฝีเข็มคลุม |
| underlay (centre run, edge run, zig-zag, double zig-zag) | รองพื้น (เส้นกลาง, เส้นขอบ, ซิกแซก, ซิกแซกคู่) |
| pull compensation / push compensation | ชดเชยการดึง / ชดเชยการดัน |
| density (stitch spacing / row spacing) | ความหนาแน่น (ระยะฝีเข็ม / ระยะแถว) |
| stitch length | ความยาวฝีเข็ม |
| short stitches | ฝีเข็มสั้น |
| split satin | ซาตินแบ่งช่วง |
| stagger | การเหลื่อม |
| lock stitch (tie-in / tie-off) | ฝีเข็มล็อก (ล็อกต้น / ล็อกปลาย) |
| jump | กระโดดเข็ม |
| trim (thread cut) | ตัดด้าย |
| colour change / thread change | เปลี่ยนสี |
| stop | หยุด |
| thread · thread chart · palette | ด้าย · ตารางสีด้าย · จานสี |
| hoop | สะดึง |
| hooping · multi-hooping | ตำแหน่งสะดึง · ปักหลายสะดึง |
| registration marks | เครื่องหมายจัดตำแหน่ง |
| fabric · stabiliser (backing) · knockdown stitch | ผ้า · ผ้ารองปัก · ฝีเข็มกดขน |
| tear-away / cut-away · topping | ผ้ารองแบบฉีก / แบบตัด · แผ่นคลุมหน้า |
| backstitch · stem stitch · blanket stitch · basting | ด้นถอยหลัง · ฝีเข็มก้านต้นไม้ · ฝีเข็มแบงเก็ต · การเนา |
| colourway · template | ชุดสี · เทมเพลต |
| lettering · font · monogram · kerning · baseline | ตัวอักษรปัก · ฟอนต์ · โมโนแกรม · ระยะห่างตัวอักษร · เส้นฐาน |
| digitize · auto-digitize · trace | ตีลาย · ตีลายอัตโนมัติ · ลอกลาย |
| object · shape · outline · hole | วัตถุ · รูปทรง · เส้นขอบ · รู |
| point (node) · handle | จุด · ที่จับ |
| click (mouse) · tap (finger) | คลิก · แตะ |
| sewing order · travel run · entry / exit point | ลำดับการปัก · เส้นเดินเชื่อม · จุดเข้า / จุดออก |
| sew-out · simulator | ปักทดสอบ · ตัวจำลองการปัก |
| machine file · export · import | ไฟล์จักรปัก · ส่งออก · นำเข้า |
| tracing image (backdrop) · canvas | ภาพต้นแบบ · พื้นที่ทำงาน |
| density map | แผนที่ความหนาแน่น |
| free-standing lace (FSL) | ลูกไม้ลอยตัว (FSL) |
| frame (decorative) · element library | กรอบตกแต่ง · คลังองค์ประกอบ |
| envelope · mirror · wreath (radial copies) · array | บิดรูปทรง · สะท้อน · พวงมาลัย (สำเนาเป็นวง) · อาร์เรย์ |
| weld · subtract · intersect · divide | รวม · ตัดออก · ส่วนที่ซ้อนกัน · แบ่ง |
| linked copy · test swatch | สำเนาที่ลิงก์ · ชิ้นทดสอบ |
| redwork · branching | เรดเวิร์ก · การแตกกิ่ง |

## Not translated yet

These still speak English in every beta language (they carry English and Turkish
texts of their own):

- engine messages: warnings show the translated summary or detail text (`warnings.codes` /
  `warnings.detail`) with the numbers read from the English message (`app/labels.ts`);
- PDF reports and contact sheets (`kasnak-report`; the request type allows `en` / `tr` only);
- names in bilingual data: element-library items and categories, monogram styles and thread
  names (`packages/elements`), product mock-up garments, placements and colours;
- the web personalisation mode (`apps/web/src/personalise/strings.ts`).
