// "New fills" / "New lines": the stitch types newly drawn objects get (closed shapes / open
// paths), shown in the tool options chip and the Design panel. Saved per user.

import { useTranslation } from 'react-i18next';
import { useApp, useController } from '../../app/context';
import { ADVANCED_FILLS, ADVANCED_LINES, NEW_FILL_KINDS, NEW_LINE_KINDS, WIDTH_LINES, type NewFillKind, type NewLineKind } from '../../lib/newStitch';
import { NumberInput } from '../common/NumberInput';
import { FieldRow, Section, Select } from '../common/controls';
// ui-decor (K5): the motif of new motif lines / fills (OS-09, FS-10)
import { NewMotifChoice } from '../../decor/NewMotifChoice';

function useChoices() {
  const { t } = useTranslation();
  const c = useController();
  const adv = c.engine.features.advancedStitches;
  return {
    fills: NEW_FILL_KINDS.filter((k) => adv || !ADVANCED_FILLS.includes(k)).map((k) => ({ value: k, label: t(`newStitch.fill.${k}`) })),
    // ui-decor (K5): motif lines need the advanced stitches (like the advanced fills)
    lines: NEW_LINE_KINDS.filter((k) => adv || !ADVANCED_LINES.includes(k)).map((k) => ({ value: k, label: t(`newStitch.line.${k}`) })),
  };
}

/** Compact pickers for the tool options chip. */
export function NewStitchChip({ fills, lines }: { fills: boolean; lines: boolean }) {
  const { t } = useTranslation();
  const c = useController();
  const newFill = useApp((s) => s.newFill);
  const newLine = useApp((s) => s.newLine);
  const width = useApp((s) => s.newLineWidth);
  const choices = useChoices();
  return (
    <>
      {fills && (
        <label className="k-inline-field">
          {t('newStitch.fills')}
          <Select<NewFillKind> ariaLabel={t('newStitch.fills')} value={newFill} options={choices.fills} onChange={(v) => c.setNewStitch({ newFill: v })} />
        </label>
      )}
      {/* ui-decor (K5) */}
      {fills && newFill === 'motif_fill' && <NewMotifChoice kind="motif_fill" inline />}
      {lines && (
        <label className="k-inline-field">
          {t('newStitch.lines')}
          <Select<NewLineKind> ariaLabel={t('newStitch.lines')} value={newLine} options={choices.lines} onChange={(v) => c.setNewStitch({ newLine: v })} />
        </label>
      )}
      {/* ui-decor (K5) */}
      {lines && newLine === 'motif_run' && <NewMotifChoice kind="motif_run" inline />}
      {lines && WIDTH_LINES.includes(newLine) && (
        <label className="k-inline-field">
          {t('newStitch.width')}
          <NumberInput value={width} min={0.5} max={12} step={0.5} decimals={1} unit={t('units.mm')} ariaLabel={t('newStitch.width')} onCommit={(v) => c.setNewStitch({ newLineWidth: v })} />
        </label>
      )}
    </>
  );
}

/** Design panel section. */
export function NewStitchSection() {
  const { t } = useTranslation();
  const c = useController();
  const newFill = useApp((s) => s.newFill);
  const newLine = useApp((s) => s.newLine);
  const width = useApp((s) => s.newLineWidth);
  const choices = useChoices();
  return (
    <Section title={t('newStitch.title')}>
      <p className="k-field-hint">{t('newStitch.hint')}</p>
      <FieldRow label={t('newStitch.fills')} htmlFor="k-new-fill">
        <Select<NewFillKind> id="k-new-fill" ariaLabel={t('newStitch.fills')} value={newFill} options={choices.fills} onChange={(v) => c.setNewStitch({ newFill: v })} />
      </FieldRow>
      {/* ui-decor (K5) */}
      {newFill === 'motif_fill' && <NewMotifChoice kind="motif_fill" />}
      <FieldRow label={t('newStitch.lines')} htmlFor="k-new-line">
        <Select<NewLineKind> id="k-new-line" ariaLabel={t('newStitch.lines')} value={newLine} options={choices.lines} onChange={(v) => c.setNewStitch({ newLine: v })} />
      </FieldRow>
      {/* ui-decor (K5) */}
      {newLine === 'motif_run' && <NewMotifChoice kind="motif_run" />}
      {WIDTH_LINES.includes(newLine) && (
        <FieldRow label={t('newStitch.width')}>
          <NumberInput value={width} min={0.5} max={12} step={0.5} decimals={1} unit={t('units.mm')} ariaLabel={t('newStitch.width')} onCommit={(v) => c.setNewStitch({ newLineWidth: v })} />
        </FieldRow>
      )}
    </Section>
  );
}
