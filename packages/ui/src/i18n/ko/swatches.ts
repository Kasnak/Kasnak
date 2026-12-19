// Korean (beta, machine-translated) strings of swatches/i18n.ts; same keys as swatchesEn, terms in docs/i18n-glossary.md.
import type { swatchesEn } from '../../swatches/i18n';
import type { Localized } from '../en';

export const swatchesKo: Localized<typeof swatchesEn> = {
  action: '시험 견본…',
  title: '시험 견본',
  intro: '선택한 개체를 격자로 복사하고, 설정 하나를 한 값에서 다른 값까지 단계별로 바꾸어 각 견본에 값을 표시합니다. 시험 자수를 해 보고 가장 좋은 것을 고르세요.',
  setting: '설정',
  params: {
    spacing: '밀도(간격)',
    stitch_length: '땀 길이',
    pull_comp: '당김 보정',
    width: '폭',
    angle: '각도',
    lean: '기울기',
  },
  from: '시작',
  to: '끝',
  steps: '견본 수',
  labels: '각 견본에 값 표시',
  count_other: '견본 {{count}}개, 한 줄에 {{columns}}개를 만듭니다.',
  make: '만들기',
  selectOne: '먼저 개체 하나를 선택하세요.',
  none: '이 스티치 종류에는 시험할 설정이 없습니다.',
  failed: '견본을 만들지 못했습니다: {{message}}',
  cmd: '시험 견본',
};
