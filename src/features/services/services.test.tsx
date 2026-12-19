import { act, fireEvent, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, expect, test, vi } from 'vitest';

import { ipc, IpcError } from '../../services/ipc';
import { actAndSettle, mockIpc, project, service, status } from '../../test/mockIpc';
import { renderApp } from '../../test/renderApp';
import type { ServiceDetails } from '../../types/generated/ServiceDetails';

let backend: ReturnType<typeof mockIpc>;

const details: ServiceDetails = {
  name: 'API',
  command: 'bun run dev',
  workingSubdir: 'apps/api',
  envFile: '.env',
  env: [{ name: 'TOKEN', source: 'inherit', value: 'API_TOKEN' }],
  expectedPort: 4000,
  startupTimeoutMs: 90_000,
  stopTimeoutMs: 5_000,
  dependsOn: ['db'],
};

beforeEach(() => {
  backend = mockIpc();
  backend.projects = [project('shop', 'Shop'), project('data', 'Data')];
  backend.services = [service('api', 'API', 'shop'), service('db', 'Database', 'data')];
  for (const name of ['startService', 'stopService', 'restartService', 'updateService'] as const) {
    vi.spyOn(ipc, name).mockResolvedValue(null);
  }
  vi.spyOn(ipc, 'getService').mockResolvedValue(details);
});

const button = (name: string | RegExp) => screen.getByRole('button', { name });
const field = (name: string | RegExp) => screen.getByRole('textbox', { name });
const send = (...args: Parameters<typeof status>) =>
  actAndSettle(() => backend.sendStatus(status(...args)));

test('a project shows its services and follows their state', async () => {
  renderApp('/projects/shop');
  const item = within(await screen.findByRole('listitem', { name: 'API' }));
  expect(await item.findByText('Stopped')).toBeInTheDocument();
  expect(screen.queryByText('Database')).not.toBeInTheDocument();
  expect(item.getByRole('button', { name: 'Stop' })).toHaveAttribute('aria-disabled', 'true');

  const start = item.getByRole('button', { name: 'Start' });
  await userEvent.click(start);
  expect(ipc.startService).toHaveBeenCalledWith('api');
  await send('api', 'starting', { version: 2 });
  // The second click of a double click does nothing, and the focus stays.
  await userEvent.click(start);
  expect(ipc.startService).toHaveBeenCalledTimes(1);
  expect(ipc.stopService).not.toHaveBeenCalled();
  expect(start).toHaveFocus();

  await send('api', 'running', { version: 4, ports: [4000] });
  // This one was overtaken.
  await send('api', 'starting', { version: 3 });
  expect(item.getByText('Running on port 4000')).toBeInTheDocument();

  await userEvent.click(item.getByRole('button', { name: 'Stop' }));
  expect(ipc.stopService).toHaveBeenCalledWith('api', false);
  await send('api', 'stopping', { version: 5 });
  await userEvent.click(item.getByRole('button', { name: 'Kill now' }));
  expect(ipc.stopService).toHaveBeenLastCalledWith('api', true);
  // "Kill now" disappears, so the focus must be somewhere else.
  await send('api', 'stopped', { version: 6, forced: true });
  expect(start).toHaveFocus();
});

test('a change that overtakes the first list is not lost', async () => {
  let respond = () => {};
  vi.spyOn(ipc, 'listServiceStatuses').mockImplementation(
    () => new Promise((resolve) => (respond = () => resolve([status('api', 'starting')]))),
  );
  renderApp('/projects/shop');
  await screen.findByRole('listitem', { name: 'API' });
  await send('api', 'running', { version: 2 });
  await act(async () => {
    respond();
    await Promise.resolve();
  });
  expect(await screen.findByText('Running')).toBeInTheDocument();
});

test('running services are still known after a long time on a screen without them', async () => {
  vi.useFakeTimers({ shouldAdvanceTime: true });
  backend.statuses = [status('db', 'running')];
  renderApp('/settings');
  await screen.findByRole('heading', { name: 'Settings' });
  await act(() => vi.advanceTimersByTimeAsync(60 * 60 * 1000));
  act(() => backend.sendStatus(status('api', 'failed', { version: 2 })));
  fireEvent.click(screen.getByRole('link', { name: 'Dashboard' }));
  const list = within(await screen.findByRole('list', { name: 'Running services' }));
  expect(list.getByText('API')).toBeInTheDocument();
  expect(list.getByText('Database')).toBeInTheDocument();
});

