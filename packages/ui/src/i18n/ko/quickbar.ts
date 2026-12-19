// Korean (beta, machine-translated) strings of quickbar/i18n.ts; same keys as quickbarEn, terms in docs/i18n-glossary.md.
import type { quickbarEn } from '../../quickbar/i18n';
import type { Localized } from '../en';

export const quickbarKo: Localized<typeof quickbarEn> = {
  zone: '빠른 작업',
  stitch: '스티치 종류: {{type}}',
  mixed: '혼합',
  thread: '실: {{name}}',
  threadMixed: '여러 실',
  editPoints: '점 편집',
  simplify: '경로 단순화',
  duplicate: '복제',
  more: '선택 항목 명령 더 보기…',
  scope: {
    chip: '선택 항목용',
    clear: '선택 항목용만이 아니라 모든 명령 보기',
  },
  settings: {
    title: '캔버스',
    quick: '선택 항목 위의 빠른 작업',
    quickHint: '스티치 종류, 실, 점 편집, 단순화, 복제, 더 보기를 선택 항목 위 막대에 표시합니다.',
  },
};
