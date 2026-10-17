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

/** Invoke a command; rejections become `DesktopIpcError`. */
export async function call<T>(
  command: string,
  args?: InvokeArgs,
  headers?: Record<string, string>,
): Promise<T> {
  try {
    return await invoke<T>(command, args, headers ? { headers } : undefined);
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
