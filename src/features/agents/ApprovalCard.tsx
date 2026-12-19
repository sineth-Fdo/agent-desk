import { useEffect, useState } from 'react';

import { Button } from '../../components/Button';
import { ErrorNotice } from '../../components/ErrorNotice';
import type { Approval } from '../../types/generated/Approval';
import { useDecide } from './useSessions';

/** A second click of a double click must not answer a request that has only just appeared. */
const SETTLE_TIME = 700;

interface Props {
  approval: Approval;
  /** How many other requests wait behind this one. */
  others: number;
}

/** Use the ID of the request as `key`. */
export function ApprovalCard({ approval, others }: Props) {
  const decide = useDecide(approval.id);
  const [ready, setReady] = useState(false);
  useEffect(() => {
    const timer = setTimeout(() => setReady(true), SETTLE_TIME);
    return () => clearTimeout(timer);
  }, []);
  const busy = !ready || decide.isPending || decide.isSuccess;

  return (
    <section
      aria-label="Permission request"
      className="border-danger bg-panel flex min-h-0 flex-col gap-3 rounded-md border p-4"
    >
      <p>
        The agent wants to use <strong className="font-medium">{approval.tool}</strong>
        {others > 0 && <span className="text-muted"> ({others} more waiting)</span>}
      </p>
      <pre
        // Lets keyboard users scroll.
        tabIndex={0}
        aria-label="Details"
        className="border-line bg-bg max-h-60 overflow-auto rounded-md border p-3 font-mono text-[13px] wrap-anywhere whitespace-pre-wrap select-text"
      >
        {approval.detail || 'No details were given.'}
      </pre>
      {approval.truncated && (
        <p className="text-danger">
          This is too long to show completely. Allow it only if you do not need to see the rest.
        </p>
      )}
      {decide.error && <ErrorNotice title="That did not work" error={decide.error} />}
      <div className="flex gap-2">
        <Button busy={busy} onClick={() => decide.mutate('deny')}>
          Deny
        </Button>
        <Button variant="primary" busy={busy} onClick={() => decide.mutate('allow')}>
          Allow once
        </Button>
      </div>
    </section>
  );
}
