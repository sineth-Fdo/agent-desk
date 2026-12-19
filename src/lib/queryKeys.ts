import type { QueryClient } from '@tanstack/react-query';

/** Shared, because a change in one feature can affect what another one shows. */
export const queryKeys = {
  agents: ['agents'],
  appInfo: ['app-info'],
  profiles: ['profiles'],
  projects: ['projects'],
  runner: ['runner'],
  runtime: ['runtime'],
  services: ['services'],
  serviceStatuses: ['service-statuses'],
  sessions: ['sessions'],
  sessionRuns: ['session-runs'],
  sessionStatuses: ['session-statuses'],
  settings: ['settings'],
  trust: ['trust'],
  workspaces: ['workspaces'],
};

/**
 * Reloads everything the user has set up. These lists refer to each other: removing a project, for
 * example, also removes it from its workspaces and hides its services and sessions.
 */
export function reloadSetup(client: QueryClient) {
  const { profiles, projects, services, sessions, trust, workspaces } = queryKeys;
  return Promise.all(
    [profiles, projects, services, sessions, trust, workspaces].map((queryKey) =>
      client.invalidateQueries({ queryKey }),
    ),
  );
}
