import { ErrorNotice } from '../../components/ErrorNotice';
import { Screen } from '../../components/Screen';
import { RunningAgents } from '../agents/RunningAgents';
import { RunningServices } from '../services/RunningServices';
import { ProjectsSummary } from './ProjectsSummary';
import { useAppInfo } from './useAppInfo';

export function DashboardScreen() {
  const info = useAppInfo();

  return (
    <Screen title="Dashboard">
      <RunningServices />
      <RunningAgents />
      <ProjectsSummary />
      {info.isPending && <p className="text-muted">Loading…</p>}
      {info.isError && (
        <ErrorNotice
          title="AgentDesk is not ready"
          error={info.error}
          onRetry={() => void info.refetch()}
        />
      )}
      {info.data && (
        <section aria-labelledby="system-heading" className="max-w-3xl">
          <h2 id="system-heading" className="mb-2 font-medium">
            System
          </h2>
          <dl className="border-line bg-panel divide-line divide-y rounded-md border">
            <Row label="AgentDesk" value={info.data.version} />
            <Row label="Database" value={info.data.database.path} />
            <Row label="Database version" value={String(info.data.database.schemaVersion)} />
            <Row label="SQLite" value={info.data.database.sqliteVersion} />
          </dl>
        </section>
      )}
    </Screen>
  );
}

function Row({ label, value }: { label: string; value: string }) {
  return (
    <div className="flex gap-4 px-4 py-2.5">
      <dt className="text-muted w-36 shrink-0">{label}</dt>
      <dd className="min-w-0 font-mono text-[13px] break-all select-text">{value}</dd>
    </div>
  );
}
