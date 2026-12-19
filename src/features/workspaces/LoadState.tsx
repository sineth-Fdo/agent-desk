import { ErrorNotice } from '../../components/ErrorNotice';
import type { useWorkspaceData } from './useWorkspaces';

/** Shows that the data is loading, or why it could not be loaded. */
export function LoadState({ data, error, retry }: ReturnType<typeof useWorkspaceData>) {
  if (error) {
    return <ErrorNotice title="Workspaces could not be loaded" error={error} onRetry={retry} />;
  }
  return data ? null : <p className="text-muted">Loading…</p>;
}
