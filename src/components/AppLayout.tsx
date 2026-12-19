import {
  Activity,
  Bot,
  FolderGit2,
  GitCompare,
  LayoutDashboard,
  Layers,
  ListChecks,
  Settings,
  type LucideIcon,
} from 'lucide-react';
import { useLayoutEffect, useRef } from 'react';
import { NavLink, Outlet, useLocation } from 'react-router';

import { ApprovalBanner } from '../features/agents/ApprovalBanner';
import { useAppInfo } from '../features/dashboard/useAppInfo';
import { ErrorBoundary } from './ErrorBoundary';

const items: { to: string; label: string; icon: LucideIcon }[] = [
  { to: '/', label: 'Dashboard', icon: LayoutDashboard },
  { to: '/workspaces', label: 'Workspaces', icon: Layers },
  { to: '/projects', label: 'Projects', icon: FolderGit2 },
  { to: '/agents', label: 'AI Agents', icon: Bot },
  { to: '/tasks', label: 'Tasks', icon: ListChecks },
  { to: '/activity', label: 'Activity', icon: Activity },
  { to: '/git', label: 'Git Changes', icon: GitCompare },
  { to: '/settings', label: 'Settings', icon: Settings },
];

export function AppLayout() {
  const { pathname } = useLocation();
  const main = useRef<HTMLElement>(null);
  const previousPath = useRef(pathname);

  useLayoutEffect(() => {
    if (previousPath.current === pathname || !main.current) return;
    previousPath.current = pathname;
    // All screens share this element, so it would keep the scroll position of the previous one.
    main.current.scrollTop = 0;
    // A link inside a screen disappears with it. Keyboard users then continue in the new screen
    // instead of at the top of the window.
    if (document.activeElement === document.body) main.current.focus();
  }, [pathname]);

  return (
    <div className="grid h-screen grid-cols-[13rem_1fr] grid-rows-[1fr_auto] select-none">
      <nav aria-label="Main" className="border-line bg-panel border-r p-2">
        <ul className="flex flex-col gap-0.5">
          {items.map(({ to, label, icon: Icon }) => (
            <li key={to}>
              <NavLink
                to={to}
                end={to === '/'}
                draggable={false}
                className="text-muted hover:bg-raised hover:text-text aria-[current=page]:bg-raised aria-[current=page]:text-text aria-[current=page]:[&_svg]:text-accent flex items-center gap-2.5 rounded-md px-3 py-2"
              >
                <Icon size={16} aria-hidden />
                {label}
              </NavLink>
            </li>
          ))}
        </ul>
      </nav>
      <div className="flex min-h-0 min-w-0 flex-col">
        <ApprovalBanner />
        <main ref={main} tabIndex={-1} className="min-h-0 flex-1 overflow-auto outline-none">
          {/* Keyed by path, so a screen that failed does not block the others. */}
          <ErrorBoundary key={pathname}>
            <Outlet />
          </ErrorBoundary>
        </main>
      </div>
      <StatusBar />
    </div>
  );
}

function StatusBar() {
  const info = useAppInfo();
  return (
    <footer className="border-line bg-panel text-muted col-span-2 flex justify-between border-t px-3 py-1 text-xs">
      <span role="status">
        {info.isPending && 'Connecting to the database…'}
        {info.isError && <span className="text-danger">Database unavailable</span>}
        {info.data && 'Database ready'}
      </span>
      {info.data && <span>AgentDesk {info.data.version}</span>}
    </footer>
  );
}
