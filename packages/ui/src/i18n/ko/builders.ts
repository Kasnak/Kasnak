// Korean (beta, machine-translated) strings of builders/i18n.ts; same keys as buildersEn, terms in docs/i18n-glossary.md.
import type { buildersEn } from '../../builders/i18n';
import type { Localized } from '../en';

export const buildersKo: Localized<typeof buildersEn> = {
  pivot: '회전 중심: 드래그해 옮깁니다(점과 중심에 스냅됨) · 더블클릭: 가운데로 되돌리기',
  actions: {
    roundCorners: '모서리 둥글게…',
    transformAgain: '변형 반복',
    resetPivot: '회전 중심을 가운데로',
  },
  round: {
    title: '모서리 둥글게',
    radius: '반지름',
    radiusHint: '각 모서리는 양옆 변이 허용하는 만큼만 둥글어집니다.',
    style: '모서리 모양',
    round: '둥글게',
    inverted: '오목하게',
    chamfer: '모따기',
    count_other: '뾰족한 모서리 {{count}}개',
    none: '먼저 직선 변 사이에 뾰족한 모서리가 있는 도형을 선택하세요.',
  },
  hints: {
    shapeBuilder: '영역을 가로질러 드래그하면 하나의 도형으로 합쳐집니다 · Alt+드래그는 영역을 제거합니다 · 영역을 클릭하면 별도의 도형이 됩니다',
    shapeBuilderSelect: '겹치는 닫힌 도형을 두 개 이상 선택하세요(여기서 도형을 클릭해 추가)',
    shapeBuilderMany: '도형 빌더에 쓰기에는 도형이 너무 많습니다: 12개까지 선택하세요',
    select: '드래그로 이동(놓을 때 Ctrl: 복사본 남기기) · 둥근 핸들을 드래그해 회전(Shift = 15°, 놓을 때 Alt: 복사본 남기기) · 핸들을 클릭하면 회전 중심이 나타나며 원하는 곳으로 드래그할 수 있음 · Ctrl+Shift+D: 변형 반복',
    nodes: '점, 핸들 또는 윤곽선을 드래그 · 윤곽선을 클릭해 점 추가(Alt+클릭: 곡선) · 모서리 안쪽의 작은 핸들을 드래그해 둥글게(Shift = 0.5 mm 단위) · Delete로 삭제 · C 모서리/곡선 · 화살표로 미세 이동 · Alt = 스냅 끄기 · 끝나면 Esc 또는 Enter',
  },
  cmd: {
    merge: '영역 합치기',
    remove: '영역 제거',
    roundCorners: '모서리 둥글게',
    moveCopy: '복사본 이동',
    rotateCopy: '복사본 회전',
    again: '변형 반복',
  },
};
