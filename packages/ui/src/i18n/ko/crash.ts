// Korean (beta, machine-translated) strings of crash/i18n.ts; same keys as crashEn, terms in docs/i18n-glossary.md.
import type { crashEn } from '../../crash/i18n';
import type { Localized } from '../en';

export const crashKo: Localized<typeof crashEn> = {
  fatal: {
    title: 'Kasnak에 문제가 발생했습니다',
    body: '창의 일부가 작동을 멈췄습니다. 어디에도 아무것도 전송되지 않았습니다.',
    keptDesktop: '열려 있던 디자인과 저장하지 않은 변경 사항은 Kasnak이 보관하며, 다시 불러오면 돌아옵니다.',
    keptWeb: '다시 불러오기 전에 저장하지 않은 변경 사항이 보관되며, Kasnak이 복원을 제안합니다.',
    reload: '다시 불러오기',
  },
  notice: {
    text: '지난번에 Kasnak이 예기치 않게 종료되었습니다.',
    showLogs: '로그 보기',
  },
  report: {
    action: '문제 신고…',
    title: '문제 신고',
    version: '버전',
    system: '시스템',
    include: '마지막 충돌 로그 포함',
    showLog: '로그 보기',
    noLog: '충돌 로그가 없습니다.',
    what: '무슨 일이 있었나요?',
    whatPlaceholder: '무엇을 하던 중이었고, 무엇이 잘못되었나요?',
    copy: '보고서 복사',
    showFolder: '로그 폴더 열기',
    openIssue: '이슈 페이지 열기',
    privacy: 'Kasnak은 스스로 아무것도 보내지 않습니다. “이슈 페이지 열기”를 누르면 보고서가 채워진 GitHub 페이지가 브라우저에서 열리며, 게시할지는 직접 결정합니다.',
    public: '이슈 페이지는 공개되며 GitHub 계정이 필요합니다. 보고서를 복사해 이메일이나 메시지로 보낼 수도 있습니다.',
  },
};
