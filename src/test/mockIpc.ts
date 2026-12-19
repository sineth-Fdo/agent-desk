import { act } from '@testing-library/react';
import { vi } from 'vitest';

import { ipc } from '../services/ipc';
import type { ActivityBatch } from '../types/generated/ActivityBatch';
import type { Agent } from '../types/generated/Agent';
import type { LogBatch } from '../types/generated/LogBatch';
import type { Profile } from '../types/generated/Profile';
import type { Project } from '../types/generated/Project';
import type { RuntimeStatus } from '../types/generated/RuntimeStatus';
import type { Service } from '../types/generated/Service';
import type { ServiceStatus } from '../types/generated/ServiceStatus';
import type { Session } from '../types/generated/Session';
import type { SessionStatus } from '../types/generated/SessionStatus';
import type { Workspace } from '../types/generated/Workspace';

export const project = (id: string, name: string): Project => ({
  id,
  name,
  path: `/code/${id}`,
  status: 'available',
  gitRoot: `/code/${id}`,
  technologies: [],
});

export const service = (id: string, name: string, projectId: string): Service => ({
  id,
  projectId,
  name,
  command: `run ${id}`,
  expectedPort: null,
  dependsOn: [],
});

export const status = (
  serviceId: string,
  state: ServiceStatus['state'],
  changes: Partial<ServiceStatus> = {},
): ServiceStatus => ({
  serviceId,
  state,
  version: 1,
  failure: null,
  ports: [],
  forced: false,
  ...changes,
});

export const agent = (id: string, name: string): Agent => ({
  id,
  name,
  model: null,
  instructions: '',
  permissionMode: 'default',
});

export const session = (
  id: string,
  title: string,
  projectId: string,
  changes: Partial<Session> = {},
): Session => ({
  id,
  agentId: 'backend',
  agentName: 'Backend Developer',
  agentDeleted: false,
  projectId,
  title,
  lastActivityAt: 0,
  lastOutcome: 'completed',
  ...changes,
});

export const sessionStatus = (
  sessionId: string,
  state: SessionStatus['state'],
  changes: Partial<SessionStatus> = {},
): SessionStatus => ({
  sessionId,
  state,
  version: 1,
  error: null,
  approvals: [],
  runtime: null,
  lastActivityAt: null,
  ...changes,
});

export const runtime: RuntimeStatus = {
  name: 'Claude Code',
  program: '/bin/claude',
  version: '2.1.351',
  support: 'supported',
  account: { signedIn: true, method: 'claude.ai' },
};

const noop = (): void => undefined;

/**
 * Replaces every call to Rust. The lists can be changed by a test, and the returned functions send
 * what Rust would send by itself.
 */
export function mockIpc() {
  const backend = {
    projects: [] as Project[],
    services: [] as Service[],
    workspaces: [] as Workspace[],
    profiles: [] as Profile[],
    statuses: [] as ServiceStatus[],
    agents: [] as Agent[],
    sessions: [] as Session[],
    sessionStatuses: [] as SessionStatus[],
    sendSessionStatus: noop as (status: SessionStatus) => void,
    sendActivity: noop as (batch: ActivityBatch) => void,
    sendStatus: noop as (status: ServiceStatus) => void,
    sendLog: noop as (batch: LogBatch) => void,
    sendClosing: noop,
  };
  for (const [name, value] of Object.entries(ipc)) {
    if (typeof value === 'function') {
      // TypeScript cannot work with the type of all functions at once.
      vi.spyOn(ipc as unknown as Record<string, () => unknown>, name).mockRejectedValue(
        new Error(`${name} is not expected in this test`),
      );
    }
  }
  vi.spyOn(ipc, 'appInfo').mockResolvedValue({
    version: '0.1.0',
    dataDir: '/data',
    database: { path: '/data/agentdesk.db', schemaVersion: 1, sqliteVersion: '3.50.0' },
  });
  vi.spyOn(ipc, 'getSettings').mockResolvedValue({ theme: 'dark' });
  vi.spyOn(ipc, 'runnerStatus').mockResolvedValue({
    containment: 'scope',
    environmentProblem: null,
  });
  vi.spyOn(ipc, 'listProjects').mockImplementation(() => Promise.resolve(backend.projects));
  vi.spyOn(ipc, 'listServices').mockImplementation(() => Promise.resolve(backend.services));
  vi.spyOn(ipc, 'listWorkspaces').mockImplementation(() => Promise.resolve(backend.workspaces));
  vi.spyOn(ipc, 'listProfiles').mockImplementation(() => Promise.resolve(backend.profiles));
  vi.spyOn(ipc, 'listServiceStatuses').mockImplementation(() =>
    Promise.resolve(backend.statuses),
  );
  vi.spyOn(ipc, 'onServiceStatus').mockImplementation((handler) => {
    backend.sendStatus = handler;
    return noop;
  });
  vi.spyOn(ipc, 'runtimeStatus').mockResolvedValue(runtime);
  vi.spyOn(ipc, 'listAgents').mockImplementation(() => Promise.resolve(backend.agents));
  vi.spyOn(ipc, 'listSessions').mockImplementation(() => Promise.resolve(backend.sessions));
  vi.spyOn(ipc, 'listSessionStatuses').mockImplementation(() =>
    Promise.resolve(backend.sessionStatuses),
  );
  vi.spyOn(ipc, 'listRuns').mockResolvedValue([]);
  vi.spyOn(ipc, 'getTrust').mockResolvedValue({
    trusted: false,
    configuration: { hooks: [], servers: [], settings: [], guidance: [], unreadable: [] },
  });
  vi.spyOn(ipc, 'onSessionStatus').mockImplementation((handler) => {
    backend.sendSessionStatus = handler;
    return noop;
  });
  vi.spyOn(ipc, 'followSession').mockImplementation((_id, onBatch) => {
    backend.sendActivity = onBatch;
    return noop;
  });
  vi.spyOn(ipc, 'onClosing').mockImplementation((handler) => {
    backend.sendClosing = handler;
    return noop;
  });
  vi.spyOn(ipc, 'followLog').mockImplementation((_id, onBatch) => {
    backend.sendLog = onBatch;
    return noop;
  });
  return backend;
}

/** Runs `send` and waits until the screen shows the result. */
export const actAndSettle = (send: () => void) =>
  act(async () => {
    send();
    // The query client reports its changes in the next task.
    await new Promise((resolve) => setTimeout(resolve));
  });
