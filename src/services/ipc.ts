import { Channel, invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';

import type { AppError } from '../types/generated/AppError';
import type { AppInfo } from '../types/generated/AppInfo';
import type { AppSettings } from '../types/generated/AppSettings';
import type { LogBatch } from '../types/generated/LogBatch';
import type { LogMatches } from '../types/generated/LogMatches';
import type { Profile } from '../types/generated/Profile';
import type { ProfileDetails } from '../types/generated/ProfileDetails';
import type { Project } from '../types/generated/Project';
import type { RunnerStatus } from '../types/generated/RunnerStatus';
import type { Service } from '../types/generated/Service';
import type { ServiceDetails } from '../types/generated/ServiceDetails';
import type { ServiceStatus } from '../types/generated/ServiceStatus';
import type { Workspace } from '../types/generated/Workspace';
import type { WorkspaceDetails } from '../types/generated/WorkspaceDetails';

/** A failed command. `code` is stable; `message` is written for the user. */
export class IpcError extends Error {
  readonly code: AppError['code'];
  readonly details: string | undefined;

  constructor(error: AppError) {
    super(error.message);
    this.name = 'IpcError';
    this.code = error.code;
    this.details = error.details;
  }
}

function isAppError(value: unknown): value is AppError {
  return typeof value === 'object' && value !== null && 'code' in value && 'message' in value;
}

async function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  try {
    return await invoke<T>(command, args);
  } catch (error) {
    if (isAppError(error)) throw new IpcError(error);
    // Tauri reports a rejected call, such as one with invalid arguments, as plain text.
    throw new IpcError({
      code: 'INTERNAL',
      message: 'AgentDesk could not complete the request.',
      details: error instanceof Error ? error.message : String(error),
    });
  }
}

/** Calls `handler` for each event until the returned function is called. */
function subscribe<T>(event: string, handler: (payload: T) => void): () => void {
  let active = true;
  const registration = listen<T>(event, ({ payload }) => {
    if (active) handler(payload);
  });
  return () => {
    active = false;
    void registration.then((unlisten) => unlisten());
  };
}

/** The only place in the frontend that talks to Rust. */
export const ipc = {
  appInfo: () => call<AppInfo>('app_info'),
  /** Opens the system's directory chooser. Resolves to `null` if the user cancels. */
  pickProjectDirectory: () => call<string | null>('project_pick_directory'),
  addProject: (path: string) => call<Project>('project_add', { path }),
  listProjects: () => call<Project[]>('project_list'),
  renameProject: (id: string, name: string) => call<null>('project_rename', { id, name }),
  removeProject: (id: string) => call<null>('project_remove', { id }),
  getSettings: () => call<AppSettings>('settings_get'),
  setSettings: (settings: AppSettings) => call<null>('settings_set', { settings }),
  listWorkspaces: () => call<Workspace[]>('workspace_list'),
  /** Resolves to the ID of the new workspace. */
  createWorkspace: (details: WorkspaceDetails) => call<string>('workspace_create', { details }),
  updateWorkspace: (id: string, details: WorkspaceDetails) =>
    call<null>('workspace_update', { id, details }),
  deleteWorkspace: (id: string) => call<null>('workspace_delete', { id }),
  /** Starts the services of a profile, or all services of the workspace's projects. */
  startWorkspace: (id: string, profileId: string | null) =>
    call<null>('workspace_start', { id, profileId }),
  /** Resolves when all services of the workspace have stopped. */
  stopWorkspace: (id: string) => call<null>('workspace_stop', { id }),

  listServices: () => call<Service[]>('service_list'),
  /** Includes the variables, so only the form that edits them may ask for this. */
  getService: (id: string) => call<ServiceDetails>('service_get', { id }),
  /** Resolves to the ID of the new service. */
  createService: (projectId: string, details: ServiceDetails) =>
    call<string>('service_create', { projectId, details }),
  updateService: (id: string, details: ServiceDetails) =>
    call<null>('service_update', { id, details }),
  deleteService: (id: string) => call<null>('service_delete', { id }),
  /** Starts the service and what it depends on. Its status tells how that goes. */
  startService: (id: string) => call<null>('service_start', { id }),
  /** Resolves when the service has stopped. `force` kills it without waiting. */
  stopService: (id: string, force: boolean) => call<null>('service_stop', { id, force }),
  restartService: (id: string) => call<null>('service_restart', { id }),
  /** Services that are not in the list are stopped. */
  listServiceStatuses: () => call<ServiceStatus[]>('service_status_list'),
  onServiceStatus: (handler: (status: ServiceStatus) => void) =>
    subscribe('service://status', handler),

  /** Passes existing and new output to `onBatch` until the returned function is called. */
  followLog: (
    serviceId: string,
    onBatch: (batch: LogBatch) => void,
    onError: (error: Error) => void,
  ) => {
    let active = true;
    const channel = new Channel<LogBatch>((batch) => {
      if (active) onBatch(batch);
    });
    const viewer = call<number>('log_follow', { serviceId, channel });
    viewer.catch((error: unknown) => {
      if (active && error instanceof Error) onError(error);
    });
    return () => {
      active = false;
      viewer.then((viewer) => call('log_unfollow', { viewer })).catch(() => undefined);
    };
  },
  /** Searches the whole output of the latest run. */
  searchLog: (serviceId: string, text: string) =>
    call<LogMatches>('log_search', { serviceId, text }),

  listProfiles: () => call<Profile[]>('profile_list'),
  /** Resolves to the ID of the new profile. */
  createProfile: (workspaceId: string, details: ProfileDetails) =>
    call<string>('profile_create', { workspaceId, details }),
  updateProfile: (id: string, details: ProfileDetails) =>
    call<null>('profile_update', { id, details }),
  deleteProfile: (id: string) => call<null>('profile_delete', { id }),

  runnerStatus: () => call<RunnerStatus>('runner_status'),
  /** AgentDesk is waiting for its services to stop before it closes. */
  onClosing: (handler: () => void) => subscribe('app://closing', handler),
  forceClose: () => call<null>('app_force_close'),
};
