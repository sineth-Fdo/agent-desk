import { ErrorNotice } from './ErrorNotice';

/** The parts of a query that matter here. */
interface Query {
  data: unknown;
  error: Error | null;
  isError: boolean;
  refetch: () => Promise<unknown>;
}

export interface Loading {
  /** Something is still missing that was never loaded. */
  isLoading: boolean;
  error: Error | null;
  retry: () => void;
}

/** The state of data that comes from several queries. */
export function combineQueries(...queries: Query[]): Loading {
  return {
    isLoading: queries.some(({ data, error }) => data === undefined && !error),
    error: queries.find(({ error }) => error)?.error ?? null,
    retry: () => queries.filter(({ isError }) => isError).forEach((query) => void query.refetch()),
  };
}

/** Shows that data is loading, or why it could not be loaded. */
export function LoadState({ title, isLoading, error, retry }: Loading & { title: string }) {
  if (error) return <ErrorNotice title={title} error={error} onRetry={retry} />;
  return isLoading ? <p className="text-muted">Loading…</p> : null;
}
