// Korean (beta, machine-translated) strings of convert/i18n.ts; same keys as convertEn, terms in docs/i18n-glossary.md.
import type { Localized } from '../en';
import type { convertEn } from '../../convert/i18n';

export const convertKo: Localized<typeof convertEn> = {
  action: '개체로 변환…',
  title: '개체로 변환',
  intro: 'Kasnak이 기계 파일의 땀에서 새틴 컬럼, 채우기, 러닝 라인을 찾아냅니다. 그러면 크기를 바꾸고 수정할 수 있으며, 땀은 올바른 밀도로 다시 만들어집니다.',
  keep: '원래 땀은 삭제할 때까지 숨겨진 채로 디자인에 남아 있습니다.',
  scope: '변환 범위',
  scopeSelected: '선택 항목',
  scopeAll: '디자인 전체',
  before: '변환 전',
  after: '변환 후',
  found: '찾은 항목',
  rows: {
    satins: '새틴 컬럼',
    fills: '채우기',
    runs: '러닝 라인',
    triples: '3중 러닝',
    kept: '땀으로 유지',
  },
  dropped: '언더레이, 이동 땀, 매듭 땀 {{n}}땀은 제외합니다. Kasnak이 직접 만듭니다.',
  working: '땀을 읽는 중…',
  nothing: '변환할 것이 없습니다. 여기에 기계 파일의 땀이 없거나, 인식된 것이 없습니다.',
  failed: '땀을 읽을 수 없습니다: {{message}}',
  apply: '변환',
  cmd: '개체로 변환',
  done: '변환했습니다. 원래 땀은 개체 목록에 숨겨져 있습니다.',
};
