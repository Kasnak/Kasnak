// ui-decor (K5): the motif newly drawn motif lines / motif fills get (OS-09, FS-10), next to the
// "New lines" / "New fills" pickers. A motif of My motifs is copied into the design when chosen.

import { useTranslation } from 'react-i18next';
import { useController } from '../app/context';
import { cmdLabel } from '../app/labels';
import { MotifPicker } from './MotifPicker';
import { ensureMotifInDesign } from './motifs';
import { setDecorPrefs, useDecor } from './state';

export function NewMotifChoice({ kind, inline = false }: { kind: 'motif_run' | 'motif_fill'; inline?: boolean }) {
  const { t } = useTranslation();
  const c = useController();
  const value = useDecor((s) => (kind === 'motif_run' ? s.prefs.newMotifRun : s.prefs.newMotifFill));
  const label = t(kind === 'motif_run' ? 'decor.newMotif.line' : 'decor.newMotif.fill');
  const pick = (id: string | null) => {
    if (!id) return;
    setDecorPrefs(c, kind === 'motif_run' ? { newMotifRun: id } : { newMotifFill: id });
    void c.exec((d) => c.batch(ensureMotifInDesign(c, d, id), cmdLabel('decor.cmd.addMotif')));
  };
  const picker = <MotifPicker kind="motif" value={value} onPick={pick} label={label} />;
  if (inline) return <span className="k-inline-field">{picker}</span>;
  return (
    <div className="k-field">
      <div className="k-field-row stacked">
        <span className="k-field-label">{label}</span>
        <div className="k-field-control">{picker}</div>
      </div>
    </div>
  );
}
