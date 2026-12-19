import { useRef } from 'react';

import { Button } from '../../components/Button';
import type { ServiceStatus } from '../../types/generated/ServiceStatus';
import { isActive, type ServiceAction } from './useServices';

interface Props {
  status: ServiceStatus | undefined;
  isPending: boolean;
  onAction: (action: ServiceAction) => void;
}

/**
 * The buttons stay in place and are only switched off. If Start turned into Stop, a double click
 * would do both, and the keyboard focus would be lost.
 */
export function ServiceControls({ status, isPending, onAction }: Props) {
  const startButton = useRef<HTMLButtonElement>(null);
  const state = status?.state;
  const canStop = state === 'starting' || state === 'running' || state === 'unknown';
  return (
    <div className="flex shrink-0 gap-2">
      {state === 'stopping' && (
        <Button
          variant="danger"
          onClick={() => {
            onAction('force');
            // This button disappears.
            startButton.current?.focus();
          }}
        >
          Kill now
        </Button>
      )}
      <Button
        ref={startButton}
        busy={state === undefined || isActive(state) || isPending}
        onClick={() => onAction('start')}
      >
        Start
      </Button>
      <Button busy={!canStop} onClick={() => onAction('stop')}>
        Stop
      </Button>
      <Button busy={state !== 'running' || isPending} onClick={() => onAction('restart')}>
        Restart
      </Button>
    </div>
  );
}
