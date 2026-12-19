import type { QueryClient } from '@tanstack/react-query';

/** Shared, because a change in one feature can affect what another one shows. */
export const queryKeys = {
  appInfo: ['app-info'],
  profiles: ['profiles'],
  projects: ['projects'],
  runner: ['runner'],
  services: ['services'],
  serviceStatuses: ['service-statuses'],
  settings: ['settings'],
  workspaces: ['workspaces'],
};

/**
 * Reloads everything the user has set up. These lists refer to each other: removing a project, for
 * example, also removes it from its workspaces and hides its services.
 */
export function reloadSetup(client: QueryClient) {
  const { profiles, projects, services, workspaces } = queryKeys;
  return Promise.all(
    [profiles, projects, services, workspaces].map((queryKey) =>
      client.invalidateQueries({ queryKey }),
    ),
  );
}
