// Japanese (beta, machine-translated) strings of i18n/touch.ts; same keys as touchEn, terms in docs/i18n-glossary.md.
import type { touchEn } from '../touch';
import type { Localized } from '../en';

export const touchJa: Localized<typeof touchEn> = {
  'shell.quick.hint': 'コマンドは、クイックバー末尾の＋、またはコマンドパレットのピンボタンでピン留めできます。',
  'shell.keys.editHint': 'ショートカットをタップして変更します。変更はすぐに、メニューとコマンドパレットのすべてに反映されます。',
  'shell.history.empty': '行った変更はすべてここに表示されます。ステップをタップするとその時点に戻ります。',
  'shell.image.mode': 'タップで作成',
  'shell.image.cropHint': '枠またはハンドルをドラッグします。内側の部分だけが刺しゅうになります。',
  'shell.help.topics.select.how':
    'オブジェクトをタップして選択します。何もない所をドラッグすると、複数のオブジェクトを選択します。\n選択範囲の内側をドラッグすると移動します。\n角のハンドルをドラッグで拡大縮小（縦横比を保持）、辺のハンドルで伸縮、丸いハンドルで回転します。\nオブジェクトを2回タップすると形を編集できます。長押しするとメニューが開きます。',
  'shell.help.topics.hand.how': 'ドラッグして表示を移動します。\nどのツールでも、2本指でドラッグすると表示を移動し、ピンチでズームします。',
  'shell.help.topics.rect.how': 'ドラッグして描きます。\n1回タップすると30 mm の正方形を置きます。',
  'shell.help.topics.ellipse.how': 'ドラッグして描きます。\n1回タップすると30 mm の円を置きます。',
  'shell.help.topics.polygon.how': 'オプション欄で辺の数を設定します。\nドラッグして描きます。',
  'shell.help.topics.star.how': 'オプション欄で頂点の数を設定します。\nドラッグして描きます。',
  'shell.help.topics.line.how':
    'タップしてポイントを1つずつ置きます。次のポイントを「角」にするか「曲線」にするかは、オプション欄で選びます。置きながらドラッグすると曲線ハンドルを引き出せます。\n「完了」で開いた線を終了し、最初のポイントをタップすると形が閉じます。\n「元に戻す」で最後のポイントを取り消します。',
  'shell.help.topics.pen.how':
    'タップで角、押したままドラッグでなめらかな曲線を描きます。\n最初のポイントをタップすると形が閉じ、「完了」で開いたパスを終了します。\n「元に戻す」で最後のポイントを取り消します。',
  'shell.help.topics.satin.how':
    'コラムの中央に沿ってポイントをタップします。次のポイントを「角」にするか「曲線」にするかは、オプション欄で選びます。\n「完了」で終了し、最初のポイントをタップするとサテン縁取りのループになります。\n幅はオプション欄またはプロパティパネルで変更します。',
  'shell.help.topics.text.how': 'テキストを置きたい場所をタップし、プロパティパネルのテキスト欄に入力します。\nフォント、高さ、直線または円弧のベースラインもそこで選びます。',
  'shell.help.topics.nodes.how':
    'ポイントやハンドルをドラッグします。輪郭をドラッグすると曲げられます。\n輪郭をタップするとポイントを追加します。ポイントを長押しすると、角、曲線、削除のメニューが開きます。\n終わったら「完了」をタップします。',
  'shell.help.topics.column.how':
    '片側のポイントをタップし、次に反対側の対応するポイントをタップし、これを繰り返します。\nドラッグで曲線になります。「元に戻す」で最後のポイントを取り消します。\n「完了」で終了します。',
  'shell.help.topics.hole.how': '閉じたフィルを選択し、その内側に穴を描きます（タップで角、ドラッグで曲線）。\n最初のポイントをタップすると穴が閉じます。',
  'shell.help.topics.manual.how':
    '針落ち点を1つずつタップします。長すぎる針目や短すぎる針目はラベルで警告されます。\n「元に戻す」で最後のポイントを取り消します。\n「完了」で終了します。',
  'shell.help.topics.region.how': '下絵の色の領域の内側をタップします。\nオプション欄の「色の許容範囲」で、どこまで似た色を含めるかを決めます。',
  'shell.help.topics.closedShape.how':
    'タップしてポイントを1つずつ置きます。次のポイントを「角」にするか「曲線」にするかは、オプション欄で選びます。ドラッグで曲線ハンドルを引き出します。\n最初のポイントをタップすると形が閉じます。\n「元に戻す」で最後のポイントを取り消します。',
  'shell.help.topics.openShape.how':
    'タップしてポイントを1つずつ置きます。次のポイントを「角」にするか「曲線」にするかは、オプション欄で選びます。\n「完了」で終了します。\n「元に戻す」で最後のポイントを取り消します。',
  'shell.help.topics.sequence.how': 'カードを長押ししてからドラッグすると順序が変わり、カードをタップするとオブジェクトを選択します。\n自動縫い順は色をまとめて、色替えと糸切りを減らします。',
  'shell.help.topics.simulator.how': '「再生」で再生と一時停止をします。スライダーをドラッグすると、どのステッチにも移動できます。\n色替えで再生が止まるので、「続行」をタップしてください。',
  'shell.help.topics.history.how': 'ステップをタップすると、その時点に戻る（元に戻すの繰り返し）か、また進みます（やり直し）。\n戻った後に新しい変更をすると、グレーのステップは消えます。',
  'prod.harmony.footer': '糸をタップするとパレットに追加します。',
  'lettering.letters.none': '文字をタップしてください',
  'lettering.envelope.hint': 'オブジェクトを形に合わせて曲げます。形をタップすると適用します。その後キャンバス上でポイントをドラッグします。',
  'lettering.chars.hint': '文字をタップすると、テキストカーソルの位置に挿入します。',
  'decor.fill.linesNotHere': 'ガイド曲線と分割線はフィルに描きます。フィルをタップしてください。',
  'elements.keys.hint': 'キーを押すと、素材を挿入します。もう一度押すと、次の素材をその隣に配置します。キーは「ショートカットをカスタマイズ」で変更できます。',
  'shortcuts.panKeys': 'Space + ドラッグ · 2本指でドラッグ',
  'shortcuts.zoomKeys': '2本指でピンチ',
  'shortcuts.finishKeys': 'Enter · ダブルタップ',
  'tools.pointCurveHint': '次に置くポイントから曲線ポイントになります。',
  'tools.regionOutside': '下絵の内側をタップしてください。',
  'hints.fillBrush': 'アクティブな糸でフィルを描きます · 同じ糸のフィルに触れると両方が1つの図形になります',
  'hints.smoothBrush': '選択した線や輪郭に沿ってドラッグすると、その部分のガタつきを取ります · 鋭い角は残ります · 何も選択していない場合：ブラシの下の線',
  'hints.pathEraser': '選択した線の上をドラッグすると、その部分を切り取ります（開いた端は残ります） · フィルでは切り込みを入れます · 何も選択していない場合：ブラシの下にあるもの',
  'hints.joinBrush': '選択した線の開いた端から別の開いた端までなぞると連結します · 1本の線の端からもう一方の端までなぞると閉じます',
  'finalLook.panHint': 'ピンチでズーム、背景をドラッグして見回せます。',
  'backdrop.lockedHint': 'ロック中：タップはデザインに対して行われます。',
  'palette.applyHint': '糸をタップすると、選択範囲と新しいオブジェクトに使います。',
  'palette.newHint': '糸をタップすると、新しいオブジェクトに使います。',
  'digitize.trace.stitchPreviewHints.closing': '描画中は輪郭だけを表示します。最初のポイントに触れると、閉じた図形のステッチが表示されます。',
  'digitize.trace.tipDrag': 'ポイントを置くときにそのままドラッグすると、曲線ハンドルを引き出せます。',
  'digitize.trace.tipFree': 'Alt か Ctrl を押したままにすると、スナップせずにポイントを置けます（Alt+タップでは曲線ポイントにもなります）。',
  'digitize.trace.tipUndo': '「元に戻す」で最後のポイントを取り消します。',
  'digitize.trace.close': 'タップで閉じる',
  'designPoints.pointHint': 'キャンバス上の点をタップするか、X と Y を入力します。',
  'designPoints.pickStartHint': 'デザインを縫い始める位置をキャンバス上でタップしてください。',
  'designPoints.pickEndHint': 'デザインを縫い終える位置をキャンバス上でタップしてください。',
  'arr.actions.clickOrder': 'タップ順に縫う…',
  'arr.actions.clickOrderApply': 'タップ順を適用',
  'arr.actions.clickOrderCancel': 'タップ順をキャンセル',
  'arr.cmd.clickOrder': 'タップ順に縫う',
  'arr.clickOrder.start': 'タップ順',
  'arr.clickOrder.undo': '最後のタップを取り消す',
  'arr.clickOrder.badge': '{{n}}番目にタップ。',
};