test('explains why a service failed and why a request was refused', async () => {
  vi.spyOn(ipc, 'startService').mockRejectedValue(
    new IpcError({ code: 'INVALID_TRANSITION', message: 'AgentDesk is closing.' }),
  );
  backend.statuses = [
    status('api', 'failed', {
      failure: { reason: 'port_in_use', message: 'Port 4000 is already used by node.' },
    }),
  ];
  renderApp('/projects/shop');
  expect(await screen.findByText('Port 4000 is already used by node.')).toBeInTheDocument();
  await userEvent.click(button('Start'));
  expect(await screen.findByRole('alert')).toHaveTextContent('AgentDesk is closing.');
});

test('shows the output with colors and starts again for a new run', async () => {
  renderApp('/projects/shop/services/api');
  expect(await screen.findByText('No output yet.')).toBeInTheDocument();
  expect(ipc.followLog).toHaveBeenCalledWith('api', expect.anything(), expect.anything());
  const line = { reset: false, skipped: 0, first: 0 };
  act(() => backend.sendLog({ ...line, lines: ['\u001b[32mready\u001b[0m <b>now</b>'] }));
  expect(screen.getByText('ready')).toHaveClass('ansi-green');
  expect(screen.getByText('<b>now</b>')).toBeInTheDocument();
  act(() => backend.sendLog({ ...line, reset: true, lines: ['second run'] }));
  expect(screen.getByRole('region', { name: 'Output' })).toHaveTextContent(/^second run$/);
});

test('searches the whole output', async () => {
  vi.spyOn(ipc, 'searchLog').mockResolvedValue({ lines: ['Error: x'], truncated: false });
  renderApp('/projects/shop/services/api');
  await userEvent.type(
    await screen.findByRole('textbox', { name: 'Find lines that contain' }),
    'error{Enter}',
  );
  expect(await screen.findByText('Error: x')).toBeInTheDocument();
  expect(ipc.searchLog).toHaveBeenCalledWith('api', 'error');
  // The service can have printed more since then.
  vi.spyOn(ipc, 'searchLog').mockResolvedValue({ lines: ['Error: y'], truncated: false });
  await userEvent.click(button('Find'));
  expect(await screen.findByText('Error: y')).toBeInTheDocument();
  await userEvent.click(button('Show all'));
  expect(screen.getByText('No output yet.')).toBeInTheDocument();
});

test('creates a service', async () => {
  vi.spyOn(ipc, 'createService').mockImplementation((projectId, { name }) => {
    backend.services = [...backend.services, service('web', name, projectId)];
    return Promise.resolve('web');
  });
  renderApp('/projects/shop/services/new');
  await userEvent.type(await screen.findByRole('textbox', { name: 'Name' }), 'Web');
  await userEvent.type(field('Command'), 'npm run dev');
  await userEvent.type(field(/^Port/), '3000');
  await userEvent.click(button('Add variable'));
  const row = within(within(screen.getByRole('group', { name: 'Variables' })).getByRole('listitem'));
  expect(row.getByRole('textbox', { name: 'Name' })).toHaveFocus();
  await userEvent.keyboard('MODE');
  await userEvent.type(row.getByRole('textbox', { name: 'Value' }), 'dev');
  await userEvent.click(screen.getByRole('checkbox', { name: /^API/ }));
  await userEvent.click(button('Create service'));

  expect(await screen.findByRole('heading', { level: 1, name: 'Web' })).toBeInTheDocument();
  expect(ipc.createService).toHaveBeenCalledWith('shop', {
    name: 'Web',
    command: 'npm run dev',
    workingSubdir: '',
    envFile: null,
    env: [{ name: 'MODE', source: 'literal', value: 'dev' }],
    expectedPort: 3000,
    startupTimeoutMs: 60_000,
    stopTimeoutMs: 10_000,
    dependsOn: ['api'],
  });
});

