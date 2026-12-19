import { useEffect, useState } from 'react';
import { Route, Routes } from 'react-router';

import { AppLayout } from './components/AppLayout';
import { PlannedScreen } from './components/PlannedScreen';
import { AgentFormScreen } from './features/agents/AgentFormScreen';
import { AgentsScreen } from './features/agents/AgentsScreen';
import { NewSessionScreen } from './features/agents/NewSessionScreen';
import { SessionScreen } from './features/agents/SessionScreen';
import { useSessionEvents } from './features/agents/useSessions';
import { DashboardScreen } from './features/dashboard/DashboardScreen';
import { ProjectScreen } from './features/projects/ProjectScreen';
import { ProjectsScreen } from './features/projects/ProjectsScreen';
import { ClosingScreen } from './features/services/ClosingScreen';
import { ServiceFormScreen } from './features/services/ServiceFormScreen';
import { ServiceScreen } from './features/services/ServiceScreen';
import { useServiceEvents } from './features/services/useServices';
import { SettingsScreen } from './features/settings/SettingsScreen';
import { useSettings } from './features/settings/useSettings';
import { useTheme } from './features/settings/useTheme';
import { ProfileFormScreen } from './features/workspaces/ProfileFormScreen';
import { WorkspaceFormScreen } from './features/workspaces/WorkspaceFormScreen';
import { WorkspaceScreen } from './features/workspaces/WorkspaceScreen';
import { WorkspacesScreen } from './features/workspaces/WorkspacesScreen';
import { ipc } from './services/ipc';

const planned = [
  {
    path: 'tasks',
    title: 'Tasks',
    purpose: 'Plan work, set dependencies and assign it to agents.',
    phase: 8,
  },
  {
    path: 'activity',
    title: 'Activity',
    purpose: 'See what your agents did, in order.',
    phase: 6,
  },
  {
    path: 'git',
    title: 'Git Changes',
    purpose: 'Review uncommitted changes in your projects.',
    phase: 7,
  },
];

export function App() {
  const settings = useSettings();
  useTheme(settings.data?.theme ?? 'dark');
  useServiceEvents();
  useSessionEvents();
  const [isClosing, setIsClosing] = useState(false);
  useEffect(() => ipc.onClosing(() => setIsClosing(true)), []);
  if (isClosing) return <ClosingScreen />;

  return (
    <Routes>
      <Route element={<AppLayout />}>
        <Route index element={<DashboardScreen />} />
        {planned.map(({ path, ...screen }) => (
          <Route key={path} path={path} element={<PlannedScreen {...screen} />} />
        ))}
        <Route path="workspaces">
          <Route index element={<WorkspacesScreen />} />
          <Route path="new" element={<WorkspaceFormScreen />} />
          <Route path=":id" element={<WorkspaceScreen />} />
          <Route path=":id/edit" element={<WorkspaceFormScreen />} />
          <Route path=":id/profiles/new" element={<ProfileFormScreen />} />
          <Route path=":id/profiles/:profileId" element={<ProfileFormScreen />} />
        </Route>
        <Route path="projects">
          <Route index element={<ProjectsScreen />} />
          <Route path=":projectId" element={<ProjectScreen />} />
          <Route path=":projectId/services/new" element={<ServiceFormScreen />} />
          <Route path=":projectId/services/:serviceId" element={<ServiceScreen />} />
          <Route path=":projectId/services/:serviceId/edit" element={<ServiceFormScreen />} />
        </Route>
        <Route path="agents">
          <Route index element={<AgentsScreen />} />
          <Route path="new" element={<AgentFormScreen />} />
          <Route path=":agentId/edit" element={<AgentFormScreen />} />
          <Route path="sessions/new" element={<NewSessionScreen />} />
          <Route path="sessions/:sessionId" element={<SessionScreen />} />
        </Route>
        <Route path="settings" element={<SettingsScreen />} />
      </Route>
    </Routes>
  );
}
