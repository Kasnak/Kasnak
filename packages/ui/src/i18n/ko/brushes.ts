// Korean (beta, machine-translated) strings of brushes/i18n.ts; same keys as brushesEn, terms in docs/i18n-glossary.md.
import type { brushesEn, brushHintsEn, brushToolsEn } from '../../brushes/i18n';
import type { Localized } from '../en';

export const brushToolsKo: Localized<typeof brushToolsEn> = {
  fillBrush: '채우기 브러시',
  smoothBrush: '다듬기 브러시',
  pathEraser: '경로 지우개',
  joinBrush: '연결 브러시',
};

export const brushHintsKo: Localized<typeof brushHintsEn> = {
  fillBrush: '현재 실로 채우기를 칠합니다 · 같은 실의 채우기에 닿으면 둘이 하나의 도형이 됩니다 · Alt+드래그: 그 채우기에서 지우기 · [ / ] 크기 변경',
  smoothBrush: '선택한 선이나 윤곽선을 따라 드래그하면 그 부분의 울퉁불퉁함이 사라집니다 · 뾰족한 모서리는 유지됩니다 · 선택이 없으면: 브러시 아래의 선 · [ / ] 크기 변경',
  pathEraser: '선택한 선을 가로질러 드래그하면 그 부분이 잘려 나갑니다(열린 끝은 유지) · 채우기에서는 홈을 냅니다 · 선택이 없으면: 브러시 아래의 대상 · [ / ] 크기 변경',
  joinBrush: '선택한 선들의 열린 끝에서 다른 끝으로 브러시를 그으면 연결됩니다 · 한 선의 한쪽 끝에서 반대쪽 끝으로 그으면 닫힙니다 · [ / ] 크기 변경',
};

export const brushesKo: Localized<typeof brushesEn> = {
  size: '크기',
  sizeHint: '브러시 지름입니다. [ 와 ] 로 작게 또는 크게 합니다.',
  strength: '강도',
  strengthHint: '울퉁불퉁함을 얼마나 없앨지 정합니다. 값이 클수록 더 큰 굴곡을 다듬습니다.',
  name: '칠한 채우기',
  nothing: '브러시 아래에 바꿀 대상이 없습니다. 먼저 선이나 윤곽선을 선택하거나, 그 위로 브러시를 지나가세요.',
  noEnds: '한 선의 열린 끝에서 다른 열린 끝으로 브러시를 그으세요.',
  noSmoother: '이 부분은 현재 강도로 다듬을 수 있는 만큼 매끄럽습니다. 더 큰 굴곡을 다듬으려면 강도를 높이세요.',
  cmd: {
    paint: '채우기 브러시',
    erase: '채우기 브러시로 지우기',
    smooth: '다듬기 브러시',
    cut: '경로 지우개',
  },
};
