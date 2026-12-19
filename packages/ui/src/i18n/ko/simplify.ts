// Korean (beta, machine-translated) strings of simplify/i18n.ts; same keys as simplifyEn, terms in docs/i18n-glossary.md.
import type { simplifyEn } from '../../simplify/i18n';
import type { Localized } from '../en';

export const simplifyKo: Localized<typeof simplifyEn> = {
  action: '더 빠르게 수놓기…',
  title: '더 빠르게 수놓기',
  intro: '실은 줄이고, 아주 작은 디테일은 없애고, 실 자르기는 줄입니다. 적용하기 전에 무엇이 바뀌는지 합계로 보여 줍니다.',
  threads: '실 합치기',
  threadsHint: '가장 비슷한 실끼리 합쳐 이 개수만 남깁니다.',
  threadsLeft: '남길 실',
  details: '작은 디테일 제거',
  detailsHint: '가로세로 모두 이보다 작은 도형은 빼 버립니다.',
  detailsSize: '이보다 작음',
  connect: '틈을 건너 수놓기',
  connectHint: '같은 실의 틈이 이 길이 이하이면 실을 자르지 않고 건너서 수놓습니다.',
  connectSize: '틈 최대',
  group: '실마다 한 번에 수놓기',
  groupHint: '한 실의 모든 부분을 함께 수놓되, 위에 있는 것은 계속 위에 둡니다.',
  unite: '같은 실의 맞닿은 도형 합치기',
  uniteNone: '안 함',
  uniteSame: '같은 스티치',
  uniteAll: '전체',
  totals: '전 → 후',
  rows: {
    threads: '실',
    colorChanges: '색상 변경',
    trims: '실 자르기',
    stitches: '땀 수',
    time: '자수 시간',
  },
  working: '합계를 계산하는 중…',
  nothing: '이 설정으로는 바뀌는 것이 없습니다.',
  failed: '합계를 계산하지 못했습니다: {{message}}',
  apply: '적용',
  cmd: '더 빠르게 수놓기',
};
