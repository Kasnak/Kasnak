// Thread shopping list (CO-13): thread for a run of N pieces (usage × N + waste allowance), cones of
// the chosen size to buy per thread (rounded up), the bobbin total; for any colourway; copy or
// save as CSV. Choices are remembered (`ui.threadUsage`).

import { useMemo, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { ClipboardCopy, Download } from 'lucide-react';
import { useApp, useController } from '../app/context';
import { Modal } from '../components/common/Modal';
import { NumberField, Select } from '../components/common/controls';
import { errorMessage, formatInt, formatNum, safeFileStem } from '../lib/format';
import { suggestedStem } from '../store/store';
import { EMPTY_COLORWAYS, activeColorwayIndex, colorwayPalette, viewPalette } from './colorways';
import { recordExport, savedToast } from './exports';
import { CONE_SIZES, setUsagePrefs, shoppingCsv, shoppingList, shoppingText, usageRows } from './usage';

export function ShoppingListDialog({ onClose }: { onClose: () => void }) {
  const { t, i18n } = useTranslation();
  const c = useController();
  const lang = i18n.language;
  const design = useApp((s) => s.design);
  const stats = useApp((s) => s.stats);
  const pattern = useApp((s) => s.pattern);
  const prefs = useApp((s) => s.production.usagePrefs);
  const colorways = useApp((s) => s.design?.colorways ?? EMPTY_COLORWAYS);
  const viewing = useApp(activeColorwayIndex);
  const [colorway, setColorway] = useState<number | null>(viewing);
  const palette = useMemo(() => (design ? colorwayPalette(design.palette, colorway === null ? null : colorways[colorway]) : []), [design, colorway, colorways]);
  // The pattern shown is the viewed colourway's: the estimate (older engines) maps its blocks with those threads.
  const shown = useApp(viewPalette);
  const { rows, estimated } = useMemo(() => usageRows(design, stats, pattern, palette, shown), [design, stats, pattern, palette, shown]);
  const list = useMemo(() => shoppingList(rows, { quantity: prefs.quantity, coneMetres: prefs.coneMetres, waste: prefs.waste }), [rows, prefs]);
  const m = (v: number) => formatNum(v, lang, 1);
  const headers = { brand: t('prod.shopping.brand'), code: t('prod.shopping.code'), name: t('prod.shopping.name'), colour: t('prod.shopping.colour'), metres: t('prod.shopping.metres'), cones: t('prod.shopping.cones', { metres: prefs.coneMetres }) };
  const csv = () => shoppingCsv(list, headers, t('prod.shopping.bobbin'));
  const text = () =>
    shoppingText(
      list,
      (l) => t('prod.shopping.line', { cones: l.cones, name: `${l.thread.brand ? `${l.thread.brand} ` : ''}${l.thread.code ? `${l.thread.code} ` : ''}${l.thread.name}`, metres: m(l.metres) }),
      t('prod.shopping.bobbinLine', { metres: m(list.bobbinMetres) }),
    );
  const save = async () => {
    const stem = safeFileStem(suggestedStem(c.store.getState(), t('app.untitled')), 'design');
    const saved = await c.root.host
      .saveFile({ title: t('prod.shopping.title'), defaultName: `${stem}-${t('prod.shopping.fileSuffix')}.csv`, filters: [{ name: 'CSV', extensions: ['csv'] }], data: new TextEncoder().encode(csv()) })
      .catch((e) => c.toast('error', t('errors.export', { message: errorMessage(e) })));
    if (saved) {
      recordExport(c, { name: saved.name, path: saved.path, kind: 'report', format: 'csv' });
      savedToast(c, saved.name, saved.path);
    }
  };

  return (
    <Modal
      open
      onClose={onClose}
      title={t('prod.shopping.title')}
      description={t('prod.shopping.description')}
      footer={
        <>
          <button type="button" className="k-btn ghost" disabled={!rows.length} onClick={() => void c.copyText(text()).then((ok) => c.toast(ok ? 'success' : 'error', t(ok ? 'prod.usage.copied' : 'prod.usage.copyFailed')))}>
            <ClipboardCopy size={15} aria-hidden /> {t('prod.usage.copy')}
          </button>
          <button type="button" className="k-btn primary" disabled={!rows.length} onClick={() => void save()}>
            <Download size={15} aria-hidden /> {t('prod.shopping.saveCsv')}
          </button>
        </>
      }
    >
      <div className="k-prod-row3">
        <NumberField label={t('prod.shopping.quantity')} value={prefs.quantity} min={1} max={100000} step={1} decimals={0} onCommit={(v) => setUsagePrefs(c, { quantity: v })} />
        <NumberField label={t('prod.shopping.waste')} value={Math.round(prefs.waste * 100)} min={0} max={100} step={5} decimals={0} unit="%" onCommit={(v) => setUsagePrefs(c, { waste: v / 100 })} />
        <div className="k-field">
          <label className="k-field-label" htmlFor="k-shop-cone">
            {t('prod.usage.coneSize')}
          </label>
          <Select
            id="k-shop-cone"
            ariaLabel={t('prod.usage.coneSize')}
            value={String(prefs.coneMetres)}
            options={[...new Set([...CONE_SIZES, prefs.coneMetres])].sort((a, b) => a - b).map((v) => ({ value: String(v), label: t('prod.usage.cone', { metres: v }) }))}
            onChange={(v) => setUsagePrefs(c, { coneMetres: Number(v) })}
          />
        </div>
      </div>
      {colorways.length > 0 && (
        <div className="k-field">
          <label className="k-field-label" htmlFor="k-shop-colorway">
            {t('prod.cw.title')}
          </label>
          <Select
            id="k-shop-colorway"
            ariaLabel={t('prod.cw.title')}
            value={colorway === null ? '' : String(colorway)}
            options={[{ value: '', label: t('prod.cw.main') }, ...colorways.map((cw, i) => ({ value: String(i), label: cw.name }))]}
            onChange={(v) => setColorway(v === '' ? null : Number(v))}
          />
        </div>
      )}
      {estimated && <p className="k-field-hint">{t('prod.usage.estimated')}</p>}
      <div className="k-prod-table-wrap">
        <table className="k-prod-table">
          <thead>
            <tr>
              <th scope="col">{t('prod.usage.thread')}</th>
              <th scope="col" className="num">
                {t('prod.shopping.metres')}
              </th>
              <th scope="col" className="num">
                {t('prod.shopping.cones', { metres: prefs.coneMetres })}
              </th>
            </tr>
          </thead>
          <tbody>
            {list.lines.map((l, i) => (
              <tr key={i}>
                <td>
                  <span className="k-swatch small" style={{ background: l.thread.color }} aria-hidden /> {l.thread.brand ? `${l.thread.brand} ` : ''}
                  {l.thread.code ? `${l.thread.code} · ` : ''}
                  {l.thread.name}
                </td>
                <td className="num">{m(l.metres)}</td>
                <td className="num">
                  <strong>{formatInt(l.cones, lang)}</strong>
                </td>
              </tr>
            ))}
          </tbody>
          <tfoot>
            <tr>
              <th scope="row">{t('prod.shopping.bobbin')}</th>
              <td className="num">{m(list.bobbinMetres)}</td>
              <td />
            </tr>
          </tfoot>
        </table>
      </div>
      <p className="k-field-hint">{t('prod.shopping.hint', { quantity: formatInt(prefs.quantity, lang), waste: Math.round(prefs.waste * 100) })}</p>
    </Modal>
  );
}
