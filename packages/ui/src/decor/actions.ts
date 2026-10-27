// ui-decor (K5): registry actions (menus, command palette, shortcuts — all rebindable, CU-03, and
// pinnable to the quick strip, CU-05). Linked copies and branching sit in the Arrange menu (group
// 'arrange'); fill tools and styles in Edit; the simulator's "at the needle" actions in View.

import { Ban, Blend, GitBranch, Layers, Link2, Route, Scissors, Settings2, Spline, Split, Stamp, Sun, Unlink, Unlink2, Waypoints, Bookmark, OctagonPause } from 'lucide-react';
import type { Action } from '../app/actions';
import type { AppState } from '../store/store';
import type { Controller } from '../store/controller';
import { selectedObjects } from '../store/store';
import { batchAppliques, canBatch } from './applique';
import { branchSelection, isRedworkLine, removeBranching, selectionInUnit } from './branches';
import { blendTwoColours, canBlend, isDecorFill, selectedFill, setRadial, stampSelection } from './fills';
import { setLace } from './lace';
import { linkOf } from './linkGeometry';
import { canLink, createLinks, removeDecoration, selectedLinkIds, selectLinked, sourceLinks, unlinkLinks } from './links';
import { canMakeMotif, makeMotifFromSelection } from './motifs';
import { needleTarget, pinAtNeedle, splitAtNeedle } from './pins';
import { openStylesPanel } from './StylesPanel';
import { canSaveStyle } from './styles';
import { openPersonalise, personaliseAvailable } from './personalise';
import { UsersRound } from 'lucide-react';

const linkable = (s: AppState) => !!s.design && selectedObjects(s).some((o) => canLink(o, s.design));
const one = (s: AppState) => (s.selection.length === 1 ? s.design?.objects.find((o) => o.id === s.selection[0]) : undefined);

/** "Save as style": the style manager in the function panel, naming the selected object's style. */
export function startSaveStyle(c: Controller): void {
  openStylesPanel(c, { saveAs: true });
}

