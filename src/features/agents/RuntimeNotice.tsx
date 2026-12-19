import { useMutation } from '@tanstack/react-query';

import { Button } from '../../components/Button';
import { ErrorNotice } from '../../components/ErrorNotice';
import { combineQueries, LoadState } from '../../components/LoadState';
import { ipc } from '../../services/ipc';
import { useRuntimeStatus } from './useAgents';

/** Whether agents can be run, and what to do if they cannot. */
export function RuntimeNotice() {
  const runtime = useRuntimeStatus();
  const signIn = useMutation({ mutationFn: ipc.openSignIn });
  const status = runtime.data;
  if (!status) {
    return <LoadState title="Claude Code could not be checked" {...combineQueries(runtime)} />;
  }
  const { name, program, version, support, account } = status;

  const checkAgain = (
    <Button busy={runtime.isFetching} onClick={() => void runtime.refetch()}>
      Check again
    </Button>
  );
  if (program === null) {
    return (
      <Problem title={`${name} is not installed`}>
        <p>
          AgentDesk did not find the program “claude” in the PATH of your login shell. Install{' '}
          {name}, then check again. After a change to your PATH, restart AgentDesk.
        </p>
        <div className="mt-3 flex">{checkAgain}</div>
      </Problem>
    );
  }
  return (
    <>
      {account?.signedIn === false && (
        <Problem title={`${name} is not signed in`}>
          <p>
            You sign in with {name} itself, in a terminal. AgentDesk never sees your password or
            token.
          </p>
          <div className="mt-3 flex gap-2">
            <Button variant="primary" busy={signIn.isPending} onClick={() => signIn.mutate()}>
              Sign in
            </Button>
            {checkAgain}
          </div>
          {signIn.data === false && (
            <p className="mt-3">
              No terminal could be opened. Open one yourself, run{' '}
              <code className="font-mono text-[13px] select-text">claude auth login</code> and check
              again.
            </p>
          )}
          {signIn.error && (
            <div className="mt-3">
              <ErrorNotice title="The sign-in could not be opened" error={signIn.error} />
            </div>
          )}
        </Problem>
      )}
      {support === 'older' && (
        <Problem title={`${name} ${version} is too old`}>
          <p>Agents may not work, or may not ask for permission. Update {name}.</p>
        </Problem>
      )}
      <p className="text-muted max-w-prose">
        {name} {version ?? '(unknown version)'}
        {account === null && '. Its sign-in could not be checked.'}
        {account?.signedIn && (
          <>
            , signed in with {account.method ?? 'an unknown method'}.{' '}
            {account.method === 'claude.ai'
              ? 'Agents use the limits of your Claude plan.'
              : 'Usage may be billed separately from a Claude plan.'}
          </>
        )}
        {support === 'newer' &&
          ' AgentDesk was not tested with this version. If something does not work, this can be the reason.'}
      </p>
    </>
  );
}

function Problem({ title, children }: { title: string; children: React.ReactNode }) {
  return (
    <div role="alert" className="border-danger bg-panel max-w-3xl rounded-md border p-4">
      <p className="text-danger mb-1 font-medium">{title}</p>
      {children}
    </div>
  );
}
