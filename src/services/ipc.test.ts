import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { afterEach, expect, test } from 'vitest';

import { ipc, IpcError } from './ipc';

afterEach(() => clearMocks());

test('passes arguments to the command', async () => {
  const calls: unknown[] = [];
  mockIPC((command, args) => {
    calls.push([command, args]);
    return null;
  });
  await ipc.setSettings({ theme: 'light' });
  expect(calls).toEqual([['settings_set', { settings: { theme: 'light' } }]]);
});

test('turns a typed backend error into an IpcError', async () => {
  mockIPC(() => {
    // Rust errors arrive as plain objects, not Error instances.
    // eslint-disable-next-line @typescript-eslint/only-throw-error
    throw { code: 'DATABASE_TOO_NEW', message: 'Update AgentDesk.', details: 'version 9' };
  });
  const error = await ipc.appInfo().catch((reason: unknown) => reason);
  expect(error).toBeInstanceOf(IpcError);
  expect(error).toMatchObject({
    code: 'DATABASE_TOO_NEW',
    message: 'Update AgentDesk.',
    details: 'version 9',
  });
});

test('wraps a plain-text rejection', async () => {
  mockIPC(() => {
    // eslint-disable-next-line @typescript-eslint/only-throw-error
    throw 'invalid args';
  });
  await expect(ipc.getSettings()).rejects.toMatchObject({
    code: 'INTERNAL',
    details: 'invalid args',
  });
});
