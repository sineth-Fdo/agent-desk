import { screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, expect, test, vi } from 'vitest';

import { ipc, IpcError } from '../../services/ipc';
import { actAndSettle, mockIpc, project, service, status } from '../../test/mockIpc';
import { renderApp } from '../../test/renderApp';

let backend: ReturnType<typeof mockIpc>;

beforeEach(() => {
  backend = mockIpc();
  backend.projects = [project('api', 'Shop API'), project('web', 'Shop Web'), project('x', 'X')];
  backend.services = [
    service('api-dev', 'API', 'api'),
    service('other', 'Other', 'x'),
    service('web-dev', 'Web', 'web'),
  ];
  backend.workspaces = [{ id: 'shop', name: 'Shop', description: '', projectIds: ['api', 'web'] }];
  backend.profiles = [
    {
      id: 'backend',
      workspaceId: 'shop',
      name: 'Backend',
      isDefault: true,
      serviceIds: ['api-dev'],
    },
  ];
  vi.spyOn(ipc, 'startWorkspace').mockResolvedValue(null);
  vi.spyOn(ipc, 'stopWorkspace').mockResolvedValue(null);
});

const button = (name: string) => screen.getByRole('button', { name });

test('starts the default profile, or everything, and stops all services', async () => {
  renderApp('/workspaces/shop');
  const list = within(await screen.findByRole('list', { name: 'Services' }));
  expect(list.getAllByRole('listitem')).toHaveLength(2);
  await waitFor(() => expect(button('Start profile')).toHaveAttribute('aria-disabled', 'false'));
  await userEvent.click(button('Start profile'));
  expect(ipc.startWorkspace).toHaveBeenCalledWith('shop', 'backend');
  await actAndSettle(() => backend.sendStatus(status('api-dev', 'running')));
  // Nothing in the profile is left to start.
  expect(button('Start profile')).toHaveAttribute('aria-disabled', 'true');

  await userEvent.selectOptions(screen.getByRole('combobox', { name: 'Profile' }), 'All services');
  await userEvent.click(button('Start all'));
  expect(ipc.startWorkspace).toHaveBeenLastCalledWith('shop', null);
  await userEvent.click(button('Stop all'));
  expect(ipc.stopWorkspace).toHaveBeenCalledWith('shop');
});

test('says why the services were not started', async () => {
  backend.profiles = [];
  vi.spyOn(ipc, 'startWorkspace').mockRejectedValue(
    new IpcError({ code: 'INVALID_TRANSITION', message: '“API” is still stopping.' }),
  );
  renderApp('/workspaces/shop');
  await userEvent.click(await screen.findByRole('button', { name: 'Start all' }));
  expect(await screen.findByRole('alert')).toHaveTextContent('still stopping');
});

test('creates a profile from the services of the workspace', async () => {
  vi.spyOn(ipc, 'createProfile').mockResolvedValue('new');
  renderApp('/workspaces/shop/profiles/new');
  await userEvent.type(await screen.findByRole('textbox', { name: 'Name' }), 'Web only');
  expect(screen.queryByRole('checkbox', { name: /^Other/ })).not.toBeInTheDocument();
  await userEvent.click(screen.getByRole('checkbox', { name: /^Web in Shop Web/ }));
  await userEvent.click(button('Create profile'));
  expect(await screen.findByRole('heading', { level: 1, name: 'Shop' })).toBeInTheDocument();
  expect(ipc.createProfile).toHaveBeenCalledWith('shop', {
    name: 'Web only',
    isDefault: false,
    serviceIds: ['web-dev'],
  });
});

test('edits and deletes a profile', async () => {
  vi.spyOn(ipc, 'updateProfile').mockRejectedValue(
    new IpcError({ code: 'NAME_TAKEN', message: 'Another profile already has this name.' }),
  );
  vi.spyOn(ipc, 'deleteProfile').mockImplementation(() => {
    backend.profiles = [];
    return Promise.resolve(null);
  });
  renderApp('/workspaces/shop');
  await userEvent.click(await screen.findByRole('link', { name: 'Edit profile' }));
  expect(await screen.findByRole('checkbox', { name: /^API/ })).toBeChecked();
  await userEvent.click(screen.getByRole('checkbox', { name: /^Select this profile/ }));
  await userEvent.click(button('Save'));
  expect(await screen.findByRole('alert')).toHaveTextContent('already has this name');
  expect(ipc.updateProfile).toHaveBeenCalledWith('backend', {
    name: 'Backend',
    isDefault: false,
    serviceIds: ['api-dev'],
  });

  await userEvent.click(button('Delete'));
  expect(button('Cancel')).toHaveFocus();
  await userEvent.click(button('Delete profile'));
  expect(await screen.findByRole('button', { name: 'Start all' })).toBeInTheDocument();
  expect(screen.queryByRole('combobox')).not.toBeInTheDocument();
});

test('explains that a profile no longer exists', async () => {
  renderApp('/workspaces/shop/profiles/gone');
  expect(await screen.findByText('This profile no longer exists.')).toBeInTheDocument();
});
