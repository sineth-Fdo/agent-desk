import { screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, expect, test, vi } from 'vitest';

import { queryKeys } from '../../lib/queryKeys';
import { ipc, IpcError } from '../../services/ipc';
import { renderApp } from '../../test/renderApp';
import type { Project } from '../../types/generated/Project';
import type { Workspace } from '../../types/generated/Workspace';

const project = (id: string, name: string): Project => ({
  id,
  name,
  path: `/code/${id}`,
  status: 'available',
  gitRoot: `/code/${id}`,
  technologies: [],
});
const shop: Workspace = {
  id: 'shop',
  name: 'Shop',
  description: 'Web shop\nand its API',
  projectIds: ['web', 'api'],
};

/** Behaves like the backend: commands change what the lists return next. */
let projects: Project[];
let workspaces: Workspace[];

beforeEach(() => {
  projects = [project('api', 'Shop API'), project('ui', 'UI Library'), project('web', 'Shop Web')];
  workspaces = [shop];
  vi.spyOn(ipc, 'appInfo').mockRejectedValue(new Error('not used here'));
  vi.spyOn(ipc, 'getSettings').mockResolvedValue({ theme: 'dark' });
  vi.spyOn(ipc, 'listProjects').mockImplementation(() => Promise.resolve(projects));
  vi.spyOn(ipc, 'listWorkspaces').mockImplementation(() => Promise.resolve(workspaces));
  vi.spyOn(ipc, 'createWorkspace').mockImplementation((details) => {
    workspaces = [...workspaces, { id: 'created', ...details }];
    return Promise.resolve('created');
  });
  vi.spyOn(ipc, 'updateWorkspace').mockImplementation((id, details) => {
    workspaces = workspaces.map((old) => (old.id === id ? { id, ...details } : old));
    return Promise.resolve(null);
  });
  vi.spyOn(ipc, 'deleteWorkspace').mockImplementation((id) => {
    workspaces = workspaces.filter((workspace) => workspace.id !== id);
    return Promise.resolve(null);
  });
});

const button = (name: string) => screen.getByRole('button', { name });
const heading = (name: string) => screen.findByRole('heading', { level: 1, name });

test('creates a workspace with the chosen projects and opens it', async () => {
  workspaces = [];
  renderApp('/workspaces');
  expect(await screen.findByText(/No workspaces yet/)).toBeInTheDocument();
  await userEvent.click(screen.getByRole('link', { name: 'New workspace' }));

  expect(await screen.findByRole('textbox', { name: 'Name' })).toHaveFocus();
  await userEvent.keyboard('Shop');
  await userEvent.click(screen.getByRole('checkbox', { name: /^Shop Web/ }));
  await userEvent.click(screen.getByRole('checkbox', { name: /^UI Library/ }));
  await userEvent.click(screen.getByRole('checkbox', { name: /^UI Library/ }));
  await userEvent.click(screen.getByRole('checkbox', { name: /^Shop API/ }));
  await userEvent.click(button('Create workspace'));

  expect(await heading('Shop')).toBeInTheDocument();
  expect(ipc.createWorkspace).toHaveBeenCalledWith({
    name: 'Shop',
    description: '',
    projectIds: ['api', 'web'],
  });
  expect(screen.getByText('/code/web')).toBeInTheDocument();
  expect(screen.queryByText('/code/ui')).not.toBeInTheDocument();
});

test('lists workspaces with their projects and opens one', async () => {
  projects = projects.map((each) => (each.id === 'web' ? { ...each, status: 'missing' } : each));
  renderApp('/workspaces');
  const link = await screen.findByRole('link', { name: /Shop API, Shop Web/ });
  expect(link).toHaveTextContent('1 of 2 not available');
  await userEvent.click(link);

  expect(await heading('Shop')).toBeInTheDocument();
  expect(screen.getByText(/Web shop/)).toHaveTextContent('Web shop and its API');
  expect(screen.getByText('Directory not found')).toBeInTheDocument();
  // The link that had the focus is gone.
  expect(screen.getByRole('main')).toHaveFocus();
  const navigation = within(screen.getByRole('navigation'));
  expect(navigation.getByRole('link', { name: 'Workspaces' })).toHaveAttribute(
    'aria-current',
    'page',
  );
});

