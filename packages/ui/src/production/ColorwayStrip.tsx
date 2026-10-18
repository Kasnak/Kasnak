// Colourway strip (CO-08) under the palette: "Main" plus one chip per colourway, each a row of
// its used thread colours on its fabric colour. Click a chip to view it (the canvas, film, export,
// pictures and reports follow; nothing changes in the design), "+" adds one, the chip menu
// renames, duplicates, makes it the main palette, moves or deletes it. The fabric colour of the
// version being viewed is set right here. Arrow keys move between chips, F2 renames.

import { useMemo, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import * as Popover from '@radix-ui/react-popover';
import { ArrowLeft, ArrowRight, Copy, Crown, MoreHorizontal, Pencil, Plus, Trash2, Undo2 } from 'lucide-react';
import type { Colorway, Thread } from '@kasnak/engine-api';
import { useApp, useController } from '../app/context';
import { FABRIC_COLORS } from '../store/store';
import {
  EMPTY_COLORWAYS,
  addColorway,
  colorwayPalette,
  deleteColorway,
  effectiveFabric,
  makeMainColorway,
  moveColorway,
  renameColorway,
  setActiveColorway,
  setFabricColour,
} from './colorways';
import { usedSlots } from './palette';
import { normalizeHex } from '../lib/color';

/** Swatches of a version: its used threads (sewing order of first use), at most 8. */
function swatchesOf(palette: Thread[], used: number[]): string[] {
  return used.slice(0, 8).map((i) => palette[i]?.color ?? '#888888');
}

export function ColorwayStrip() {
  const { t } = useTranslation();
  const c = useController();
  const design = useApp((s) => s.design);
  const list = useApp((s) => s.design?.colorways ?? EMPTY_COLORWAYS);
  const active = useApp((s) => s.productionDoc.colorway);
  const fabricDefault = useApp((s) => s.fabricDefault);
  const viewedFabric = useApp(effectiveFabric);
  const [renaming, setRenaming] = useState<number | null>(null);
  const chipRefs = useRef<(HTMLButtonElement | null)[]>([]);
  const used = useMemo(() => (design ? usedSlots(design) : []), [design]);
  if (!design) return null;
  const palette = design.palette;
  const mainFabric = design.settings.fabric_color || fabricDefault;
  const versions: { index: number | null; name: string; colors: string[]; fabric: string; cw?: Colorway }[] = [
    { index: null, name: t('prod.cw.main'), colors: swatchesOf(palette, used), fabric: mainFabric },
    ...list.map((cw, i) => ({ index: i, name: cw.name, colors: swatchesOf(colorwayPalette(palette, cw), used), fabric: cw.fabric_color || mainFabric, cw })),
  ];
  const pos = versions.findIndex((v) => v.index === active);

  const focusChip = (k: number) => {
    const v = versions[(k + versions.length) % versions.length];
    setActiveColorway(c, v.index);
    requestAnimationFrame(() => chipRefs.current[(k + versions.length) % versions.length]?.focus());
  };

  const onKey = (e: React.KeyboardEvent, k: number) => {
    if (e.key === 'ArrowRight' || e.key === 'ArrowDown') {
      e.preventDefault();
      focusChip(k + 1);
    } else if (e.key === 'ArrowLeft' || e.key === 'ArrowUp') {
      e.preventDefault();
      focusChip(k - 1);
    } else if (e.key === 'F2' && versions[k].index !== null) {
      e.preventDefault();
      setRenaming(versions[k].index);
    } else if ((e.key === 'Delete' || e.key === 'Backspace') && versions[k].index !== null) {
      e.preventDefault();
      void deleteColorway(c, versions[k].index!);
    }
  };

  const activeCw = active !== null ? list[active] : undefined;

  return (
    <div className="k-prod-cw" aria-label={t('prod.cw.title')} role="group">
      <div className="k-prod-cw-head">
        <span className="k-prod-cw-title">{t('prod.cw.title')}</span>
        <button type="button" className="k-btn ghost small" onClick={() => void addColorway(c, active)} title={t('prod.cw.addHint')}>
          <Plus size={14} aria-hidden /> {t(active === null ? 'prod.cw.add' : 'prod.cw.duplicate')}
        </button>
      </div>
      {list.length === 0 && <p className="k-field-hint">{t('prod.cw.empty')}</p>}
      <div className="k-prod-cw-chips" role="radiogroup" aria-label={t('prod.cw.title')}>
        {versions.map((v, k) => (
          <div key={v.index ?? 'main'} className={`k-prod-cw-chip${v.index === active ? ' on' : ''}`}>
            {renaming !== null && renaming === v.index ? (
              <RenameField
                initial={v.name}
                onDone={(name) => {
                  setRenaming(null);
                  if (name !== null) void renameColorway(c, v.index!, name);
                  requestAnimationFrame(() => chipRefs.current[k]?.focus());
                }}
              />
            ) : (
              <button
                ref={(el) => {
                  chipRefs.current[k] = el;
                }}
                type="button"
                role="radio"
                aria-checked={v.index === active}
                tabIndex={k === (pos < 0 ? 0 : pos) ? 0 : -1}
                className="k-prod-cw-btn"
                title={v.index === null ? t('prod.cw.mainHint') : t('prod.cw.viewHint', { name: v.name })}
                onClick={() => setActiveColorway(c, v.index)}
                onDoubleClick={() => v.index !== null && setRenaming(v.index)}
                onKeyDown={(e) => onKey(e, k)}
              >
                <span className="k-prod-cw-swatches" style={{ background: v.fabric }} aria-hidden>
                  {v.colors.length ? v.colors.map((col, i) => <span key={i} style={{ background: col }} />) : <span style={{ background: 'transparent' }} />}
                </span>
                <span className="k-prod-cw-name">{v.name}</span>
              </button>
            )}
            {v.index !== null && v.index === active && renaming === null && (
              <ChipMenu index={v.index} count={list.length} onRename={() => setRenaming(v.index)} />
            )}
          </div>
        ))}
      </div>
      <FabricRow
        colour={viewedFabric}
        inherited={activeCw ? !activeCw.fabric_color : !design.settings.fabric_color}
        isColorway={!!activeCw}
        onPick={(col) => void setFabricColour(c, col)}
        onReset={() => void setFabricColour(c, null)}
      />
      {activeCw && (
        <p className="k-prod-cw-note" role="status">
          {t('prod.cw.editing', { name: activeCw.name })}{' '}
          <button type="button" className="k-link-btn" onClick={() => setActiveColorway(c, null)}>
            {t('prod.cw.backToMain')}
          </button>
        </p>
      )}
    </div>
  );
}

function RenameField({ initial, onDone }: { initial: string; onDone: (name: string | null) => void }) {
  const { t } = useTranslation();
  const [v, setV] = useState(initial);
  const done = useRef(false);
  const finish = (name: string | null) => {
    if (done.current) return;
    done.current = true;
    onDone(name);
  };
  return (
    <input
      className="k-input slim k-prod-cw-rename"
      aria-label={t('prod.cw.rename')}
      value={v}
      autoFocus
      maxLength={60}
      onChange={(e) => setV(e.target.value)}
      onFocus={(e) => e.currentTarget.select()}
      onBlur={() => finish(v.trim() && v.trim() !== initial ? v.trim() : null)}
      onKeyDown={(e) => {
        if (e.key === 'Enter') finish(v.trim() && v.trim() !== initial ? v.trim() : null);
        if (e.key === 'Escape') {
          e.stopPropagation();
          finish(null);
        }
      }}
    />
  );
}

function ChipMenu({ index, count, onRename }: { index: number; count: number; onRename: () => void }) {
  const { t } = useTranslation();
  const c = useController();
  const item = (icon: React.ReactNode, label: string, run: () => void, disabled = false) => (
    <Popover.Close asChild>
      <button type="button" className="k-prod-menu-item" disabled={disabled} onClick={run}>
        {icon}
        <span>{label}</span>
      </button>
    </Popover.Close>
  );
  return (
    <Popover.Root>
      <Popover.Trigger className="k-icon-btn small k-prod-cw-more" aria-label={t('prod.cw.menu')} title={t('prod.cw.menu')}>
        <MoreHorizontal size={14} />
      </Popover.Trigger>
      <Popover.Portal>
        <Popover.Content className="k-popover k-prod-menu" side="bottom" align="end" sideOffset={4} collisionPadding={8}>
          {item(<Pencil size={14} aria-hidden />, t('prod.cw.rename'), onRename)}
          {item(<Copy size={14} aria-hidden />, t('prod.cw.duplicate'), () => void addColorway(c, index))}
          {item(<Crown size={14} aria-hidden />, t('prod.cw.makeMain'), () => void makeMainColorway(c, index).then((ok) => ok && setActiveColorway(c, null)))}
          {item(<ArrowLeft size={14} aria-hidden />, t('prod.cw.moveLeft'), () => void moveColorway(c, index, index - 1), index === 0)}
          {item(<ArrowRight size={14} aria-hidden />, t('prod.cw.moveRight'), () => void moveColorway(c, index, index + 1), index >= count - 1)}
          {item(<Trash2 size={14} aria-hidden />, t('prod.cw.delete'), () => void deleteColorway(c, index))}
        </Popover.Content>
      </Popover.Portal>
    </Popover.Root>
  );
}

function FabricRow({ colour, inherited, isColorway, onPick, onReset }: { colour: string; inherited: boolean; isColorway: boolean; onPick: (c: string) => void; onReset: () => void }) {
  const { t } = useTranslation();
  const timer = useRef<ReturnType<typeof setTimeout> | null>(null);
  return (
    <div className="k-prod-cw-fabric">
      <span className="k-prod-cw-fabric-label">{t(isColorway ? 'prod.cw.fabricColorway' : 'prod.cw.fabricMain')}</span>
      <div className="k-prod-cw-fabric-swatches" role="radiogroup" aria-label={t(isColorway ? 'prod.cw.fabricColorway' : 'prod.cw.fabricMain')}>
        {FABRIC_COLORS.map((f) => (
          <button
            key={f.id}
            type="button"
            role="radio"
            aria-checked={colour.toLowerCase() === f.color}
            className={`k-prod-fabric-swatch${colour.toLowerCase() === f.color ? ' on' : ''}`}
            style={{ background: f.color }}
            title={t(`fabricColors.${f.id}`)}
            aria-label={t(`fabricColors.${f.id}`)}
            onClick={() => onPick(f.color)}
          />
        ))}
        <label className="k-prod-fabric-swatch custom" title={t('prod.cw.fabricCustom')} style={{ background: colour }}>
          <input
            type="color"
            aria-label={t('prod.cw.fabricCustom')}
            value={normalizeHex(colour)}
            onChange={(e) => {
              const v = normalizeHex(e.target.value);
              if (timer.current) clearTimeout(timer.current);
              // The picker fires on every move: commit once it rests.
              timer.current = setTimeout(() => onPick(v), 350);
            }}
          />
        </label>
      </div>
      {!inherited && (
        <button type="button" className="k-icon-btn small" aria-label={t(isColorway ? 'prod.cw.fabricSameAsMain' : 'prod.cw.fabricDefault')} title={t(isColorway ? 'prod.cw.fabricSameAsMain' : 'prod.cw.fabricDefault')} onClick={onReset}>
          <Undo2 size={13} />
        </button>
      )}
    </div>
  );
}
