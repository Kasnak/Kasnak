// Korean (beta, machine-translated) strings of comments/i18n.ts; same keys as commentsEn, terms in docs/i18n-glossary.md.
import type { commentsEn } from '../../comments/i18n';
import type { Localized } from '../en';

export const commentsKo: Localized<typeof commentsEn> = {
  title: '댓글',
  hint: '클릭해 댓글을 고정합니다 · 개체 위에 두면 그 개체에 붙어 함께 움직입니다 · 핀을 드래그해 옮깁니다',
  pin: '댓글 {{n}}',
  assistant: 'AI 도우미',
  placeholder: '나를 위한 메모나 AI 도우미에게 남길 말…',
  text: '댓글 내용',
  keys: 'Enter 저장 · Shift+Enter 줄 바꿈 · Esc 취소',
  attachedTo: '연결 대상: {{name}}',
  save: '저장',
  resolve: '해결',
  reopen: '다시 열기',
  delete: '삭제',
  button_other: '열린 댓글 {{count}}개, 목록 보기',
  showPins: '캔버스에 표시',
  filter: '표시할 댓글',
  filters: {
    open: '열림',
    resolved: '해결됨',
    all: '전체',
  },
  empty: {
    open: '열린 댓글이 없습니다.',
    resolved: '해결된 댓글이 없습니다.',
    all: '아직 댓글이 없습니다.',
  },
  cmd: {
    add: '댓글 추가',
    edit: '댓글 편집',
    move: '댓글 이동',
    attach: '댓글 연결',
    detach: '댓글 연결 해제',
    resolve: '댓글 해결',
    reopen: '댓글 다시 열기',
    delete: '댓글 삭제',
    change: '댓글 변경',
  },
  actions: {
    show: '댓글 표시/숨기기',
  },
};