test('edits a workspace, starting from its current values', async () => {
  renderApp('/workspaces/shop');
  await userEvent.click(await screen.findByRole('link', { name: 'Edit' }));
  const name = await screen.findByRole('textbox', { name: 'Name' });
  expect(name).toHaveValue('Shop');
  expect(screen.getByRole('textbox', { name: /Description/ })).toHaveValue(shop.description);
  expect(screen.getByRole('checkbox', { name: /^UI Library/ })).not.toBeChecked();

  await userEvent.type(name, ' 2');
  await userEvent.click(screen.getByRole('checkbox', { name: /^Shop Web/ }));
  screen.getByRole('main').scrollTop = 500;
  await userEvent.click(button('Save'));
  expect(await heading('Shop 2')).toBeInTheDocument();
  expect(screen.getByRole('main').scrollTop).toBe(0);
  expect(ipc.updateWorkspace).toHaveBeenCalledWith('shop', {
    name: 'Shop 2',
    description: shop.description,
    projectIds: ['api'],
  });
});

test('keeps the entered values when saving fails', async () => {
  vi.spyOn(ipc, 'createWorkspace').mockRejectedValue(
    new IpcError({ code: 'NAME_TAKEN', message: 'Another workspace already has this name.' }),
  );
  // The notice can be below many projects.
  const scroll = vi.spyOn(Element.prototype, 'scrollIntoView');
  renderApp('/workspaces/new');
  await userEvent.type(await screen.findByRole('textbox', { name: 'Name' }), 'Shop{Enter}');
  expect(await screen.findByRole('alert')).toHaveTextContent('already has this name');
  expect(screen.getByRole('textbox', { name: 'Name' })).toHaveValue('Shop');
  expect(scroll.mock.instances).toEqual([screen.getByRole('alert').parentElement]);
});

test('an open form keeps its changes when the projects are checked again', async () => {
  renderApp('/workspaces/shop/edit');
  const name = await screen.findByRole('textbox', { name: 'Name' });
  await userEvent.clear(name);
  await userEvent.type(name, 'Store');
  projects = projects.filter(({ id }) => id !== 'web');
  window.dispatchEvent(new Event('focus'));
  await waitFor(() =>
    expect(screen.queryByRole('checkbox', { name: /^Shop Web/ })).not.toBeInTheDocument(),
  );
  expect(name).toHaveValue('Store');

  await userEvent.click(button('Save'));
  // A project that is no longer registered would make the save fail.
  expect(ipc.updateWorkspace).toHaveBeenCalledWith(
    'shop',
    expect.objectContaining({ projectIds: ['api'] }),
  );
});

test('deletes a workspace only after confirmation', async () => {
  renderApp('/workspaces/shop');
  await heading('Shop');
  await userEvent.click(button('Delete'));
  expect(screen.getByText(/Its projects stay registered/)).toBeInTheDocument();
  expect(button('Cancel')).toHaveFocus();
  await userEvent.click(button('Cancel'));
  expect(button('Delete')).toHaveFocus();
  expect(ipc.deleteWorkspace).not.toHaveBeenCalled();

  await userEvent.click(button('Delete'));
  await userEvent.click(button('Delete workspace'));
  expect(await screen.findByText(/No workspaces yet/)).toBeInTheDocument();
});

test('reports a failed deletion and keeps the workspace', async () => {
  vi.spyOn(ipc, 'deleteWorkspace').mockRejectedValue(
    new IpcError({ code: 'INTERNAL', message: 'A database operation failed.' }),
  );
  renderApp('/workspaces/shop');
  await heading('Shop');
  await userEvent.click(button('Delete'));
  await userEvent.click(button('Delete workspace'));
  expect(await screen.findByRole('alert')).toHaveTextContent('The workspace was not deleted');
  expect(await heading('Shop')).toBeInTheDocument();
});

