// AiApi for the desktop (kasnak-ai through Rust commands; keys stay in the OS keychain).

import type {
  AiApi,
  AiChatMessage,
  AiProvider,
  AiProviderConfig,
  AiTurn,
  ObjectId,
} from '@kasnak/engine-api';
import { call } from './ipc';

export function createDesktopAi(): AiApi {
  return {
    presets: () => call<AiProviderConfig[]>('ai_presets'),
    providers: () => call<AiProvider[]>('ai_providers'),
    saveProvider: (config: AiProviderConfig, apiKey: string | null) =>
      call<AiProvider[]>('ai_save_provider', { config, apiKey }),
    removeProvider: (id: string) => call<AiProvider[]>('ai_remove_provider', { id }),
    testProvider: (id: string) => call<{ ok: boolean; message: string }>('ai_test_provider', { id }),
    listModels: (id: string) => call<string[]>('ai_list_models', { id }),
    chat: (providerId: string, messages: AiChatMessage[], selection: ObjectId[]) =>
      call<AiTurn>('ai_chat', { providerId, messages, selection }),
  };
}