export function createDecorActions(c: Controller): Action[] {
  const e = c.engine;
  const adv = e.features.advancedStitches;
  const simOn = (s: AppState) => s.simulator.open && !!s.pattern;
  return [
    // ----- linked copies (AR-18 … AR-20) -----
    { id: 'arrange.mirrorSymmetry', group: 'arrange', label: 'decor.actions.mirror', icon: Link2, keys: ['shift+m'], enabled: linkable, run: () => void createLinks(c, 'mirror') },
    { id: 'arrange.wreath', group: 'arrange', label: 'decor.actions.wreath', icon: Sun, keys: ['shift+w'], enabled: linkable, run: () => void createLinks(c, 'wreath') },
    { id: 'arrange.array', group: 'arrange', label: 'decor.actions.array', icon: Layers, keys: ['shift+a'], enabled: linkable, run: () => void createLinks(c, 'array') },
    // ui-fn (arrange/digitize), owner report 2026-10-27: the way out of linked copies
    {
      id: 'arrange.removeDecoration',
      group: 'arrange',
      label: 'decor.backOut.removeDecoration',
      icon: Ban,
      enabled: (s) => sourceLinks(s.design, s.selection).length > 0,
      run: () => void removeDecoration(c),
    },
    {
      id: 'arrange.unlink',
      group: 'arrange',
      label: 'decor.actions.unlink',
      icon: Unlink2,
      keys: ['mod+alt+l'],
      enabled: (s) => selectedLinkIds(s.design, s.selection).length > 0,
      run: () => {
        const s = c.store.getState();
        void unlinkLinks(c, selectedLinkIds(s.design, s.selection));
      },
    },
    {
      id: 'arrange.selectLinked',
      group: 'arrange',
      label: 'decor.actions.selectLinked',
      enabled: (s) => s.selection.length === 1 && !!linkOf(s.design, s.selection[0]),
      run: () => {
        const s = c.store.getState();
        const l = s.selection.length === 1 ? linkOf(s.design, s.selection[0]) : null;
        if (l) selectLinked(c, l.link.id);
      },
    },
    // ----- branching / redwork (SQ-09, SQ-10) -----
    { id: 'arrange.branch', group: 'arrange', label: 'decor.actions.branch', icon: GitBranch, keys: ['mod+alt+b'], enabled: (s) => s.selection.length > 1, run: () => void branchSelection(c, false) },
    { id: 'arrange.redwork', group: 'arrange', label: 'decor.actions.redwork', icon: Route, keys: ['mod+alt+w'], enabled: (s) => selectedObjects(s).some(isRedworkLine), run: () => void branchSelection(c, true) },
    { id: 'arrange.unbranch', group: 'arrange', label: 'decor.actions.unbranch', icon: Unlink, enabled: (s) => selectionInUnit(s.design, s.selection), run: () => void removeBranching(c) },
    // ----- fills (FS-05 … FS-09, FS-18) -----
    {
      id: 'edit.radialFill',
      group: 'edit',
      label: 'decor.actions.radial',
      icon: Sun,
      keys: ['shift+o'],
      enabled: (s) => !!selectedFill(s),
      dynamicLabel: (s) => c.t(selectedFill(s)?.stitch.type === 'fill' && (selectedFill(s)!.stitch as { radial_centre?: unknown }).radial_centre ? 'decor.actions.radialOff' : 'decor.actions.radial'),
      run: () => {
        const o = selectedFill(c.store.getState());
        if (o && o.stitch.type === 'fill') void setRadial(c, [o.id], !o.stitch.radial_centre);
      },
    },
    { id: 'tool.guideCurves', group: 'tools', label: 'tools.guideCurves', icon: Waypoints, keys: ['shift+f'], enabled: (s) => !!selectedFill(s), run: () => c.setTool('guideCurves') },
    { id: 'tool.splitLines', group: 'tools', label: 'tools.splitLines', icon: Spline, keys: ['shift+x'], enabled: (s) => !!selectedFill(s), run: () => c.setTool('splitLines') },
    { id: 'tool.stamp', group: 'tools', label: 'tools.stamp', icon: Stamp, keys: ['shift+t'], enabled: (s) => !!s.design?.objects.some(isDecorFill), run: () => c.setTool('stamp') },
    {
      id: 'edit.stampSelection',
      group: 'edit',
      label: 'decor.actions.stampSelection',
      icon: Stamp,
      enabled: (s) => s.selection.length > 1 && selectedObjects(s).some(isDecorFill),
      run: () => void stampSelection(c),
    },
    { id: 'edit.blendColours', group: 'edit', label: 'decor.actions.blend', icon: Blend, keys: ['shift+b'], enabled: (s) => canBlend(one(s)), run: () => void blendTwoColours(c) },
    // ----- motifs (D-60) -----
    {
      id: 'edit.makeMotif',
      group: 'edit',
      label: 'decor.actions.makeMotif',
      icon: Spline,
      keys: ['mod+alt+m'],
      available: typeof e.motifFromObject === 'function' && adv,
      enabled: (s) => {
        const o = one(s);
        return !!o && canMakeMotif(o);
      },
      run: () => void makeMotifFromSelection(c, 'motif'),
    },
    {
      id: 'edit.makePattern',
      group: 'edit',
      label: 'decor.actions.makePattern',
      available: typeof e.motifFromObject === 'function' && adv,
      enabled: (s) => {
        const o = one(s);
        return !!o && canMakeMotif(o);
      },
      run: () => void makeMotifFromSelection(c, 'pattern'),
    },
    // ----- appliqué (AP-06) -----
    { id: 'edit.batchApplique', group: 'edit', label: 'decor.actions.batchApplique', icon: Layers, keys: ['mod+alt+a'], available: typeof e.batchApplique === 'function', enabled: (s) => canBatch(c, selectedObjects(s)), run: () => void batchAppliques(c) },
    // ----- lace (SP-02) -----
    {
      id: 'edit.laceMode',
      group: 'edit',
      label: 'decor.actions.lace',
      keys: ['mod+alt+f'],
      enabled: (s) => !!s.design,
      dynamicLabel: (s) => c.t(s.design?.settings.lace ? 'decor.actions.laceOff' : 'decor.actions.lace'),
      run: () => void setLace(c, !c.store.getState().design?.settings.lace),
    },
    // ----- styles (CU-07) -----
    { id: 'edit.saveStyle', group: 'edit', label: 'decor.actions.saveStyle', icon: Bookmark, keys: ['mod+alt+y'], enabled: (s) => canSaveStyle(one(s)), run: () => startSaveStyle(c) },
    { id: 'edit.styles', group: 'edit', label: 'decor.actions.styles', icon: Settings2, keys: ['mod+shift+y'], run: () => openStylesPanel(c) },
    // ----- the hooping order sheet in Print / PDF (D-58, report kind 'hoopings') -----
    {
      id: 'file.hoopingSheet',
      group: 'file',
      label: 'decor.actions.hoopingSheet',
      available: typeof e.report === 'function',
      enabled: (s) => (s.design?.hoopings?.length ?? 0) > 0,
      run: () => c.openDialog({ kind: 'production', view: { id: 'report', kind: 'hoopings' } }),
    },
    // ----- personalisation mode of the host (LT-23, web) -----
    {
      id: 'file.personalise',
      group: 'file',
      label: 'decor.actions.personalise',
      icon: UsersRound,
      available: personaliseAvailable(c),
      enabled: (s) => (s.design?.objects.length ?? 0) > 0,
      run: () => void openPersonalise(c),
    },
    // ----- simulator: at the needle (SM-03, SM-04) -----
    { id: 'view.simTrim', group: 'view', label: 'decor.actions.simTrim', icon: Scissors, keys: ['mod+alt+x'], enabled: simOn, run: () => (needleTarget(c) ? void pinAtNeedle(c, 'trim') : c.toast('info', c.t('decor.pin.noNeedle'))) },
    { id: 'view.simStop', group: 'view', label: 'decor.actions.simStop', icon: OctagonPause, keys: ['mod+alt+p'], enabled: simOn, run: () => void pinAtNeedle(c, 'stop') },
    { id: 'view.simTieOff', group: 'view', label: 'decor.actions.simTieOff', keys: ['mod+alt+e'], enabled: simOn, run: () => void pinAtNeedle(c, 'tie_off') },
    { id: 'view.simSplit', group: 'view', label: 'decor.actions.simSplit', icon: Split, keys: ['mod+alt+q'], available: typeof e.splitObjectAt === 'function', enabled: simOn, run: () => void splitAtNeedle(c) },
  ];
}

/** Ids for the canvas context menu's "Decorate" submenu. */
export const DECOR_MENU_IDS: (string | '-')[] = [
  'arrange.mirrorSymmetry',
  'arrange.wreath',
  'arrange.array',
  'arrange.unlink',
  'arrange.selectLinked',
  '-',
  'arrange.branch',
  'arrange.redwork',
  'arrange.unbranch',
  '-',
  'edit.radialFill',
  'tool.guideCurves',
  'tool.splitLines',
  'edit.stampSelection',
  'edit.blendColours',
  '-',
  'edit.makeMotif',
  'edit.batchApplique',
  'edit.saveStyle',
];
