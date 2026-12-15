// MA-15: crash screen, crash notice, Report a problem (French, beta).
import type { crashEn } from '../../crash/i18n';

export const crashFr: typeof crashEn = {
  fatal: {
    title: 'Kasnak a rencontré un problème',
    body: 'Une partie de la fenêtre a cessé de fonctionner. Rien n’a été envoyé nulle part.',
    keptDesktop: 'Vos motifs ouverts, avec leurs modifications non enregistrées, restent dans Kasnak et reviennent au rechargement.',
    keptWeb: 'Les modifications non enregistrées sont sauvegardées avant le rechargement, et Kasnak propose de les restaurer.',
    reload: 'Recharger',
  },
  notice: {
    text: 'Kasnak s’est fermé de façon inattendue la dernière fois.',
    showLogs: 'Afficher les journaux',
  },
  report: {
    action: 'Signaler un problème…',
    title: 'Signaler un problème',
    version: 'Version',
    system: 'Système',
    include: 'Joindre le dernier journal de plantage',
    showLog: 'Afficher le journal',
    noLog: 'Aucun journal de plantage.',
    what: 'Que s’est-il passé ?',
    whatPlaceholder: 'Que faisiez-vous, et qu’est-ce qui n’a pas marché ?',
    copy: 'Copier le rapport',
    showFolder: 'Afficher le dossier des journaux',
    openIssue: 'Ouvrir la page des tickets',
    privacy: 'Kasnak n’envoie rien de lui-même. « Ouvrir la page des tickets » ouvre GitHub dans votre navigateur avec le rapport rempli ; vous décidez de le publier ou non.',
    public: 'La page des tickets est publique et demande un compte GitHub. Vous pouvez aussi copier le rapport et l’envoyer par e-mail ou message.',
  },
};
