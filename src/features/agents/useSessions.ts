import { useMutation, useQuery, useQueryClient, type QueryClient } from '@tanstack/react-query';
import { useEffect, useState } from 'react';

import { createLiveStatuses } from '../../lib/liveStatuses';
import { queryKeys } from '../../lib/queryKeys';
import { ipc } from '../../services/ipc';
import type { Activity } from '../../types/generated/Activity';
import type { Decision } from '../../types/generated/Decision';
import type { Session } from '../../types/generated/Session';
import type { SessionState } from '../../types/generated/SessionState';
import type { SessionStatus } from '../../types/generated/SessionStatus';

export const isActive = (state: SessionState) => state !== 'idle' && state !== 'failed';

const statuses = createLiveStatuses<SessionStatus>({
  queryKey: queryKeys.sessionStatuses,
  list: () => ipc.listSessionStatuses(),
  subscribe: (handler) => ipc.onSessionStatus(handler),
  idOf: (status) => status.sessionId,
  initial: (sessionId) => ({
    sessionId,
    state: 'idle',
    version: 0,
    error: null,
    approvals: [],
    runtime: null,
    lastActivityAt: null,
  }),
});

/** Returns a function that looks up the current status of a session. */
export const useSessionStatuses = statuses.useStatuses;

/** Keeps the statuses up to date, and what Rust stores at the end of a run. Used once. */
export const useSessionEvents = () => statuses.useEvents(reloadWhenEnded);

function reloadWhenEnded(client: QueryClient, { sessionId, state }: SessionStatus) {
  if (!isActive(state)) void reloadSession(client, sessionId);
}

const runsKey = (id: string) => [...queryKeys.sessionRuns, id];

const reloadSession = (client: QueryClient, id: string) =>
  Promise.all([
    client.invalidateQueries({ queryKey: queryKeys.sessions }),
    client.invalidateQueries({ queryKey: runsKey(id) }),
  ]);

export function useSessions() {
  return useQuery({ queryKey: queryKeys.sessions, queryFn: ipc.listSessions });
}

/** Sessions with their current status. */
export interface LiveSession extends Session {
  status: SessionStatus;
}

/** All sessions that have, or just had, something going on. */
export function useLiveSessions(isShown: (session: LiveSession) => boolean) {
  const sessions = useSessions();
  const { statusOf, error } = useSessionStatuses();
  const shown = (sessions.data ?? []).flatMap((session) => {
    const status = statusOf(session.id);
    return status && isShown({ ...session, status }) ? [{ ...session, status }] : [];
  });
  return { isPending: sessions.isPending, error: sessions.error ?? error, shown };
}

/** The oldest first. */
export function useRuns(id: string) {
  return useQuery({ queryKey: runsKey(id), queryFn: () => ipc.listRuns(id) });
}

export interface RunActivity {
  runId: string;
  steps: Activity[];
}

/** What the agent does in the latest run. Empty after a restart, because it is not stored. */
export function useActivity(id: string): { activity: RunActivity; error: Error | null } {
  const [activity, setActivity] = useState<RunActivity>({ runId: '', steps: [] });
  const [error, setError] = useState<Error | null>(null);
  useEffect(
    () =>
      ipc.followSession(
        id,
        ({ runId, reset, steps }) =>
          setActivity((previous) => ({
            runId,
            steps: reset ? steps : [...previous.steps, ...steps],
          })),
        setError,
      ),
    [id],
  );
  return { activity, error };
}

interface NewSession {
  agentId: string;
  projectId: string;
  prompt: string;
}

export function useCreateSession() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: ({ agentId, projectId, prompt }: NewSession) =>
      ipc.createSession(agentId, projectId, prompt),
    onSettled: () => client.invalidateQueries({ queryKey: queryKeys.sessions }),
  });
}

export function useSendPrompt(id: string) {
  const client = useQueryClient();
  return useMutation({
    mutationFn: (prompt: string) => ipc.sendPrompt(id, prompt),
    onSettled: () => reloadSession(client, id),
  });
}

/** The result is visible in the session's status, so there is nothing to reload. */
export function useStopSession(id: string) {
  return useMutation({ mutationFn: (force: boolean) => ipc.stopSession(id, force) });
}

/** `onDeleted` runs before the session disappears from the list. */
export function useDeleteSession(onDeleted: () => void) {
  const client = useQueryClient();
  return useMutation({
    mutationFn: (id: string) => ipc.deleteSession(id),
    onSuccess: onDeleted,
    onSettled: () => client.invalidateQueries({ queryKey: queryKeys.sessions }),
  });
}

export function useDecide(approvalId: string) {
  return useMutation({
    mutationFn: (decision: Decision) => ipc.decideApproval(approvalId, decision),
  });
}
