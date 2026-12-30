// Korean (beta, machine-translated) strings of i18n/touch.ts; same keys as touchEn, terms in docs/i18n-glossary.md.
import type { touchEn } from '../touch';
import type { Localized } from '../en';

export const touchKo: Localized<typeof touchEn> = {
  'shell.quick.hint': '빠른 실행 막대 끝의 + 또는 명령 팔레트의 고정 버튼으로 명령을 고정하세요.',
  'shell.keys.editHint': '단축키를 탭하면 바꿀 수 있습니다. 변경 내용은 메뉴와 명령 팔레트 등 모든 곳에 바로 적용됩니다.',
  'shell.history.empty': '변경할 때마다 여기에 표시됩니다. 단계를 탭하면 그 시점으로 돌아갑니다.',
  'shell.image.mode': '탭하면 만들 것',
  'shell.image.cropHint': '틀이나 핸들을 드래그해 조정하세요. 안쪽 부분만 자수가 됩니다.',
  'shell.help.topics.select.how':
    '개체를 탭해 선택합니다. 빈 곳을 드래그하면 여러 개를 선택합니다.\n선택 항목 안을 드래그하면 이동합니다.\n모서리 핸들을 드래그하면 비율대로 크기 조정, 옆 핸들은 늘이기, 둥근 핸들은 회전입니다.\n개체를 두 번 탭하면 형태를 변경합니다. 길게 누르면 메뉴가 열립니다.',
  'shell.help.topics.hand.how': '드래그해서 화면을 이동합니다.\n어떤 도구에서든 두 손가락으로 드래그하면 화면이 이동하고, 핀치하면 확대/축소됩니다.',
  'shell.help.topics.rect.how': '드래그해서 그립니다.\n한 번 탭하면 30 mm 정사각형을 놓습니다.',
  'shell.help.topics.ellipse.how': '드래그해서 그립니다.\n한 번 탭하면 30 mm 원을 놓습니다.',
  'shell.help.topics.polygon.how': '옵션 칩에서 변의 수를 정합니다.\n드래그해서 그립니다.',
  'shell.help.topics.star.how': '옵션 칩에서 꼭짓점 수를 정합니다.\n드래그해서 그립니다.',
  'shell.help.topics.line.how':
    '탭해서 점을 하나씩 놓습니다. 다음 점을 모서리로 할지 곡선으로 할지는 옵션 칩에서 고릅니다. 점을 놓으면서 드래그하면 곡선 핸들이 생깁니다.\n완료 버튼으로 열린 선을 끝내고, 첫 점을 탭하면 도형이 닫힙니다.\n실행 취소 버튼은 마지막 점을 되돌립니다.',
  'shell.help.topics.pen.how':
    '탭하면 모서리, 누른 채 드래그하면 매끄러운 곡선입니다.\n첫 점을 탭하면 도형이 닫히고, 완료 버튼은 열린 경로를 끝냅니다.\n실행 취소 버튼은 마지막 점을 되돌립니다.',
  'shell.help.topics.satin.how':
    '컬럼 가운데를 따라 점을 탭합니다. 다음 점을 모서리로 할지 곡선으로 할지는 옵션 칩에서 고릅니다.\n완료 버튼으로 끝내고, 첫 점을 탭하면 새틴 테두리 고리가 됩니다.\n폭은 옵션 칩이나 속성 패널에서 바꿉니다.',
  'shell.help.topics.text.how': '텍스트를 놓을 곳을 탭한 뒤 속성 패널의 텍스트 필드에 입력합니다.\n글꼴, 높이, 직선 또는 호 기준선도 거기서 고릅니다.',
  'shell.help.topics.nodes.how':
    '점이나 핸들을 드래그하고, 윤곽선을 드래그하면 구부러집니다.\n윤곽선을 탭하면 점이 추가됩니다. 점을 길게 누르면 모서리, 곡선, 삭제 메뉴가 열립니다.\n끝나면 완료 버튼을 탭하세요.',
  'shell.help.topics.column.how':
    '한쪽의 점을 탭한 다음 반대쪽의 짝이 되는 점을 탭하고, 이렇게 계속합니다.\n드래그하면 곡선이 되며, 실행 취소 버튼은 마지막 점을 되돌립니다.\n완료 버튼으로 끝냅니다.',
  'shell.help.topics.hole.how': '닫힌 채우기를 선택한 다음 그 안에 구멍을 그립니다(탭은 모서리, 드래그는 곡선).\n첫 점을 탭하면 구멍이 닫힙니다.',
  'shell.help.topics.manual.how': '바늘땀 위치를 하나씩 탭합니다. 너무 길거나 짧은 땀은 라벨이 경고합니다.\n실행 취소 버튼은 마지막 점을 되돌립니다.\n완료 버튼으로 끝냅니다.',
  'shell.help.topics.region.how': '밑그림 이미지의 색 영역 안을 탭합니다.\n옵션 칩의 색상 허용 범위가 얼마나 비슷한 색까지 포함할지 정합니다.',
  'shell.help.topics.closedShape.how':
    '탭해서 점을 하나씩 놓습니다. 다음 점을 모서리로 할지 곡선으로 할지는 옵션 칩에서 고르고, 드래그하면 곡선 핸들이 생깁니다.\n첫 점을 탭하면 도형이 닫힙니다.\n실행 취소 버튼은 마지막 점을 되돌립니다.',
  'shell.help.topics.openShape.how':
    '탭해서 점을 하나씩 놓습니다. 다음 점을 모서리로 할지 곡선으로 할지는 옵션 칩에서 고릅니다.\n완료 버튼으로 끝냅니다.\n실행 취소 버튼은 마지막 점을 되돌립니다.',
  'shell.help.topics.sequence.how': '카드를 길게 누른 다음 드래그해 순서를 바꾸고, 카드를 탭하면 개체가 선택됩니다.\n자동 순서는 색상을 묶어 색상 변경과 실 자르기를 줄입니다.',
  'shell.help.topics.simulator.how': '재생 버튼으로 재생하고 일시 정지합니다. 슬라이더를 드래그하면 원하는 땀으로 이동합니다.\n색상 변경에서 재생이 멈추면 계속 버튼을 탭하세요.',
  'shell.help.topics.history.how': '단계를 탭하면 그 시점으로 돌아가거나(반복 실행 취소) 다시 앞으로 갑니다(다시 실행).\n되돌아간 뒤 새로 변경하면 회색 단계는 사라집니다.',
  'prod.harmony.footer': '실을 탭하면 팔레트에 추가됩니다.',
  'lettering.letters.none': '글자를 탭하세요',
  'lettering.envelope.hint': '개체를 원하는 모양으로 구부립니다. 모양을 탭해 적용한 뒤 캔버스에서 점을 드래그해 조정합니다.',
  'lettering.chars.hint': '문자를 탭하면 텍스트 커서 위치에 넣습니다.',
  'decor.fill.linesNotHere': '가이드 곡선과 분할선은 채우기에 그립니다. 채우기를 탭하세요.',
  'elements.keys.hint': '키를 누르면 요소가 삽입되고, 다시 누르면 다음 요소가 그 옆에 놓입니다. 키는 단축키 사용자 지정에서 바꿀 수 있습니다.',
  'shortcuts.panKeys': 'Space + 드래그 · 두 손가락으로 드래그',
  'shortcuts.zoomKeys': '두 손가락으로 핀치',
  'shortcuts.finishKeys': 'Enter · 두 번 탭',
  'tools.pointCurveHint': '다음에 놓는 점부터 곡선 점이 됩니다.',
  'tools.regionOutside': '밑그림 이미지 안을 탭하세요.',
  'hints.fillBrush': '현재 실로 채우기를 칠합니다 · 같은 실의 채우기에 닿으면 둘이 하나의 도형이 됩니다',
  'hints.smoothBrush': '선택한 선이나 윤곽선을 따라 드래그하면 그 부분의 울퉁불퉁함이 사라집니다 · 뾰족한 모서리는 유지됩니다 · 선택이 없으면: 브러시 아래의 선',
  'hints.pathEraser': '선택한 선을 가로질러 드래그하면 그 부분이 잘려 나갑니다(열린 끝은 유지) · 채우기에서는 홈을 냅니다 · 선택이 없으면: 브러시 아래의 대상',
  'hints.joinBrush': '선택한 선들의 열린 끝에서 다른 끝으로 브러시를 그으면 연결됩니다 · 한 선의 한쪽 끝에서 반대쪽 끝으로 그으면 닫힙니다',
  'finalLook.panHint': '핀치해 확대/축소하고, 배경을 드래그해 둘러보세요.',
  'backdrop.lockedHint': '잠김: 탭은 디자인에 적용됩니다.',
  'palette.applyHint': '실을 탭하면 선택 항목과 새 개체에 사용합니다.',
  'palette.newHint': '실을 탭하면 새 개체에 사용합니다.',
  'digitize.trace.stitchPreviewHints.closing': '그리는 동안에는 윤곽선만 보입니다. 첫 점에 손을 대면 닫힌 도형의 땀이 나타납니다.',
  'digitize.trace.tipDrag': '점을 놓을 때 누른 채 드래그하면 곡선 핸들을 당깁니다.',
  'digitize.trace.tipFree': 'Alt나 Ctrl을 누르고 있으면 스냅 없이 점을 놓습니다(Alt+탭은 곡선 점도 만듭니다).',
  'digitize.trace.tipUndo': '실행 취소 버튼은 마지막 점을 되돌립니다.',
  'digitize.trace.close': '탭해 닫기',
  'designPoints.pointHint': '캔버스에서 점을 탭하거나 X와 Y를 입력하세요.',
  'designPoints.pickStartHint': '디자인을 시작할 곳을 캔버스에서 탭하세요.',
  'designPoints.pickEndHint': '디자인을 끝낼 곳을 캔버스에서 탭하세요.',
  'arr.actions.clickOrder': '탭 순서로 수놓기…',
  'arr.actions.clickOrderApply': '탭 순서 적용',
  'arr.actions.clickOrderCancel': '탭 순서 취소',
  'arr.cmd.clickOrder': '탭 순서로 수놓기',
  'arr.clickOrder.start': '탭 순서',
  'arr.clickOrder.undo': '마지막 탭 취소',
  'arr.clickOrder.badge': '{{n}}번째 탭.',
};
