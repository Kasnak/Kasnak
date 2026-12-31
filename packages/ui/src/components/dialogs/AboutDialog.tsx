// ui-fn (arrange/digitize), D-65: Help ▸ About Kasnak — version, build date (local time), commit
// ("+" = built from uncommitted changes), licence, website, and Copy for bug reports. Also the
// version line of the Settings footer.

import { useTranslation } from 'react-i18next';
import { Copy, ExternalLink } from 'lucide-react';
import { useController } from '../../app/context';
import { buildReport, builtText, LICENCE, PRIVACY, shownBuild, SOURCE, versionLine, WEBSITE } from '../../app/buildInfo';
import { Modal } from '../common/Modal';
import { Logo } from '../shell/Logo';

export function AboutDialog({ onClose }: { onClose: () => void }) {
  const { t, i18n } = useTranslation();
  const c = useController();
  const b = shownBuild(c.root.host);
  const built = builtText(b.built, i18n.language);
  const copy = () => {
    const ua = typeof navigator !== 'undefined' ? navigator.userAgent : '';
    void c.copyText(buildReport(b, c.engine.platform, i18n.language, ua));
  };
  return (
    <Modal
      open
      onClose={onClose}
      title={t('about.title')}
      size="sm"
      footer={
        <>
          <button type="button" className="k-btn ghost" title={t('about.copyHint')} onClick={copy}>
            <Copy size={15} aria-hidden /> {t('about.copy')}
          </button>
          <button type="button" className="k-btn primary" autoFocus onClick={onClose}>
            {t('common.close')}
          </button>
        </>
      }
    >
      <div className="k-about">
        <div className="k-about-head">
          <Logo />
          <p className="k-about-tagline">{t('about.tagline')}</p>
        </div>
        <dl className="k-about-facts">
          <div>
            <dt>{t('about.version')}</dt>
            <dd data-testid="about-version">{b.version}</dd>
          </div>
          <div>
            <dt>{t('about.built')}</dt>
            <dd>{built ?? t('about.unknown')}</dd>
          </div>
          <div>
            <dt>{t('about.commit')}</dt>
            <dd>
              <code>{b.dev ? 'dev' : `${b.commit}${b.dirty ? '+' : ''}`}</code>
              {b.dev && <span className="k-muted"> · {t('about.dev')}</span>}
              {b.dirty && <span className="k-muted"> · {t('about.uncommitted')}</span>}
            </dd>
          </div>
          <div>
            <dt>{t('about.licence')}</dt>
            <dd>{LICENCE}</dd>
          </div>
          <div>
            <dt>{t('about.website')}</dt>
            <dd>
              <button type="button" className="k-link-btn" onClick={() => void c.engine.host.openUrl(WEBSITE).catch(() => undefined)}>
                kasnak.org <ExternalLink size={12} aria-hidden />
              </button>
            </dd>
          </div>
          <div>
            <dt>{t('about.privacy')}</dt>
            <dd>
              <button type="button" className="k-link-btn" onClick={() => void c.engine.host.openUrl(PRIVACY).catch(() => undefined)}>
                kasnak.org/privacy <ExternalLink size={12} aria-hidden />
              </button>
            </dd>
          </div>
          <div>
            <dt>{t('about.source')}</dt>
            <dd>
              <button type="button" className="k-link-btn" onClick={() => void c.engine.host.openUrl(SOURCE).catch(() => undefined)}>
                github.com/Kasnak/Kasnak <ExternalLink size={12} aria-hidden />
              </button>
            </dd>
          </div>
        </dl>
      </div>
    </Modal>
  );
}

/** The Settings footer: "Kasnak 0.2.0 · dd8fa8b" and the way to About. */
export function VersionFooter() {
  const { t } = useTranslation();
  const c = useController();
  const b = shownBuild(c.root.host);
  return (
    <span className="k-settings-version">
      <span className="k-muted">{t('about.footer', { version: versionLine(b) })}</span>
      <button type="button" className="k-link-btn" onClick={() => c.openDialog({ kind: 'about' })}>
        {t('menu.about')}
      </button>
    </span>
  );
}
