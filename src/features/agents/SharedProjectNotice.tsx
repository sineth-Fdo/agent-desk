import { isActive, useLiveSessions } from './useSessions';

interface Props {
  projectId: string;
  /** The session that the notice is shown in. */
  except?: string;
}

/** Two agents in one directory see and change the same files. */
export function SharedProjectNotice({ projectId, except }: Props) {
  const { shown } = useLiveSessions(
    (session) =>
      session.projectId === projectId && session.id !== except && isActive(session.status.state),
  );
  const [other] = shown;
  if (!other) return null;
  return (
    <p role="status" className="max-w-prose wrap-anywhere">
      <span className="text-danger font-medium">
        {other.agentName} is already working in this project
      </span>{' '}
      (“{other.title}”). Both would change the same files and can undo each other’s work.
    </p>
  );
}
