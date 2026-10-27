// ui-decor (K5): the decorative options inside the stitch section of the properties panel:
//   fills   – "Patterns and direction": radial (FS-05, centre handle on the canvas), guide curves
//             (FS-06, drawing tool), texture (FS-07, pattern picker + scale / angle, live), stamps
//             (FS-08, stamp tool or "stamp the selection"), split lines (FS-09, drawing tool);
//   fills and satins – "Blend two colours" (FS-18);
//   appliqués – the fabric (AP-07): colour swatches, photo / print, name.

import { useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Blend, Eraser, ImagePlus, PenLine, Stamp, Trash2, Waypoints, X } from 'lucide-react';
import type { FillTexture } from '@kasnak/engine-api';
import { useApp, useController } from '../app/context';
import { cmdLabel } from '../app/labels';
import { Disclosure, FieldRow, NumberField, SwitchRow } from '../components/common/controls';
import { editList, type EditProps } from '../components/panels/editProps';
import { common } from '../components/panels/legacy';
import { FABRIC_SWATCHES, fabricImageUrl, fabricOf, pickFabricImage, setFabric, withFabric } from './applique';
import { blendPair, blendTwoColours, canBlend, clearFillList, DEFAULT_TEXTURE, fillParams, isDecorFill, removeBlendLayer, setRadial, shapeCentre, TEXTURE_SCALE_MAX, TEXTURE_SCALE_MIN, withFill } from './fills';
import { MotifPicker } from './MotifPicker';
import { ensureMotifInDesign } from './motifs';

export function DecorStitchExtras(p: EditProps) {
  const list = editList(p);
  const fills = list.filter(isDecorFill);
  return (
    <>
      {fills.length === list.length && fills.length > 0 && <FillDecorSection {...p} objs={fills} obj={fills[0]} />}
      {list.length === 1 && canBlend(list[0]) && <BlendButton id={list[0].id} />}
      {list.every((o) => o.stitch.type === 'applique') && <AppliqueFabricField {...p} />}
    </>
  );
}

function BlendButton({ id }: { id: string }) {
  const { t } = useTranslation();
  const c = useController();
  // ui-fn (arrange/digitize), owner report 2026-10-27: a blend's base or layer offers the way out
  const inBlend = useApp((s) => !!blendPair(s.design, id));
  return (
    <div className="k-decor-row">
      {inBlend ? (
        <button type="button" className="k-btn small danger" onClick={() => void removeBlendLayer(c, id)} title={t('decor.backOut.removeBlendHint')}>
          <X size={14} aria-hidden /> {t('decor.backOut.removeBlend')}
        </button>
      ) : (
        <button type="button" className="k-btn ghost small" onClick={() => void blendTwoColours(c)} title={t('decor.fill.blendHint')}>
          <Blend size={14} aria-hidden /> {t('decor.fill.blend')}
        </button>
      )}
    </div>
  );
}