test('projects with the same name can be told apart in the form', async () => {
  projects = [project('a', 'API'), { ...project('b', 'API'), status: 'missing' }];
  renderApp('/workspaces/new');
  expect(await screen.findByRole('checkbox', { name: /API.*code\/a/ })).toBeInTheDocument();
  expect(screen.getByRole('checkbox', { name: /API.*not found.*code\/b/ })).toBeInTheDocument();
});

test('explains that a workspace no longer exists', async () => {
  renderApp('/workspaces/unknown/edit');
  expect(await screen.findByText('This workspace no longer exists.')).toBeInTheDocument();
  await userEvent.click(screen.getByRole('link', { name: 'Show all workspaces' }));
  expect(await screen.findByRole('link', { name: /Shop API, Shop Web/ })).toBeInTheDocument();
});

test('reports a failure to load and recovers when retried', async () => {
  vi.spyOn(ipc, 'listWorkspaces').mockRejectedValueOnce(
    new IpcError({ code: 'INTERNAL', message: 'A database operation failed.' }),
  );
  renderApp('/workspaces');
  expect(await screen.findByRole('alert')).toHaveTextContent('Workspaces could not be loaded');
  await userEvent.click(button('Try again'));
  expect(await screen.findByRole('link', { name: /Shop API, Shop Web/ })).toBeInTheDocument();
});

test('removing a project updates the workspaces', async () => {
  vi.spyOn(ipc, 'removeProject').mockImplementation((id) => {
    projects = projects.filter((each) => each.id !== id);
    workspaces = [{ ...shop, projectIds: shop.projectIds.filter((member) => member !== id) }];
    return Promise.resolve(null);
  });
  renderApp('/workspaces');
  await screen.findByRole('link', { name: /Shop API, Shop Web/ });
  const navigation = within(screen.getByRole('navigation'));
  await userEvent.click(navigation.getByRole('link', { name: 'Projects' }));
  const item = within(await screen.findByRole('listitem', { name: 'Shop Web' }));
  await userEvent.click(item.getByRole('button', { name: 'Remove' }));
  await userEvent.click(button('Remove project'));
  await waitFor(() =>
    expect(screen.queryByRole('listitem', { name: 'Shop Web' })).not.toBeInTheDocument(),
  );
  await userEvent.click(navigation.getByRole('link', { name: 'Workspaces' }));
  expect(await screen.findByRole('link', { name: /Shop API$/ })).toBeInTheDocument();
});

test('an open workspace says when it could not be refreshed', async () => {
  renderApp('/workspaces/shop');
  await heading('Shop');
  vi.spyOn(ipc, 'listProjects').mockRejectedValue(new Error('broken'));
  window.dispatchEvent(new Event('focus'));
  expect(await screen.findByRole('alert')).toHaveTextContent('could not be loaded');
  expect(await heading('Shop')).toBeInTheDocument();
});

test.each(['/workspaces/created', '/workspaces/created/edit'])(
  'a failed refresh does not make a new workspace look deleted at %s',
  async (path) => {
    // The list is loaded before the workspace exists, and cannot be loaded again afterwards.
    vi.spyOn(ipc, 'listWorkspaces')
      .mockResolvedValueOnce([])
      .mockRejectedValueOnce(new Error('broken'));
    const { client } = renderApp(path);
    expect(await screen.findByText('This workspace no longer exists.')).toBeInTheDocument();
    workspaces = [{ ...shop, id: 'created' }];
    await client.invalidateQueries({ queryKey: queryKeys.workspaces });

    expect(await screen.findByRole('alert')).toBeInTheDocument();
    expect(screen.queryByText('This workspace no longer exists.')).not.toBeInTheDocument();
    // Especially not an empty form, which would look like the workspace lost its content.
    expect(screen.queryByRole('textbox')).not.toBeInTheDocument();

    await userEvent.click(button('Try again'));
    expect(await screen.findByText(/Web shop/)).toBeInTheDocument();
  },
);
