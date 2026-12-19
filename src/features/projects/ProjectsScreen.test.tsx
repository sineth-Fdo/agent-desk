import { screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, expect, test, vi } from 'vitest';

import { ipc, IpcError } from '../../services/ipc';
import { renderApp } from '../../test/renderApp';
import type { Project } from '../../types/generated/Project';

const api: Project = {
  id: '1',
  name: 'Shop API',
  path: '/code/shop-api',
  status: 'available',
  gitRoot: '/code/shop-api',
  technologies: ['Express', 'TypeScript'],
};
const web: Project = { ...api, id: '2', name: 'Shop Web', path: '/code/shop-web', gitRoot: null };

/** Behaves like the backend: commands change what `listProjects` returns next. */
let registered: Project[];

beforeEach(() => {
  registered = [api];
  vi.spyOn(ipc, 'appInfo').mockRejectedValue(new Error('not used here'));
  vi.spyOn(ipc, 'getSettings').mockResolvedValue({ theme: 'dark' });
  vi.spyOn(ipc, 'listProjects').mockImplementation(() => Promise.resolve(registered));
  vi.spyOn(ipc, 'pickProjectDirectory').mockResolvedValue(web.path);
  vi.spyOn(ipc, 'addProject').mockImplementation(() => {
    registered = [api, web];
    return Promise.resolve(web);
  });
  vi.spyOn(ipc, 'renameProject').mockImplementation((id, name) => {
    registered = registered.map((project) => (project.id === id ? { ...project, name } : project));
    return Promise.resolve(null);
  });
  vi.spyOn(ipc, 'removeProject').mockImplementation((id) => {
    registered = registered.filter((project) => project.id !== id);
    return Promise.resolve(null);
  });
});

const button = (name: string) => screen.getByRole('button', { name });

async function openItem(name: string) {
  renderApp('/projects');
  return within(await screen.findByRole('listitem', { name }));
}

test('adds the chosen directory', async () => {
  registered = [];
  renderApp('/projects');
  expect(await screen.findByText(/No projects yet/)).toBeInTheDocument();
  await userEvent.click(button('Add project'));
  expect(ipc.addProject).toHaveBeenCalledWith(web.path);
  expect(await screen.findByRole('listitem', { name: 'Shop Web' })).toBeInTheDocument();
});

test('does nothing when the directory chooser is cancelled', async () => {
  vi.spyOn(ipc, 'pickProjectDirectory').mockResolvedValue(null);
  renderApp('/projects');
  await userEvent.click(button('Add project'));
  await waitFor(() => expect(button('Add project')).toHaveAttribute('aria-disabled', 'false'));
  expect(ipc.addProject).not.toHaveBeenCalled();
  expect(screen.queryByRole('alert')).not.toBeInTheDocument();
});

test('opens one directory chooser at a time and keeps focus on the button', async () => {
  let cancel = () => {};
  vi.spyOn(ipc, 'pickProjectDirectory').mockImplementation(
    () => new Promise((resolve) => (cancel = () => resolve(null))),
  );
  renderApp('/projects');
  await userEvent.click(button('Add project'));
  await userEvent.click(button('Add project'));
  expect(ipc.pickProjectDirectory).toHaveBeenCalledTimes(1);
  // A browser moves focus away from a button that gets the `disabled` attribute.
  expect(button('Add project')).toBeEnabled();
  expect(button('Add project')).toHaveFocus();

  cancel();
  await waitFor(() => expect(button('Add project')).toHaveAttribute('aria-disabled', 'false'));
  await userEvent.click(button('Add project'));
  expect(ipc.pickProjectDirectory).toHaveBeenCalledTimes(2);
});

test('saves a new name once, even if Enter is pressed twice', async () => {
  vi.spyOn(ipc, 'renameProject').mockReturnValue(new Promise(() => undefined));
  const item = await openItem('Shop API');
  await userEvent.click(item.getByRole('button', { name: 'Rename' }));
  await userEvent.keyboard('Orders{Enter}{Enter}');
  expect(ipc.renameProject).toHaveBeenCalledTimes(1);
});