function FillDecorSection(p: EditProps) {
  const { t } = useTranslation();
  const c = useController();
  const list = editList(p);
  const ids = list.map((o) => o.id);
  const single = list.length === 1 ? list[0] : null;
  const params = list.map((o) => fillParams(o)!);
  const radial = common(list, (o) => !!fillParams(o)?.radial_centre);
  const texture = common(list, (o) => fillParams(o)?.texture ?? null);
  const guides = params.reduce((n, f) => n + (f.guide_curves?.length ?? 0), 0);
  const stamps = params.reduce((n, f) => n + (f.stamps?.length ?? 0), 0);
  const splits = params.reduce((n, f) => n + (f.split_lines?.length ?? 0), 0);
  const anyOn = radial.value || !!texture.value || guides + stamps + splits > 0;
  const tex = texture.value ?? null;

  const textureCommit = (patch: Partial<FillTexture>, label: string) =>
    p.commit((o) => {
      const cur = fillParams(o)?.texture;
      return cur ? withFill(o, 'texture', { ...cur, ...patch }) : o;
    }, cmdLabel(label));
  const pickPattern = (id: string | null) => {
    void c.exec((d) => {
      const cmds = list.flatMap((o) => {
        const cur = d.objects.find((x) => x.id === o.id);
        if (!cur || !isDecorFill(cur)) return [];
        const next = id ? withFill(cur, 'texture', { ...(fillParams(cur)?.texture ?? DEFAULT_TEXTURE), pattern: id }) : withFill(cur, 'texture', null);
        return JSON.stringify(next) === JSON.stringify(cur) ? [] : [{ type: 'update_object' as const, object: next }];
      });
      return c.batch(cmds.length && id ? [...ensureMotifInDesign(c, d, id), ...cmds] : cmds, cmdLabel(id ? 'decor.cmd.texture' : 'decor.cmd.textureOff'));
    });
  };
  const previewPattern = (id: string | null) => {
    if (id === null) {
      p.cancel();
      return;
    }
    c.previewBuild((d) => {
      const ups = list.flatMap((o) => {
        const cur = d.objects.find((x) => x.id === o.id);
        return cur && isDecorFill(cur) ? [{ type: 'update_object' as const, object: withFill(cur, 'texture', { ...(fillParams(cur)?.texture ?? DEFAULT_TEXTURE), pattern: id }) }] : [];
      });
      return ups.length ? { type: 'batch', commands: [...ensureMotifInDesign(c, d, id), ...ups], label: '' } : null;
    });
  };

  return (
    <Disclosure title={t('decor.fill.title')} defaultOpen={anyOn}>
      {/* FS-05 radial */}
      <SwitchRow
        label={t('decor.fill.radial')}
        hint={t(radial.value ? 'decor.fill.radialOnHint' : 'decor.fill.radialHint')}
        checked={radial.value}
        mixed={radial.mixed}
        mixedLabel={t('props.mixed')}
        onChange={(v) => void setRadial(c, ids, v)}
      />
      {single && radial.value && (
        <button type="button" className="k-link-btn" onClick={() => p.commit((o) => withFill(o, 'radial_centre', shapeCentre(o)), cmdLabel('decor.cmd.radialCentre'))}>
          {t('decor.fill.radialReset')}
        </button>
      )}
      {/* FS-07 texture */}
      <FieldRow label={t('decor.fill.texture')} stacked>
        <MotifPicker kind="pattern" allowNone value={texture.mixed ? '' : (tex?.pattern ?? '')} onPick={pickPattern} onPreview={previewPattern} label={t('decor.fill.texture')} />
      </FieldRow>
      {tex && !texture.mixed && (
        <>
          <NumberField
            label={t('decor.fill.textureScale')}
            value={tex.scale}
            min={2}
            max={40}
            step={0.5}
            decimals={1}
            unit={t('units.mm')}
            slider
            hardMin={TEXTURE_SCALE_MIN}
            hardMax={TEXTURE_SCALE_MAX * 10}
            onPreview={(v) => p.preview((o) => (fillParams(o)?.texture ? withFill(o, 'texture', { ...fillParams(o)!.texture!, scale: v }) : o))}
            onCommit={(v) => textureCommit({ scale: v }, 'decor.cmd.textureScale')}
            onCancel={p.cancel}
          />
          <NumberField
            label={t('decor.fill.textureAngle')}
            value={tex.angle_deg}
            min={-90}
            max={90}
            step={1}
            decimals={0}
            unit="°"
            slider
            hardMin={-360}
            hardMax={360}
            onPreview={(v) => p.preview((o) => (fillParams(o)?.texture ? withFill(o, 'texture', { ...fillParams(o)!.texture!, angle_deg: v }) : o))}
            onCommit={(v) => textureCommit({ angle_deg: v }, 'decor.cmd.textureAngle')}
            onCancel={p.cancel}
          />
        </>
      )}
      <p className="k-field-hint">{t('decor.fill.textureHint')}</p>
      {/* FS-06 guides, FS-09 split lines, FS-08 stamps */}
      <LineList
        label={t('decor.fill.guides')}
        count={guides}
        countText={t('decor.fill.guidesCount', { count: guides })}
        hint={t('decor.fill.guidesHint')}
        draw={single ? { label: t('decor.fill.drawGuides'), run: () => c.setTool('guideCurves'), icon: <Waypoints size={14} aria-hidden /> } : null}
        clear={() => void clearFillList(c, ids, 'guide_curves')}
        clearLabel={t('decor.fill.clearGuides')}
      />
      <LineList
        label={t('decor.fill.splitLines')}
        count={splits}
        countText={t('decor.fill.linesCount', { count: splits })}
        hint={t('decor.fill.splitHint')}
        draw={single ? { label: t('decor.fill.drawSplit'), run: () => c.setTool('splitLines'), icon: <PenLine size={14} aria-hidden /> } : null}
        clear={() => void clearFillList(c, ids, 'split_lines')}
        clearLabel={t('decor.fill.clearSplit')}
      />
      <LineList
        label={t('decor.fill.stamps')}
        count={stamps}
        countText={t('decor.fill.stampsCount', { count: stamps })}
        hint={t('decor.fill.stampHint')}
        draw={single ? { label: t('decor.fill.addStamp'), run: () => c.setTool('stamp'), icon: <Stamp size={14} aria-hidden /> } : null}
        clear={() => void clearFillList(c, ids, 'stamps')}
        clearLabel={t('decor.fill.clearStamps')}
      />
    </Disclosure>
  );
}