test('editing starts from the saved values and changes only what was edited', async () => {
  renderApp('/projects/shop/services/api/edit');
  const command = await screen.findByRole('textbox', { name: 'Command' });
  expect(command).toHaveValue('bun run dev');
  expect(screen.getByRole('checkbox', { name: /^Database/ })).toBeChecked();
  // It cannot depend on itself.
  expect(screen.queryByRole('checkbox', { name: /^API/ })).not.toBeInTheDocument();
  await userEvent.type(command, ' --hot');
  await userEvent.click(button('Save'));
  await waitFor(() =>
    expect(ipc.updateService).toHaveBeenCalledWith('api', {
      ...details,
      command: 'bun run dev --hot',
    }),
  );
});

test.each(['0', '70000', 'x', '3000.5'])('does not change the port %s silently', async (port) => {
  vi.spyOn(ipc, 'updateService').mockRejectedValue(
    new IpcError({ code: 'INVALID_INPUT', message: 'Enter a port from 1 to 65535.' }),
  );
  renderApp('/projects/shop/services/api/edit');
  const input = await screen.findByRole('textbox', { name: /^Port/ });
  await userEvent.clear(input);
  await userEvent.type(input, `${port}{Enter}`);
  expect(await screen.findByRole('alert')).toHaveTextContent('Enter a port');
  expect(ipc.updateService).toHaveBeenCalledWith('api', { ...details, expectedPort: 0 });
  expect(input).toHaveValue(port);
});

test('deletes a service only when it is stopped, and after confirmation', async () => {
  vi.spyOn(ipc, 'deleteService').mockImplementation((id) => {
    backend.services = backend.services.filter((each) => each.id !== id);
    return Promise.resolve(null);
  });
  backend.statuses = [status('api', 'running')];
  renderApp('/projects/shop/services/api');
  await screen.findByText('Running');
  await userEvent.click(button('Delete'));
  expect(screen.queryByText(/cannot be undone/)).not.toBeInTheDocument();

  await send('api', 'stopped', { version: 2 });
  await userEvent.click(button('Delete'));
  await userEvent.click(button('Delete service'));
  expect(await screen.findByText(/No services yet/)).toBeInTheDocument();
  expect(ipc.deleteService).toHaveBeenCalledWith('api');
});

test.each([
  ['/projects/gone', 'This project no longer exists.'],
  ['/projects/shop/services/gone', 'This service no longer exists.'],
])('explains that something is gone at %s', async (path, message) => {
  renderApp(path);
  expect(await screen.findByText(message)).toBeInTheDocument();
});

test('the dashboard shows what runs or failed', async () => {
  backend.statuses = [status('api', 'running', { ports: [4000] })];
  renderApp('/');
  const list = within(await screen.findByRole('list', { name: 'Running services' }));
  expect(list.getByRole('link', { name: 'API' })).toBeInTheDocument();
  expect(list.queryByText('Database')).not.toBeInTheDocument();
});

test('closing shows what is still running and can be forced', async () => {
  vi.spyOn(ipc, 'forceClose').mockResolvedValue(null);
  backend.statuses = [status('api', 'running')];
  renderApp('/settings');
  await screen.findByText(/own systemd scope/);
  act(() => backend.sendClosing());
  expect(await screen.findByText('Stopping services…')).toBeInTheDocument();
  expect(screen.queryByRole('navigation')).not.toBeInTheDocument();
  await send('api', 'stopping', { version: 2 });
  expect(await screen.findByRole('listitem')).toHaveTextContent('APIStopping…');
  await userEvent.click(button('Kill them now'));
  expect(ipc.forceClose).toHaveBeenCalled();
});

test('settings explain reduced containment and a missing login environment', async () => {
  vi.spyOn(ipc, 'runnerStatus').mockResolvedValue({
    containment: 'marker',
    environmentProblem: 'The login shell /bin/bash did not finish in time.',
  });
  renderApp('/settings');
  expect(await screen.findByText(/no systemd user manager/)).toBeInTheDocument();
  expect(screen.getByText(/did not finish in time/)).toBeInTheDocument();
});
