// MA-15: crash screen, crash notice, Report a problem (German, beta).
import type { crashEn } from '../../crash/i18n';

export const crashDe: typeof crashEn = {
  fatal: {
    title: 'Kasnak ist auf ein Problem gestoßen',
    body: 'Ein Teil des Fensters funktioniert nicht mehr. Es wurde nichts irgendwohin gesendet.',
    keptDesktop: 'Ihre geöffneten Designs bleiben mit ihren ungespeicherten Änderungen in Kasnak erhalten und sind nach dem Neuladen wieder da.',
    keptWeb: 'Ungespeicherte Änderungen werden vor dem Neuladen gesichert, und Kasnak bietet an, sie wiederherzustellen.',
    reload: 'Neu laden',
  },
  notice: {
    text: 'Kasnak wurde beim letzten Mal unerwartet beendet.',
    showLogs: 'Protokolle anzeigen',
  },
  report: {
    action: 'Problem melden…',
    title: 'Problem melden',
    version: 'Version',
    system: 'System',
    include: 'Letztes Absturzprotokoll anhängen',
    showLog: 'Protokoll anzeigen',
    noLog: 'Es gibt kein Absturzprotokoll.',
    what: 'Was ist passiert?',
    whatPlaceholder: 'Was haben Sie gerade gemacht, und was ist schiefgegangen?',
    copy: 'Bericht kopieren',
    showFolder: 'Protokollordner anzeigen',
    openIssue: 'Issue-Seite öffnen',
    privacy: 'Kasnak sendet von sich aus nichts. „Issue-Seite öffnen“ öffnet GitHub in Ihrem Browser mit ausgefülltem Bericht; Sie entscheiden, ob Sie ihn absenden.',
    public: 'Die Issue-Seite ist öffentlich und erfordert ein GitHub-Konto. Sie können den Bericht auch kopieren und per E-Mail oder Nachricht senden.',
  },
};
