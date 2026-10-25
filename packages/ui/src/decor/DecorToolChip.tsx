// ui-decor (K5): the tool options chip of the decorative tools (guide curves, split lines, stamp):
// how many lines the fill has, Clear, Done.

import { useTranslation } from 'react-i18next';
import { Check, Eraser } from 'lucide-react';
import type { ToolId } from '../store/store';
import { useApp, useController } from '../app/context';
import { clearFillList, fillParams, selectedFill } from './fills';

export const DECOR_TOOLS: ReadonlySet<ToolId> = new Set<ToolId>(['guideCurves', 'splitLines', 'stamp']);

export function DecorToolChip() {
  const { t } = useTranslation();
  const c = useController();
  const tool = useApp((s) => s.tool);
  const design = useApp((s) => s.design);
  const selection = useApp((s) => s.selection);
  const fill = selectedFill({ design, selection });
  const key = tool === 'guideCurves' ? 'guide_curves' : tool === 'splitLines' ? 'split_lines' : 'stamps';
  const count = fill ? (fillParams(fill)?.[key]?.length ?? 0) : 0;
  return (
    <>
      {fill && (
        <span className="k-inline-field k-decor-chip-count">
          {t(tool === 'guideCurves' ? 'decor.fill.guidesCount' : tool === 'splitLines' ? 'decor.fill.linesCount' : 'decor.fill.stampsCount', { count })}
        </span>
      )}
      {fill && count > 0 && (
        <button type="button" className="k-btn ghost small" onClick={() => void clearFillList(c, [fill.id], key)}>
          <Eraser size={14} aria-hidden /> {t('decor.tool.clear')}
        </button>
      )}
      <button type="button" className="k-btn small" onClick={() => c.setTool('select')}>
        <Check size={14} aria-hidden /> {t('decor.tool.done')}
      </button>
    </>
  );
}
