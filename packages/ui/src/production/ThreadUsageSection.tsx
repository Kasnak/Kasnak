// Design panel: thread usage per thread (CO-13 / CV-21) — top and bobbin metres, cones of the
// chosen size, totals, "Copy" and "Shopping list…" (quantity, waste, cones to buy, CSV).

import { useMemo } from 'react';
import { useTranslation } from 'react-i18next';
import { ClipboardCopy, ShoppingCart } from 'lucide-react';
import { useApp, useController } from '../app/context';
import { Section, Select } from '../components/common/controls';
import { formatNum } from '../lib/format';
import { viewPalette } from './colorways';
import { CONE_SIZES, setUsagePrefs, shoppingList, shoppingText, usageRows } from './usage';

export function ThreadUsageSection() {
  const { t, i18n } = useTranslation();
  const c = useController();
  const design = useApp((s) => s.design);
  const stats = useApp((s) => s.stats);
  const pattern = useApp((s) => s.pattern);
  const palette = useApp(viewPalette);
  const prefs = useApp((s) => s.production.usagePrefs);
  const { rows, estimated } = useMemo(() => usageRows(design, stats, pattern, palette), [design, stats, pattern, palette]);
  if (!design || !rows.length) return null;
  const lang = i18n.language;
  const m = (v: number) => formatNum(v, lang, v < 10 ? 2 : 1);
  const top = rows.reduce((s, r) => s + r.top_m, 0);
  const bobbin = rows.reduce((s, r) => s + r.bobbin_m, 0);
  const copy = () => {
    const list = shoppingList(rows, { quantity: 1, coneMetres: prefs.coneMetres, waste: 0 });
    const text = shoppingText(
      list,
      (l) => t('prod.usage.copyLine', { name: `${l.thread.brand ? `${l.thread.brand} ` : ''}${l.thread.code ? `${l.thread.code} ` : ''}${l.thread.name}`, metres: m(l.metres) }),
      t('prod.usage.copyBobbin', { metres: m(list.bobbinMetres) }),
    );
    void c.copyText(text).then((ok) => c.toast(ok ? 'success' : 'error', t(ok ? 'prod.usage.copied' : 'prod.usage.copyFailed')));
  };
  return (
    <Section
      title={t('prod.usage.title')}
      actions={
        <Select
          ariaLabel={t('prod.usage.coneSize')}
          value={String(prefs.coneMetres)}
          options={[...new Set([...CONE_SIZES, prefs.coneMetres])].sort((a, b) => a - b).map((v) => ({ value: String(v), label: t('prod.usage.cone', { metres: v }) }))}
          onChange={(v) => setUsagePrefs(c, { coneMetres: Number(v) })}
        />
      }
    >
      {estimated && <p className="k-field-hint">{t('prod.usage.estimated')}</p>}
      <table className="k-prod-usage">
        <thead>
          <tr>
            <th scope="col">{t('prod.usage.thread')}</th>
            <th scope="col" className="num" title={t('prod.usage.topHint')}>
              {t('prod.usage.top')}
            </th>
            <th scope="col" className="num" title={t('prod.usage.bobbinHint')}>
              {t('prod.usage.bobbin')}
            </th>
            <th scope="col" className="num" title={t('prod.usage.conesHint', { metres: prefs.coneMetres })}>
              {t('prod.usage.cones')}
            </th>
          </tr>
        </thead>
        <tbody>
          {rows.map((r) => (
            <tr key={r.slot}>
              <th scope="row">
                <span className="k-swatch small" style={{ background: r.thread.color }} aria-hidden />
                <span className="k-prod-usage-name" title={`${r.thread.brand ?? ''} ${r.thread.code ?? ''} ${r.thread.name}`.trim()}>
                  {r.thread.code ? `${r.thread.code} · ` : ''}
                  {r.thread.name}
                </span>
              </th>
              <td className="num">{m(r.top_m)}</td>
              <td className="num">{m(r.bobbin_m)}</td>
              <td className="num">{formatNum(r.top_m / prefs.coneMetres, lang, 3)}</td>
            </tr>
          ))}
        </tbody>
        <tfoot>
          <tr>
            <th scope="row">{t('prod.usage.total')}</th>
            <td className="num">{m(top)}</td>
            <td className="num">{m(bobbin)}</td>
            <td className="num">{formatNum(top / prefs.coneMetres, lang, 3)}</td>
          </tr>
        </tfoot>
      </table>
      <p className="k-field-hint">{t('prod.usage.unit')}</p>
      <div className="k-inline-actions">
        <button type="button" className="k-btn ghost small" onClick={copy}>
          <ClipboardCopy size={14} aria-hidden /> {t('prod.usage.copy')}
        </button>
        <button type="button" className="k-btn ghost small" onClick={() => c.openDialog({ kind: 'production', view: { id: 'shopping' } })}>
          <ShoppingCart size={14} aria-hidden /> {t('prod.usage.shopping')}
        </button>
      </div>
    </Section>
  );
}
