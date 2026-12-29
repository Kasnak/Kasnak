// D-121, phones held upright: one bar above the tools opens the properties or the sewing order as a
// sheet over the lower part of the window; one at a time, so the canvas keeps its room.

import { useTranslation } from 'react-i18next';
import { ListOrdered, SlidersHorizontal } from 'lucide-react';
import { useApp, useController } from '../../app/context';
import { setFunctionPanelCollapsed, useFunctionPanel } from '../../functions/functionPanel';

export function PhoneSheetBar() {
  const { t } = useTranslation();
  const c = useController();
  const fn = useFunctionPanel((s) => !!s.current && !s.collapsed); // it lies in the place of either (phone.css)
  const props = useApp((s) => !s.propsCollapsed) && !fn;
  const sequence = useApp((s) => s.sequenceOpen) && !fn;
  const count = useApp((s) => s.design?.objects.length ?? 0);
  const show = (which: 'props' | 'sequence' | null) => {
    setFunctionPanelCollapsed(c, true);
    c.store.setState({ propsCollapsed: which !== 'props', sequenceOpen: which === 'sequence' });
  };
  return (
    <div className="k-sheetbar">
      <button type="button" aria-expanded={props} onClick={() => show(props ? null : 'props')}>
        <SlidersHorizontal size={16} aria-hidden />
        {t('props.title')}
      </button>
      <button type="button" aria-expanded={sequence} onClick={() => show(sequence ? null : 'sequence')}>
        <ListOrdered size={16} aria-hidden />
        {t('sequence.title')}
        <span className="k-count">{count}</span>
      </button>
    </div>
  );
}
