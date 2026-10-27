// ui-hooping (K5): registry actions (menus, command palette, shortcuts — all rebindable, CU-03).
// "Hooping mode" sits in the Arrange menu (group 'arrange'); the template grid is a View action.
// The View menu lists both (TopBar ids, ui-k45).

import { Frame as FrameIcon, Grid2x2, LayoutGrid, Repeat, Scissors } from 'lucide-react';
import type { Action } from '../app/actions';
import type { AppState } from '../store/store';
import type { Controller } from '../store/controller';
import { autoLayoutHoopings, designHoopings, enterHoopingMode, hoopingModeOn, setTemplateGrid, showHoopingPanel, splitOverHoopings, toggleHoopingMode } from './commands';
import { hoopingStore } from './state';

const hasObjects = (s: AppState) => (s.design?.objects.length ?? 0) > 0;

export function createHoopingActions(c: Controller): Action[] {
  const t = c.t;
  return [
    {
      id: 'arrange.hooping',
      group: 'arrange',
      label: 'hooping.actions.mode',
      icon: FrameIcon,
      keys: ['mod+alt+h'],
      enabled: (s) => !!s.design,
      dynamicLabel: () => t(hoopingModeOn(c) ? 'hooping.actions.leave' : 'hooping.actions.mode'),
      run: () => toggleHoopingMode(c),
    },
    {
      id: 'arrange.hoopingSplit',
      group: 'arrange',
      label: 'hooping.actions.split',
      icon: Scissors,
      enabled: hasObjects,
      run: () => void splitOverHoopings(c),
    },
    {
      id: 'arrange.hoopingAuto',
      group: 'arrange',
      label: 'hooping.actions.auto',
      icon: LayoutGrid,
      enabled: hasObjects,
      run: () => void autoLayoutHoopings(c),
    },
    {
      id: 'arrange.hoopingRepeat',
      group: 'arrange',
      label: 'hooping.actions.repeat',
      icon: Repeat,
      enabled: hasObjects,
      run: () => {
        // ui-fn (hooping/roster/font): the mode's settings (function panel) open, or show again when hidden
        if (!hoopingModeOn(c)) enterHoopingMode(c);
        else showHoopingPanel(c);
        hoopingStore(c).setState({ repeatOpen: true });
      },
    },
    {
      id: 'file.exportHoopings',
      group: 'file',
      label: 'hooping.actions.export',
      enabled: (s) => designHoopings(s).length > 0,
      available: typeof c.engine.exportHoopings === 'function',
      run: () => c.openDialog({ kind: 'export' }),
    },
    {
      id: 'view.hoopTemplate',
      group: 'view',
      label: 'hooping.actions.template',
      icon: Grid2x2,
      keys: ['shift+g'],
      dynamicLabel: () => t(hoopingStore(c).getState().prefs.template ? 'hooping.actions.templateOff' : 'hooping.actions.template'),
      run: () => setTemplateGrid(c, !hoopingStore(c).getState().prefs.template),
    },
  ];
}