function LineList({
  label,
  count,
  countText,
  hint,
  draw,
  clear,
  clearLabel,
}: {
  label: string;
  count: number;
  countText: string;
  hint: string;
  draw: { label: string; run: () => void; icon: React.ReactNode } | null;
  clear: () => void;
  clearLabel: string;
}) {
  return (
    <div className="k-decor-lines">
      <div className="k-field-row">
        <span className="k-field-label">{label}</span>
        <span className="k-decor-count" aria-live="polite">
          {countText}
        </span>
      </div>
      <div className="k-inline-actions">
        {draw && (
          <button type="button" className="k-btn ghost small" onClick={draw.run}>
            {draw.icon} {draw.label}
          </button>
        )}
        {count > 0 && (
          <button type="button" className="k-btn ghost small" onClick={clear}>
            <Eraser size={14} aria-hidden /> {clearLabel}
          </button>
        )}
      </div>
      <p className="k-field-hint">{hint}</p>
    </div>
  );
}

// ----- AP-07 appliqué fabric ------------------------------------------------------------------------

function AppliqueFabricField(p: EditProps) {
  const { t } = useTranslation();
  const c = useController();
  const list = editList(p);
  const ids = list.map((o) => o.id);
  const fab = common(list, (o) => fabricOf(o));
  const f = fab.mixed ? null : fab.value;
  const [name, setName] = useState(f?.name ?? '');
  useEffect(() => setName(f?.name ?? ''), [f?.name]);
  const [url, setUrl] = useState<string | null>(null);
  useEffect(() => {
    let live = true;
    if (f?.image) void fabricImageUrl(c, f.image).then((u) => live && setUrl(u));
    else setUrl(null);
    return () => {
      live = false;
    };
  }, [f?.image, c]);
  const canPhoto = typeof c.engine.putAsset === 'function';
  const renderMode = c.store.getState().renderMode;
  const setColor = (color: string | null) => void setFabric(c, ids, { color, image: null });
  return (
    <div className="k-decor-fabric">
      <div className="k-field-row">
        <span className="k-field-label">{t('decor.applique.fabric')}</span>
        {f && (
          <button type="button" className="k-link-btn" onClick={() => void setFabric(c, ids, null)}>
            {t('decor.applique.noFabric')}
          </button>
        )}
      </div>
      <div className="k-decor-swatches" role="radiogroup" aria-label={t('decor.applique.fabricColour')}>
        {FABRIC_SWATCHES.map((col) => (
          <button
            key={col}
            type="button"
            role="radio"
            aria-checked={!f?.image && f?.color === col}
            aria-label={col}
            title={col}
            className={`k-decor-swatch${!f?.image && f?.color === col ? ' on' : ''}`}
            style={{ background: col }}
            onClick={() => setColor(col)}
          />
        ))}
        <label className="k-decor-swatch k-decor-swatch-any" title={t('decor.applique.anyColour')}>
          <input
            type="color"
            aria-label={t('decor.applique.anyColour')}
            value={f?.color ?? '#cccccc'}
            onChange={(e) => p.preview((o) => withFabric(o, { ...(fabricOf(o) ?? { image: null, name: '' }), color: e.target.value, image: null }))}
            onBlur={(e) => setColor(e.target.value)}
          />
        </label>
      </div>
      <div className="k-decor-row">
        {canPhoto && (
          <button type="button" className="k-btn ghost small" onClick={() => void pickFabricImage(c, ids)}>
            <ImagePlus size={14} aria-hidden /> {t(f?.image ? 'decor.applique.changePhoto' : 'decor.applique.photo')}
          </button>
        )}
        {url && <img className="k-decor-fabric-photo" src={url} alt={t('decor.applique.photoAlt')} />}
        {f?.image && (
          <button type="button" className="k-icon-btn small" aria-label={t('decor.applique.removePhoto')} title={t('decor.applique.removePhoto')} onClick={() => void setFabric(c, ids, { image: null })}>
            <Trash2 size={14} />
          </button>
        )}
      </div>
      <div className="k-field">
        <label className="k-field-label" htmlFor={`k-fabric-name-${p.obj.id}`}>
          {t('decor.applique.fabricName')}
        </label>
        <input
          id={`k-fabric-name-${p.obj.id}`}
          className="k-input"
          value={name}
          maxLength={80}
          placeholder={t('decor.applique.fabricNameHint')}
          onChange={(e) => setName(e.target.value)}
          onBlur={() => name !== (f?.name ?? '') && void setFabric(c, ids, { name: name.trim() })}
          onKeyDown={(e) => e.key === 'Enter' && (e.target as HTMLInputElement).blur()}
        />
      </div>
      <p className="k-field-hint">{t(renderMode === 'realistic' ? 'decor.applique.fabricHint' : 'decor.applique.fabricHintFlat')}</p>
    </div>
  );
}