test('explains why a directory was not added', async () => {
  vi.spyOn(ipc, 'addProject').mockRejectedValue(
    new IpcError({ code: 'PROJECT_EXISTS', message: 'This directory is already registered.' }),
  );
  renderApp('/projects');
  await userEvent.click(button('Add project'));
  expect(await screen.findByRole('alert')).toHaveTextContent('already registered');
});

test('shows the state of each directory', async () => {
  registered = [
    api,
    web,
    { ...api, id: '3', name: 'Package', path: '/code/shop-api/packages/a' },
    { ...web, id: '4', name: 'Moved', status: 'missing', technologies: [] },
    { ...web, id: '5', name: 'Locked', status: 'inaccessible', technologies: [] },
  ];
  const item = await openItem('Shop API');
  expect(item.getByText('Git')).toBeInTheDocument();
  expect(item.getByText('Express, TypeScript')).toBeInTheDocument();
  const row = (name: string) => screen.getByRole('listitem', { name });
  expect(row('Shop Web')).toHaveTextContent('No Git repository');
  expect(row('Package')).toHaveTextContent('Part of Git repository /code/shop-api');
  expect(row('Moved')).toHaveTextContent('Directory not found');
  expect(row('Locked')).toHaveTextContent('Directory cannot be read');
});

test('renames a project with the keyboard and returns focus', async () => {
  const item = await openItem('Shop API');
  await userEvent.click(item.getByRole('button', { name: 'Rename' }));
  expect(screen.getByRole('textbox', { name: 'Project name' })).toHaveFocus();
  await userEvent.keyboard('Orders{Enter}');
  expect(ipc.renameProject).toHaveBeenCalledWith('1', 'Orders');
  expect(await screen.findByRole('heading', { name: 'Orders' })).toBeInTheDocument();
  expect(button('Rename')).toHaveFocus();
});

test('keeps the typed name when renaming fails, and Escape cancels', async () => {
  vi.spyOn(ipc, 'renameProject').mockRejectedValue(
    new IpcError({ code: 'INVALID_INPUT', message: 'Enter a name for the project.' }),
  );
  const item = await openItem('Shop API');
  await userEvent.click(item.getByRole('button', { name: 'Rename' }));
  await userEvent.keyboard('{Backspace} {Enter}');
  expect(await screen.findByRole('alert')).toHaveTextContent('Enter a name for the project.');
  expect(screen.getByRole('textbox')).toHaveValue(' ');
  await userEvent.type(screen.getByRole('textbox'), '{Escape}');
  expect(screen.getByRole('heading', { name: 'Shop API' })).toBeInTheDocument();
});

test('removes a project only after confirmation', async () => {
  const item = await openItem('Shop API');
  await userEvent.click(item.getByRole('button', { name: 'Remove' }));
  expect(item.getByText(/The directory and its files stay on this computer/)).toBeInTheDocument();
  expect(button('Cancel')).toHaveFocus();
  await userEvent.click(button('Cancel'));
  expect(ipc.removeProject).not.toHaveBeenCalled();
  expect(button('Remove')).toHaveFocus();

  await userEvent.click(button('Remove'));
  await userEvent.click(button('Remove project'));
  expect(await screen.findByText(/No projects yet/)).toBeInTheDocument();
  expect(button('Add project')).toHaveFocus();
});

test('checks the directories again when the window gets focus', async () => {
  const item = await openItem('Shop API');
  expect(item.queryByText('Directory not found')).not.toBeInTheDocument();
  registered = [{ ...api, status: 'missing' }];
  window.dispatchEvent(new Event('focus'));
  expect(await item.findByText('Directory not found')).toBeInTheDocument();
});

test('the dashboard summarizes the projects', async () => {
  registered = [api, { ...web, status: 'missing' }];
  renderApp();
  expect(await screen.findByText(/2 registered\./)).toHaveTextContent('1 not available.');
  await userEvent.click(screen.getByRole('link', { name: 'Show projects' }));
  expect(await screen.findByRole('listitem', { name: 'Shop Web' })).toBeInTheDocument();
});

test('the dashboard says when the projects could not be loaded', async () => {
  vi.spyOn(ipc, 'listProjects').mockRejectedValue(
    new IpcError({ code: 'INTERNAL', message: 'A database operation failed.' }),
  );
  renderApp();
  expect(await screen.findByText('The projects could not be loaded.')).toBeInTheDocument();
});
