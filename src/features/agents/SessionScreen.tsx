import { useLayoutEffect, useRef, useState, type SyntheticEvent } from 'react';
import { Link, useNavigate, useParams } from 'react-router';

import { Button } from '../../components/Button';
import { Confirmation } from '../../components/Confirmation';
import { ErrorNotice } from '../../components/ErrorNotice';
import { TextArea } from '../../components/fields';
import { combineQueries, LoadState } from '../../components/LoadState';
import { NotFoundScreen } from '../../components/NotFoundScreen';
import { Screen } from '../../components/Screen';
import type { Session } from '../../types/generated/Session';
import type { SessionStatus } from '../../types/generated/SessionStatus';
import { useProjects } from '../projects/useProjects';
import { ApprovalCard } from './ApprovalCard';
import { Conversation } from './Conversation';
import { RuntimeNotice } from './RuntimeNotice';
import { SessionStatusText } from './SessionStatusText';
import { SharedProjectNotice } from './SharedProjectNotice';
import { submitOnCtrlEnter } from './submitOnCtrlEnter';
import {
  isActive,
  useActivity,
  useDeleteSession,
  useRuns,
  useSendPrompt,
  useSessions,
  useSessionStatuses,
  useStopSession,
} from './useSessions';

/** How close to the end still counts as following the conversation. */
const END_TOLERANCE = 40;

export function SessionScreen() {
  const { sessionId } = useParams();
  const sessions = useSessions();
  const session = sessions.data?.find(({ id }) => id === sessionId);
  if (session) return <Details key={session.id} session={session} />;
  // A session that was just created is not in the list yet, and a failed refresh proves nothing.
  if (sessions.data && !sessions.error && !sessions.isFetching) {
    return <NotFoundScreen what="session" backTo="/agents" backLabel="Show all sessions" />;
  }
  return (
    <Screen title="Session">
      <LoadState title="The session could not be loaded" {...combineQueries(sessions)} />
    </Screen>
  );
}

function Details({ session }: { session: Session }) {
  const { statusOf, error, retry } = useSessionStatuses();
  const status = statusOf(session.id);
  const projects = useProjects();
  const project = projects.data?.find(({ id }) => id === session.projectId);
  const runs = useRuns(session.id);
  const { activity, error: activityError } = useActivity(session.id);
  const [approval, ...others] = status?.approvals ?? [];
  const lastError = runs.data?.at(-1)?.error?.code;

  return (
    <Screen
      title={session.title}
      fill
      actions={<SessionActions session={session} status={status} />}
    >
      <div className="text-muted -mt-4 flex flex-wrap items-center gap-x-3 gap-y-1 text-xs">
        {/* Read out when it changes. */}
        <span role="status">
          <SessionStatusText status={status} lastOutcome={session.lastOutcome} />
        </span>
        <span className="wrap-anywhere">
          {session.agentName} in{' '}
          <Link to={`/projects/${session.projectId}`} draggable={false} className="hover:underline">
            {project?.name ?? 'a project'}
          </Link>
        </span>
        {status?.runtime && (
          <span className="wrap-anywhere">
            {status.runtime.model}, Claude Code {status.runtime.version}
          </span>
        )}
      </div>
      <LoadState
        title="The session could not be loaded"
        isLoading={runs.isPending}
        error={runs.error ?? error ?? activityError}
        retry={() => {
          void runs.refetch();
          retry();
        }}
      />
      {runs.data && (
        // A new prompt shows the end again, also if the user has scrolled up.
        <Scroller key={runs.data.length}>
          <Conversation runs={runs.data} activity={activity} projectPath={project?.path} />
        </Scroller>
      )}
      {approval && <ApprovalCard key={approval.id} approval={approval} others={others.length} />}
      {status?.state === 'unknown' && (
        <p className="text-muted max-w-prose">
          AgentDesk did not close normally while this agent was working. What it does cannot be
          shown any more. Stop it to continue the session.
        </p>
      )}
      {lastError === 'sign_in_required' && <RuntimeNotice />}
      {lastError === 'conversation_not_found' ? (
        <div className="flex">
          <Link
            to={`/agents/sessions/new?agent=${session.agentId}&project=${session.projectId}`}
            draggable={false}
            className="text-accent underline"
          >
            Start a new session
          </Link>
        </div>
      ) : session.agentDeleted ? (
        <p className="text-muted">The agent was deleted, so this session cannot be continued.</p>
      ) : (
        <PromptForm session={session} status={status} />
      )}
    </Screen>
  );
}

