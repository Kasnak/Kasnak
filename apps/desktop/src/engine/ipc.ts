// Thin wrapper over Tauri `invoke`: readable Error objects, binary results.

import { invoke, type InvokeArgs } from '@tauri-apps/api/core';
import { toArrayBuffer } from './frame';

/** An engine/host command failed; `message` is the readable Rust error. */
export class DesktopIpcError extends Error {
  readonly command: string;
  constructor(command: string, message: string) {
    super(message);
    this.name = 'DesktopIpcError';
    this.command = command;
  }
}

function messageOf(error: unknown): string {
  if (typeof error === 'string') return error;
  if (error instanceof Error) return error.message;
  try {
    return JSON.stringify(error);
  } catch {
    return String(error);
  }
}

/** Android's web view hides request bodies from the app; Tauri would then send every byte as a number in JSON. */
function asBase64(bytes: ArrayBuffer | ArrayBufferView): Promise<{ base64: string }> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve({ base64: (reader.result as string).split(',')[1] ?? '' });
    reader.onerror = () => reject(reader.error);
    reader.readAsDataURL(new Blob([bytes as BlobPart]));
  });
}

/** Invoke a command; rejections become `DesktopIpcError`. */
export async function call<T>(
  command: string,
  args?: InvokeArgs,
  headers?: Record<string, string>,
): Promise<T> {
  try {
    const text = import.meta.env.TAURI_ENV_PLATFORM === 'android' && (args instanceof ArrayBuffer || ArrayBuffer.isView(args));
    return await invoke<T>(command, text ? await asBase64(args) : args, headers ? { headers } : undefined);
  } catch (error) {
    throw new DesktopIpcError(command, messageOf(error));
  }
}

/** Invoke a command that answers with raw bytes. */
export async function callBinary(
  command: string,
  args?: InvokeArgs,
  headers?: Record<string, string>,
): Promise<ArrayBuffer> {
  return toArrayBuffer(await call<unknown>(command, args, headers));
}
