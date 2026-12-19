import { ButtonLink } from './Button';
import { Screen } from './Screen';

interface Props {
  /** What was looked for, such as "workspace". */
  what: string;
  backTo: string;
  backLabel: string;
}

export function NotFoundScreen({ what, backTo, backLabel }: Props) {
  return (
    <Screen title={`${what[0]?.toUpperCase()}${what.slice(1)}`}>
      <p>This {what} no longer exists.</p>
      <div className="flex">
        <ButtonLink to={backTo}>{backLabel}</ButtonLink>
      </div>
    </Screen>
  );
}
