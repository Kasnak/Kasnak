// MA-15: crash screen, crash notice, Report a problem (Spanish, beta).
import type { crashEn } from '../../crash/i18n';

export const crashEs: typeof crashEn = {
  fatal: {
    title: 'Kasnak ha tenido un problema',
    body: 'Una parte de la ventana ha dejado de funcionar. No se ha enviado nada a ninguna parte.',
    keptDesktop: 'Tus diseños abiertos, con sus cambios sin guardar, siguen en Kasnak y vuelven al recargar.',
    keptWeb: 'Los cambios sin guardar se guardan antes de recargar, y Kasnak ofrece restaurarlos.',
    reload: 'Recargar',
  },
  notice: {
    text: 'Kasnak se cerró de forma inesperada la última vez.',
    showLogs: 'Mostrar registros',
  },
  report: {
    action: 'Informar de un problema…',
    title: 'Informar de un problema',
    version: 'Versión',
    system: 'Sistema',
    include: 'Incluir el último registro de fallo',
    showLog: 'Mostrar el registro',
    noLog: 'No hay ningún registro de fallo.',
    what: '¿Qué ha pasado?',
    whatPlaceholder: '¿Qué estabas haciendo y qué salió mal?',
    copy: 'Copiar informe',
    showFolder: 'Mostrar carpeta de registros',
    openIssue: 'Abrir página de incidencias',
    privacy: 'Kasnak no envía nada por sí mismo. «Abrir página de incidencias» abre GitHub en tu navegador con el informe rellenado; tú decides si publicarlo.',
    public: 'La página de incidencias es pública y requiere una cuenta de GitHub. También puedes copiar el informe y enviarlo por correo o mensaje.',
  },
};
