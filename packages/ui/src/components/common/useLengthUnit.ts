// The length unit preference (CV-07) for React code: `useLengthUnit()` reads the store field
// `lengthUnit` ('mm' outside <KasnakApp/>, e.g. in isolated component tests); `setLengthUnit`
// changes and saves it (host setting `ui.units`). Formatting / parsing: lib/units.ts.

import { useContext, useEffect, useSyncExternalStore } from 'react';
import { AppContext } from '../../app/context';
import type { Controller } from '../../store/controller';
import { DEFAULT_LENGTH_UNIT, LENGTH_UNIT_SETTING, sanitizeLengthUnit, type LengthUnit } from '../../lib/units';

const noSubscribe = () => () => undefined;
const loaded = new WeakSet<Controller>();

/** Read the saved unit once per controller (a choice made meanwhile wins). */
export function loadLengthUnit(c: Controller): void {
  if (loaded.has(c)) return;
  loaded.add(c);
  let p: Promise<unknown>;
  try {
    p = c.root.host.loadSetting<unknown>(LENGTH_UNIT_SETTING);
  } catch {
    return;
  }
  void p
    .then((v) => {
      if (v !== null && v !== undefined && c.store.getState().lengthUnit === DEFAULT_LENGTH_UNIT) c.store.setState({ lengthUnit: sanitizeLengthUnit(v) });
    })
    .catch(() => undefined);
}

export function setLengthUnit(c: Controller, unit: LengthUnit): void {
  loaded.add(c);
  const next = sanitizeLengthUnit(unit);
  c.store.setState({ lengthUnit: next });
  try {
    void c.root.host.saveSetting(LENGTH_UNIT_SETTING, next).catch(() => undefined);
  } catch {
    // storage unavailable: kept for this session only
  }
}

/** The user's length unit ('mm' when rendered outside the app). */
export function useLengthUnit(): LengthUnit {
  const ctx = useContext(AppContext);
  const store = ctx?.store;
  useEffect(() => {
    if (ctx) loadLengthUnit(ctx.controller);
  }, [ctx]);
  return useSyncExternalStore(store ? store.subscribe : noSubscribe, () => (store ? store.getState().lengthUnit : DEFAULT_LENGTH_UNIT));
}
