import { emit } from '@tauri-apps/api/event';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { afterEach, expect, test, vi } from 'vitest';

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

test('stops passing events on when unsubscribed', async () => {
  mockIPC(() => null, { shouldMockEvents: true });
  const received: unknown[] = [];
  const unsubscribe = ipc.onServiceStatus((status) => received.push(status));
  await emit('service://status', 'first');
  unsubscribe();
  await emit('service://status', 'second');
  expect(received).toEqual(['first']);
});

test('ends a log subscription, even one that has only just begun', async () => {
  const calls: unknown[] = [];
  mockIPC((command, args) => {
    calls.push(command === 'log_follow' ? command : [command, args]);
    return command === 'log_follow' ? 7 : null;
  });
  ipc.followLog('api', () => undefined, () => undefined)();
  await vi.waitFor(() => expect(calls).toEqual(['log_follow', ['log_unfollow', { viewer: 7 }]]));
});
