import { screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, expect, test, vi } from 'vitest';

import { ipc, IpcError } from '../../services/ipc';
import {
  actAndSettle,
  agent,
  mockIpc,
  project,
  runtime,
  session,
  sessionStatus,
} from '../../test/mockIpc';
import { renderApp } from '../../test/renderApp';
import type { AgentRun } from '../../types/generated/AgentRun';
import type { Approval } from '../../types/generated/Approval';

let backend: ReturnType<typeof mockIpc>;

beforeEach(() => {
  backend = mockIpc();
  backend.projects = [project('api', 'Shop API'), project('web', 'Shop Web')];
  backend.agents = [agent('backend', 'Backend Developer'), agent('tester', 'Tester')];
});

const run = (id: string, prompt: string, changes: Partial<AgentRun> = {}): AgentRun => ({
  id,
  prompt,
  outcome: 'completed',
  error: null,
  result: null,
  startedAt: 0,
  endedAt: 1,
  ...changes,
});

const approval = (id: string, detail: string): Approval => ({
  id,
  tool: 'Bash',
  summary: detail,
  detail,
  truncated: false,
});

test('lists sessions with their project and state, and stops only the chosen one', async () => {
  backend.sessions = [session('1', 'Fix login', 'api'), session('2', 'Add cart', 'web')];
  backend.sessionStatuses = [sessionStatus('1', 'running')];
  const stop = vi.spyOn(ipc, 'stopSession').mockResolvedValue(null);
  renderApp('/agents');

  const first = within(await screen.findByRole('listitem', { name: 'Fix login' }));
  expect(await first.findByText('Working…')).toBeInTheDocument();
  expect(first.getByText(/Backend Developer in Shop API/)).toBeInTheDocument();
  const second = within(screen.getByRole('listitem', { name: 'Add cart' }));
  expect(second.getByText('Done')).toBeInTheDocument();
  expect(second.queryByRole('button', { name: 'Stop' })).not.toBeInTheDocument();

  await userEvent.click(first.getByRole('button', { name: 'Stop' }));
  expect(stop).toHaveBeenCalledExactlyOnceWith('1', false);
});

test('creates an agent', async () => {
  backend.agents = [];
  const create = vi.spyOn(ipc, 'createAgent').mockResolvedValue('new');
  renderApp('/agents');
  await userEvent.click(await screen.findByRole('link', { name: 'New agent' }));
  await userEvent.type(screen.getByLabelText('Name'), 'Reviewer');
  await userEvent.type(screen.getByLabelText('Instructions (optional)'), 'Be strict.');
  await userEvent.click(screen.getByRole('radio', { name: /Plan only/ }));
  await userEvent.click(screen.getByRole('button', { name: 'Create agent' }));
  expect(create).toHaveBeenCalledExactlyOnceWith({
    name: 'Reviewer',
    model: null,
    instructions: 'Be strict.',
    permissionMode: 'plan',
  });
  expect(await screen.findByRole('heading', { name: 'AI Agents' })).toBeInTheDocument();
});

test('edits an agent and asks before it is deleted', async () => {
  const update = vi
    .spyOn(ipc, 'updateAgent')
    .mockRejectedValue(new IpcError({ code: 'NAME_TAKEN', message: 'Choose another name.' }));
  const remove = vi.spyOn(ipc, 'deleteAgent').mockResolvedValue(null);
  renderApp('/agents/tester/edit');
  const name = await screen.findByLabelText('Name');
  await userEvent.clear(name);
  await userEvent.type(name, 'Backend Developer{Enter}');
  expect(await screen.findByText('Choose another name.')).toBeInTheDocument();
  expect(update).toHaveBeenCalledWith('tester', expect.objectContaining({ model: null }));

  await userEvent.click(screen.getByRole('button', { name: 'Delete agent' }));
  expect(remove).not.toHaveBeenCalled();
  await userEvent.click(screen.getByRole('button', { name: 'Delete Tester' }));
  expect(remove).toHaveBeenCalledExactlyOnceWith('tester');
});

