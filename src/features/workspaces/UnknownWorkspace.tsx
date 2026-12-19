import { ButtonLink } from '../../components/Button';
import { Screen } from '../../components/Screen';

export function UnknownWorkspace() {
  return (
    <Screen title="Workspace">
      <p>This workspace no longer exists.</p>
      <div className="flex">
        <ButtonLink to="/workspaces">Show all workspaces</ButtonLink>
      </div>
    </Screen>
  );
}
