// React access to the per-app controller and store.

import { createContext, useContext } from 'react';
import { useStore } from 'zustand';
import { useShallow } from 'zustand/react/shallow';
import type { EngineApi } from '@kasnak/engine-api';
import type { Controller } from '../store/controller';
import type { AppState, AppStore } from '../store/store';

export interface AppContextValue {
  controller: Controller;
  store: AppStore;
  engine: EngineApi;
}

export const AppContext = createContext<AppContextValue | null>(null);

function useCtx(): AppContextValue {
  const v = useContext(AppContext);
  if (!v) throw new Error('Kasnak UI components must be rendered inside <KasnakApp/>');
  return v;
}

export function useController(): Controller {
  return useCtx().controller;
}

export function useEngine(): EngineApi {
  return useCtx().engine;
}

export function useAppStore(): AppStore {
  return useCtx().store;
}

/** Subscribe to a slice of the store (strict equality). */
export function useApp<T>(selector: (s: AppState) => T): T {
  return useStore(useCtx().store, selector);
}

/** Subscribe to a derived object/array (shallow equality). */
export function useAppShallow<T>(selector: (s: AppState) => T): T {
  return useStore(useCtx().store, useShallow(selector));
}
