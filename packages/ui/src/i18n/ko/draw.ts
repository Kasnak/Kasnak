// Korean (beta, machine-translated) strings of draw/i18n.ts; same keys as drawEn, terms in docs/i18n-glossary.md.
import type { drawEn } from '../../draw/i18n';
import type { Localized } from '../en';

export const drawKo: Localized<typeof drawEn> = {
  snap: {
    anchor: '기준점',
    centre: '중심',
    intersection: '교차점',
    onPath: '경로 위',
    align: '정렬',
  },
  actions: {
    smartGuides: '스마트 가이드',
    pen: '펜',
    addPoint: '점 추가',
    deletePoint: '점 삭제',
    convertPoint: '점 변환',
  },
  flyout: {
    title: '펜 및 점 도구',
    open: '펜 도구 더 보기(길게 누르기, 오른쪽 클릭 또는 →)',
  },
  hints: {
    pen: '클릭: 모서리 · 오른쪽 클릭: 곡선 점(자동) · 드래그: 부드러운 곡선 · Alt+드래그: 핸들 하나(모서리) · Shift = 0/45/90° · 첫 점을 클릭하면 닫힘 · 선택한 선의 끝을 클릭하면 연결 · Enter로 완료',
    addPoint: '윤곽선을 클릭하면 그 자리에 점을 추가합니다(모양은 그대로)',
    deletePoint: '점을 클릭하면 삭제합니다(모양이 유지되도록 곡선을 다시 맞춤)',
    convertPoint: '점 클릭: 모서리 ↔ 부드러운 점 · 점 드래그: 새 대칭 핸들 · 핸들 드래그: 그 핸들만 이동(모서리)',
  },
  cmd: {
    join: '선 연결',
    close: '선 닫기',
  },
};
