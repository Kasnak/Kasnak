// Korean (beta, machine-translated) strings of functions/i18n.ts; same keys as layoutEn, terms in docs/i18n-glossary.md.
import type { layoutEn } from '../../functions/i18n';
import type { Localized } from '../en';

export const layoutKo: Localized<typeof layoutEn> = {
  fn: {
    none: '열린 기능이 없습니다.',
    close: '닫기',
    collapse: '기능 패널 숨기기',
    expandNamed: '“{{name}}” 표시',
    resize: '기능 패널 너비',
    underPanel: '선택 항목이 이 패널 아래에 있습니다.',
    moveView: '보기 이동',
  },
  props: {
    collapse: '속성 패널 숨기기',
    expand: '속성 패널 표시',
  },
  actions: {
    toggleProps: '속성 패널 표시/숨기기',
    toggleFn: '기능 패널 표시/숨기기',
  },
  groups: {
    stitch: '실 및 스티치',
    pullPush: '당김 및 밀림',
    advanced: '고급',
    effects: '효과',
    locks: '시작/끝 매듭',
  },
  header: {
    guide: '가이드: 표시만 하고 수놓지 않음',
    guideOff: '이 개체 수놓기(가이드 아님)',
  },
  bar: {
    label: '선택 항목 작업',
    linked: '연결된 복사본',
    linkedHint: '연결된 복사본의 설정 보기',
    motif: '모티프',
    envelope: '엔벨로프',
    envelopeHint: '모양에 맞춰 구부리기: 아치, 물결, 볼록…',
    needleLabel: '“{{name}}”의 바늘 위치',
    split: '여기서 나누기',
    pins: '핀',
    pinsHint: '바늘 위치에 실 자르기, 정지 또는 끝 매듭을 고정합니다',
  },
  transform: {
    label: '위치 및 크기',
    x: 'X(중심)',
    y: 'Y(중심)',
    wShort: '폭',
    hShort: '높이',
  },
  seq: {
    details: '선택 항목 자수 설정',
    none: '개체를 선택해 수놓는 방식을 정하세요: 다음 동작, 시작과 끝.',
    after: '다음 동작',
    entry: '시작 / 끝',
    pins: '기계 기능',
    unit: '분기 단위',
    chipOpen: '선택 항목에 자수 설정이 있습니다: 자수 순서 열기',
    chip: {
      trim: '실 자르기',
      travel: '이동 땀',
      stop: '정지',
      entry: '자체 시작 / 끝',
      pins_other: '기능 {{count}}개',
      unit: '분기 단위 {{n}}',
    },
  },
};