test('starts a session with the chosen agent and project', async () => {
  backend.sessions = [session('1', 'Fix login', 'web')];
  backend.sessionStatuses = [sessionStatus('1', 'running')];
  const create = vi.spyOn(ipc, 'createSession').mockImplementation(() => {
    backend.sessions = [...backend.sessions, session('2', 'Add a test', 'web')];
    return Promise.resolve('2');
  });
  renderApp('/agents/sessions/new?agent=tester&project=api');
  expect(await screen.findByLabelText('Agent')).toHaveValue('tester');
  expect(screen.getByLabelText('Project')).toHaveValue('api');
  expect(screen.queryByText(/already working in this project/)).not.toBeInTheDocument();
  await userEvent.selectOptions(screen.getByLabelText('Project'), 'Shop Web');
  expect(screen.getByText(/already working in this project/)).toBeInTheDocument();

  const prompt = screen.getByLabelText('What should the agent do?');
  await userEvent.type(prompt, 'Add a test{Control>}{Enter}{/Control}');
  expect(create).toHaveBeenCalledExactlyOnceWith('tester', 'web', 'Add a test');
  expect(await screen.findByRole('heading', { name: 'Add a test' })).toBeInTheDocument();
});

test('shows what the project would run before it is trusted', async () => {
  vi.mocked(ipc.getTrust).mockResolvedValue({
    trusted: false,
    configuration: {
      hooks: [{ name: 'Stop', command: './check.sh', file: '.claude/settings.json' }],
      servers: [],
      settings: [],
      guidance: ['CLAUDE.md'],
      unreadable: [],
    },
  });
  const set = vi.spyOn(ipc, 'setTrust').mockResolvedValue(null);
  renderApp('/agents/sessions/new');
  expect(await screen.findByText('Not trusted.')).toBeInTheDocument();
  expect(screen.queryByText('./check.sh')).not.toBeInTheDocument();
  await userEvent.click(screen.getByRole('button', { name: 'Review…' }));
  expect(screen.getByText('./check.sh')).toBeInTheDocument();
  expect(screen.getByText('CLAUDE.md')).toBeInTheDocument();
  // Enter must not trust a project by accident.
  expect(screen.getByRole('button', { name: 'Cancel' })).toHaveFocus();
  await userEvent.click(screen.getByRole('button', { name: 'Trust this project' }));
  expect(set).toHaveBeenCalledExactlyOnceWith('api', true);
});

test('shows the conversation and what the agent does', async () => {
  backend.sessions = [session('1', 'Fix login', 'api', { lastOutcome: null })];
  backend.sessionStatuses = [sessionStatus('1', 'running')];
  vi.mocked(ipc.listRuns).mockResolvedValue([
    run('a', 'Find the bug', { result: 'It is in login.ts.' }),
    run('b', 'Fix it', { outcome: null, endedAt: null }),
  ]);
  renderApp('/agents/sessions/1');
  expect(await screen.findByText('It is in login.ts.')).toBeInTheDocument();
  expect(screen.getByRole('button', { name: 'Send' })).toHaveAttribute('aria-disabled', 'true');

  await actAndSettle(() =>
    backend.sendActivity({
      runId: 'b',
      reset: true,
      steps: [
        { kind: 'text', text: 'I look at <b>it</b>.', parent: null },
        {
          kind: 'toolStarted',
          id: '1',
          tool: 'Edit',
          summary: '/code/api/src/login.ts',
          parent: null,
        },
      ],
    }),
  );
  // Text of an agent is never treated as HTML.
  expect(screen.getByText('I look at <b>it</b>.')).toBeInTheDocument();
  const step = screen.getByText('src/login.ts').parentElement;
  expect(step).toHaveTextContent('Editsrc/login.ts…');

  vi.mocked(ipc.listRuns).mockResolvedValue([
    run('a', 'Find the bug', { result: 'It is in login.ts.' }),
    run('b', 'Fix it', { result: 'Fixed.' }),
  ]);
  await actAndSettle(() => {
    backend.sendActivity({
      runId: 'b',
      reset: false,
      steps: [
        { kind: 'toolFinished', id: '1', failed: true },
        { kind: 'text', text: 'Fixed.', parent: null },
      ],
    });
    backend.sendSessionStatus(sessionStatus('1', 'idle', { version: 2 }));
  });
  expect(step).toHaveTextContent('failed');
  // Not a second time as the result.
  expect(screen.getAllByText('Fixed.')).toHaveLength(1);
  expect(screen.getByRole('button', { name: 'Send' })).toHaveAttribute('aria-disabled', 'false');
});

