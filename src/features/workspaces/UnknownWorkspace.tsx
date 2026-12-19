import { NotFoundScreen } from '../../components/NotFoundScreen';

export function UnknownWorkspace() {
  return (
    <NotFoundScreen what="workspace" backTo="/workspaces" backLabel="Show all workspaces" />
  );
}
