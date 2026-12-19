import { invoke } from '@tauri-apps/api/core';

import type { AppError } from '../types/generated/AppError';
import type { AppInfo } from '../types/generated/AppInfo';
import type { AppSettings } from '../types/generated/AppSettings';
import type { Project } from '../types/generated/Project';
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
};