test('continues a session', async () => {
  backend.sessions = [session('1', 'Fix login', 'api')];
  const send = vi.spyOn(ipc, 'sendPrompt').mockResolvedValue(null);
  renderApp('/agents/sessions/1');
  const prompt = await screen.findByLabelText(/Next prompt/);
  await waitFor(() =>
    expect(screen.getByRole('button', { name: 'Send' })).toHaveAttribute('aria-disabled', 'false'),
  );
  await userEvent.type(prompt, 'Now the tests');
  await userEvent.click(screen.getByRole('button', { name: 'Send' }));
  expect(send).toHaveBeenCalledExactlyOnceWith('1', 'Now the tests');
  expect(prompt).toHaveValue('');
});

test('a permission request is announced everywhere and answered in its session', async () => {
  backend.sessions = [session('1', 'Fix login', 'api')];
  backend.sessionStatuses = [
    sessionStatus('1', 'awaitingApproval', {
      approvals: [approval('x', 'rm -r build'), approval('y', 'npm test')],
    }),
  ];
  const decide = vi.spyOn(ipc, 'decideApproval').mockResolvedValue(null);
  renderApp('/settings');
  expect(await screen.findByText(/waits for your approval/)).toBeInTheDocument();
  await userEvent.click(screen.getByRole('link', { name: 'Fix login' }));
  expect(screen.queryByText(/Backend Developer waits/)).not.toBeInTheDocument();

  const card = within(await screen.findByRole('region', { name: 'Permission request' }));
  expect(card.getByText('rm -r build')).toBeInTheDocument();
  expect(card.getByText(/1 more waiting/)).toBeInTheDocument();
  const allow = card.getByRole('button', { name: 'Allow once' });
  // Too early to have been read. It may be the second click on something else.
  await userEvent.click(allow);
  expect(decide).not.toHaveBeenCalled();
  await waitFor(() => expect(allow).toHaveAttribute('aria-disabled', 'false'), { timeout: 2000 });
  await userEvent.click(allow);
  expect(decide).toHaveBeenCalledExactlyOnceWith('x', 'allow');

  await actAndSettle(() =>
    backend.sendSessionStatus(
      sessionStatus('1', 'awaitingApproval', { version: 2, approvals: [approval('y', 'npm test')] }),
    ),
  );
  expect(screen.getByText('npm test')).toBeInTheDocument();
  await userEvent.click(screen.getByRole('button', { name: 'Allow once' }));
  expect(decide).toHaveBeenCalledTimes(1);
});

test('explains how to go on after a failure', async () => {
  backend.sessions = [session('1', 'Fix login', 'api', { lastOutcome: 'failed' })];
  vi.mocked(ipc.listRuns).mockResolvedValue([
    run('a', 'Hello', {
      outcome: 'failed',
      error: { code: 'conversation_not_found', message: 'The conversation is gone.' },
    }),
  ]);
  renderApp('/agents/sessions/1');
  expect(await screen.findByText('The conversation is gone.')).toBeInTheDocument();
  expect(screen.queryByLabelText(/Next prompt/)).not.toBeInTheDocument();
  await userEvent.click(screen.getByRole('link', { name: 'Start a new session' }));
  expect(await screen.findByLabelText('Agent')).toHaveValue('backend');
});

