import { Route, Routes } from 'react-router';

import { AppLayout } from './components/AppLayout';
import { PlannedScreen } from './components/PlannedScreen';
import { DashboardScreen } from './features/dashboard/DashboardScreen';
import { SettingsScreen } from './features/settings/SettingsScreen';
import { useSettings } from './features/settings/useSettings';
import { useTheme } from './features/settings/useTheme';

const planned = [
  {
    path: 'workspaces',
    title: 'Workspaces',
    purpose: 'Group the projects and services you use together.',
    phase: 3,
  },
  {
    path: 'projects',
    title: 'Projects',
    purpose: 'Register repositories that are already on this computer.',
    phase: 2,
  },
  {
    path: 'agents',
    title: 'AI Agents',
    purpose: 'Run Claude Code sessions in your projects.',
    phase: 5,
  },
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

  return (
    <Routes>
      <Route element={<AppLayout />}>
        <Route index element={<DashboardScreen />} />
        {planned.map(({ path, ...screen }) => (
          <Route key={path} path={path} element={<PlannedScreen {...screen} />} />
        ))}
        <Route path="settings" element={<SettingsScreen />} />
      </Route>
    </Routes>
  );
}
