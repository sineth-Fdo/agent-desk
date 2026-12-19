import { QueryClientProvider } from '@tanstack/react-query';
import { render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { MemoryRouter } from 'react-router';
import { beforeEach, expect, test, vi } from 'vitest';

import { App } from './App';
import { createQueryClient } from './lib/queryClient';
import { ipc, IpcError } from './services/ipc';

const info = {
  version: '0.1.0',
  dataDir: '/data',
  database: { path: '/data/agentdesk.db', schemaVersion: 1, sqliteVersion: '3.50.0' },
};
const databaseError = new IpcError({
  code: 'DATABASE_UNAVAILABLE',
  message: 'AgentDesk could not open its database.',
  details: 'disk I/O error',
});

function renderApp(path = '/') {
  render(
    <QueryClientProvider client={createQueryClient()}>
      <MemoryRouter initialEntries={[path]}>
        <App />
      </MemoryRouter>
    </QueryClientProvider>,
  );
}

beforeEach(() => {
  vi.spyOn(ipc, 'appInfo').mockResolvedValue(info);
  vi.spyOn(ipc, 'getSettings').mockResolvedValue({ theme: 'dark' });
  vi.spyOn(ipc, 'setSettings').mockResolvedValue(null);
});

test('shows the data returned by Rust', async () => {
  renderApp();
  expect(screen.getByRole('status')).toHaveTextContent('Connecting to the database…');
  expect(await screen.findByText('/data/agentdesk.db')).toBeInTheDocument();
  expect(screen.getByRole('status')).toHaveTextContent('Database ready');
});

test('every navigation item opens its screen', async () => {
  const user = userEvent.setup();
  renderApp();
  const links = screen.getAllByRole('link');
  expect(links.map((link) => link.textContent)).toEqual([
    'Dashboard',
    'Workspaces',
    'Projects',
    'AI Agents',
    'Tasks',
    'Activity',
    'Git Changes',
    'Settings',
  ]);
  for (const link of links) {
    await user.click(link);
    expect(screen.getByRole('heading', { level: 1 })).toHaveTextContent(link.textContent);
    expect(link).toHaveAttribute('aria-current', 'page');
  }
});

test('explains a database failure without offering a retry that cannot work', async () => {
  vi.spyOn(ipc, 'appInfo').mockRejectedValue(databaseError);
  renderApp();
  const alert = await screen.findByRole('alert');
  expect(alert).toHaveTextContent('AgentDesk could not open its database.');
  expect(alert).toHaveTextContent('disk I/O error');
  expect(screen.getByRole('status')).toHaveTextContent('Database unavailable');
  expect(screen.queryByRole('button', { name: 'Try again' })).not.toBeInTheDocument();
});

test('recovers from a temporary failure when retried', async () => {
  vi.spyOn(ipc, 'appInfo').mockRejectedValueOnce(
    new IpcError({ code: 'INTERNAL', message: 'A database operation failed.' }),
  );
  renderApp();
  await screen.findByRole('alert');
  await userEvent.click(screen.getByRole('button', { name: 'Try again' }));
  expect(await screen.findByText('/data/agentdesk.db')).toBeInTheDocument();
});

test('starts dark, and saves and applies a new theme', async () => {
  renderApp('/settings');
  expect(await screen.findByRole('radio', { name: 'Dark' })).toBeChecked();
  expect(document.documentElement.dataset.theme).toBe('dark');

  await userEvent.click(screen.getByRole('radio', { name: 'Light' }));
  expect(ipc.setSettings).toHaveBeenCalledWith({ theme: 'light' });
  expect(await screen.findByRole('radio', { name: 'Light' })).toBeChecked();
  expect(document.documentElement.dataset.theme).toBe('light');
});

test('a slow save does not block the next choice, and the last one wins', async () => {
  const finish: (() => void)[] = [];
  vi.spyOn(ipc, 'setSettings').mockImplementation(
    () => new Promise((resolve) => finish.push(() => resolve(null))),
  );
  renderApp('/settings');
  const light = await screen.findByRole('radio', { name: 'Light' });
  await userEvent.click(light);
  // Disabling the control would take keyboard focus away from it.
  expect(light).toBeEnabled();
  expect(light).toHaveFocus();

  await userEvent.click(screen.getByRole('radio', { name: 'Match system' }));
  expect(ipc.setSettings).toHaveBeenCalledTimes(1);
  finish[0]?.();
  await waitFor(() => expect(ipc.setSettings).toHaveBeenCalledTimes(2));
  finish[1]?.();
  await waitFor(() => expect(screen.getByRole('radio', { name: 'Match system' })).toBeChecked());
  expect(ipc.setSettings).toHaveBeenLastCalledWith({ theme: 'system' });
});

test('follows the system theme while the application is open', async () => {
  let systemIsLight = true;
  let notify = () => {};
  vi.spyOn(window, 'matchMedia').mockImplementation(
    () =>
      ({
        get matches() {
          return systemIsLight;
        },
        addEventListener: (_type: string, listener: () => void) => (notify = listener),
        removeEventListener: () => undefined,
      }) as unknown as MediaQueryList,
  );
  vi.spyOn(ipc, 'getSettings').mockResolvedValue({ theme: 'system' });
  renderApp();
  await waitFor(() => expect(document.documentElement.dataset.theme).toBe('light'));
  systemIsLight = false;
  notify();
  expect(document.documentElement.dataset.theme).toBe('dark');
});

test('keeps the current theme when saving fails', async () => {
  vi.spyOn(ipc, 'setSettings').mockRejectedValue(databaseError);
  renderApp('/settings');
  await userEvent.click(await screen.findByRole('radio', { name: 'Light' }));
  expect(await screen.findByRole('alert')).toHaveTextContent('The theme was not saved');
  expect(screen.getByRole('radio', { name: 'Dark' })).toBeChecked();
  expect(document.documentElement.dataset.theme).toBe('dark');
});