test('a session of a deleted agent can only be read', async () => {
  backend.sessions = [session('1', 'Fix login', 'api', { agentDeleted: true })];
  renderApp('/agents/sessions/1');
  expect(await screen.findByText(/The agent was deleted/)).toBeInTheDocument();
  expect(screen.queryByLabelText(/Next prompt/)).not.toBeInTheDocument();
});

test('deletes a session only after a confirmation', async () => {
  backend.sessions = [session('1', 'Fix login', 'api')];
  const remove = vi.spyOn(ipc, 'deleteSession').mockResolvedValue(null);
  renderApp('/agents/sessions/1');
  await screen.findByText('Done');
  await userEvent.click(screen.getByRole('button', { name: 'Delete' }));
  expect(remove).not.toHaveBeenCalled();
  await userEvent.click(screen.getByRole('button', { name: 'Delete session' }));
  expect(remove).toHaveBeenCalledExactlyOnceWith('1');
  expect(await screen.findByRole('heading', { name: 'AI Agents' })).toBeInTheDocument();
});

test('an unknown session is reported', async () => {
  renderApp('/agents/sessions/x');
  expect(await screen.findByText('This session no longer exists.')).toBeInTheDocument();
});

test('helps to install Claude Code and to sign in', async () => {
  vi.mocked(ipc.runtimeStatus).mockResolvedValue({
    ...runtime,
    program: null,
    version: null,
    support: null,
    account: null,
  });
  const signIn = vi.spyOn(ipc, 'openSignIn').mockResolvedValue(false);
  renderApp('/agents');
  expect(await screen.findByText('Claude Code is not installed')).toBeInTheDocument();

  vi.mocked(ipc.runtimeStatus).mockResolvedValue({
    ...runtime,
    support: 'newer',
    account: { signedIn: false, method: null },
  });
  await userEvent.click(screen.getByRole('button', { name: 'Check again' }));
  expect(await screen.findByText('Claude Code is not signed in')).toBeInTheDocument();
  expect(screen.getByText(/was not tested with this version/)).toBeInTheDocument();
  await userEvent.click(screen.getByRole('button', { name: 'Sign in' }));
  expect(signIn).toHaveBeenCalledOnce();
  expect(await screen.findByText('claude auth login')).toBeInTheDocument();

  vi.mocked(ipc.runtimeStatus).mockResolvedValue({
    ...runtime,
    account: { signedIn: true, method: 'api_key' },
  });
  window.dispatchEvent(new Event('focus'));
  expect(await screen.findByText(/may be billed separately/)).toBeInTheDocument();
});

test('shows working agents on the dashboard and in their project', async () => {
  backend.sessions = [session('1', 'Fix login', 'api'), session('2', 'Add cart', 'web')];
  renderApp('/');
  expect(await screen.findByText('None are working.')).toBeInTheDocument();
  await actAndSettle(() => backend.sendSessionStatus(sessionStatus('1', 'running')));
  const list = within(screen.getByRole('list', { name: 'Working agents' }));
  expect(list.getByText('Working…')).toBeInTheDocument();
  expect(list.getAllByRole('listitem')).toHaveLength(1);
});

test('a project shows its own sessions', async () => {
  backend.sessions = [session('1', 'Fix login', 'api'), session('2', 'Add cart', 'web')];
  renderApp('/projects/web');
  const list = within(await screen.findByRole('list', { name: 'Sessions' }));
  expect(list.getByRole('link', { name: 'Add cart' })).toBeInTheDocument();
  expect(list.queryByRole('link', { name: 'Fix login' })).not.toBeInTheDocument();
});

test('closing shows the agents that are still working', async () => {
  backend.sessions = [session('1', 'Fix login', 'api')];
  backend.sessionStatuses = [sessionStatus('1', 'stopping')];
  renderApp('/');
  await screen.findByRole('list', { name: 'Working agents' });
  await actAndSettle(() => backend.sendClosing());
  expect(await screen.findByText('Backend Developer: Fix login')).toBeInTheDocument();
});