/** Keeps the end in view until the user scrolls up. */
function Scroller({ children }: { children: React.ReactNode }) {
  const element = useRef<HTMLDivElement>(null);
  const following = useRef(true);
  useLayoutEffect(() => {
    if (following.current && element.current) {
      element.current.scrollTop = element.current.scrollHeight;
    }
  });
  return (
    <div
      ref={element}
      // Lets keyboard users scroll.
      tabIndex={0}
      role="region"
      aria-label="Messages"
      className="min-h-24 flex-1 overflow-auto"
      onScroll={({ currentTarget }) => {
        const { scrollHeight, scrollTop, clientHeight } = currentTarget;
        following.current = scrollHeight - scrollTop - clientHeight <= END_TOLERANCE;
      }}
    >
      {children}
    </div>
  );
}

interface Props {
  session: Session;
  status: SessionStatus | undefined;
}

function PromptForm({ session, status }: Props) {
  const [prompt, setPrompt] = useState('');
  const send = useSendPrompt(session.id);
  const active = status === undefined || isActive(status.state);

  const submit = (event: SyntheticEvent) => {
    event.preventDefault();
    if (active || send.isPending) return;
    send.mutate(prompt, { onSuccess: () => setPrompt('') });
  };
  return (
    <form onSubmit={submit} className="flex flex-col gap-2">
      {!active && <SharedProjectNotice projectId={session.projectId} except={session.id} />}
      <TextArea
        label="Next prompt (Ctrl+Enter sends it)"
        value={prompt}
        onChange={(event) => setPrompt(event.target.value)}
        onKeyDown={submitOnCtrlEnter}
      />
      {send.error && <ErrorNotice title="The prompt was not sent" error={send.error} />}
      <div className="flex">
        <Button type="submit" variant="primary" busy={active || send.isPending}>
          Send
        </Button>
      </div>
    </form>
  );
}

function SessionActions({ session, status }: Props) {
  const [confirming, setConfirming] = useState(false);
  const deleteButton = useRef<HTMLButtonElement>(null);
  const stop = useStopSession(session.id);
  const navigate = useNavigate();
  const remove = useDeleteSession(() => void navigate('/agents', { replace: true }));
  const active = status !== undefined && isActive(status.state);
  const stopping = status?.state === 'stopping';

  if (confirming) {
    return (
      <div className="border-line bg-panel max-w-md rounded-md border p-4">
        <Confirmation
          confirmLabel="Delete session"
          errorTitle="The session was not deleted"
          error={remove.error}
          busy={remove.isPending}
          onConfirm={() => remove.mutate(session.id)}
          onCancel={() => setConfirming(false)}
        >
          Delete this session from AgentDesk? This cannot be undone. The project and Claude Code’s
          own history are not touched.
        </Confirmation>
      </div>
    );
  }
  return (
    <div className="flex flex-col items-end gap-2">
      <div className="flex gap-2">
        <Button
          variant={stopping ? 'danger' : 'default'}
          busy={!active}
          onClick={() => stop.mutate(stopping)}
        >
          {stopping ? 'Kill now' : 'Stop'}
        </Button>
        <Button ref={deleteButton} busy={active} onClick={() => setConfirming(true)}>
          Delete
        </Button>
      </div>
      {stop.error && <ErrorNotice title="The agent was not stopped" error={stop.error} />}
    </div>
  );
}
