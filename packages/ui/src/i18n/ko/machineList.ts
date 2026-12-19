// Korean (beta, machine-translated) strings of machines/i18n.ts; same keys as machineListEn, terms in docs/i18n-glossary.md.
import type { machineListEn } from '../../machines/i18n';
import type { Localized } from '../en';

export const machineListKo: Localized<typeof machineListEn> = {
  search: '기계 검색',
  searchPlaceholder: '브랜드 또는 모델, 예: PE800',
  generic: '모든 기계, 파일 형식별',
  class: {
    home: '가정용',
    'home-multi': '가정용 다침',
    commercial: '상업용',
    industrial: '산업용',
    other: '기타',
  },
  largest: '최대 {{size}}',
  heads_other: '{{count}}헤드',
  models_other: '모델 {{count}}개',
  none: '“{{query}}”에 맞는 기계가 없습니다.',
  findModel: '브랜드와 모델로 내 기계 찾기',
  customHoop: '사용자 자수틀…',
  round: '원형',
  diameter: '지름',
  editHoop: '자수틀 편집',
  editHoopNamed: '자수틀 {{name}} 편집',
  saveHoop: '자수틀 저장',
  unverified: '미확인',
  hoopIncluded: '기계에 기본 포함',
  hoopOptional: '별도 판매',
  hoopLegacy: '이전 크기(미확인)',
  sewingField: '최대 {{size}}까지 수놓습니다.',
  turnHoop: '자수틀 90° 돌리기',
  preset: '시작 크기',
  presetCustom: '직접 정한 크기',
};
