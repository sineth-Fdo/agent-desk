import {
  queryOptions,
  useQuery,
  useQueryClient,
  type QueryClient,
  type QueryKey,
} from '@tanstack/react-query';
import { useEffect } from 'react';

interface Source<Status> {
  queryKey: QueryKey;
  list: () => Promise<Status[]>;
  /** Passes every change on until the returned function is called. */
  subscribe: (handler: (status: Status) => void) => () => void;
  idOf: (status: Status) => string;
  /** What is not in the list was not active since AgentDesk started. */
  initial: (id: string) => Status;
}

/**
 * States that Rust changes by itself. They are loaded once as a list and then kept up to date by
 * events, which can arrive late or while the list is on its way.
 */
export function createLiveStatuses<Status extends { version: number }>(source: Source<Status>) {
  const { queryKey, idOf } = source;

  /** Adds changes to the known statuses. A late message cannot replace a newer one. */
  const merge = (known: Status[], changes: Status[]): Status[] => {
    const latest = new Map(known.map((status) => [idOf(status), status]));
    for (const change of changes) {
      const current = latest.get(idOf(change));
      if (!current || change.version > current.version) latest.set(idOf(change), change);
    }
    return [...latest.values()];
  };
  const known = (client: QueryClient) => client.getQueryData<Status[]>(queryKey) ?? [];
  const query = (client: QueryClient) =>
    queryOptions({
      queryKey,
      queryFn: async () => merge(await source.list(), known(client)),
      // Otherwise the list is dropped while no screen shows it. The next change would then be taken
      // for the whole list, and everything else would be shown as not running.
      gcTime: Infinity,
    });

  return {
    useStatuses: () => {
      const client = useQueryClient();
      const statuses = useQuery(query(client));
      const byId = new Map(statuses.data?.map((status) => [idOf(status), status]));
      return {
        error: statuses.error,
        retry: () => void statuses.refetch(),
        /** `undefined` while nothing is known yet. */
        statusOf: (id: string): Status | undefined =>
          byId.get(id) ?? (statuses.data ? source.initial(id) : undefined),
      };
    },

    /** Keeps the statuses up to date. Used once, for the whole application. */
    useEvents: (onChange?: (client: QueryClient, status: Status) => void) => {
      const client = useQueryClient();
      useEffect(() => {
        const unsubscribe = source.subscribe((status) => {
          client.setQueryData(queryKey, merge(known(client), [status]));
          onChange?.(client, status);
        });
        // Changes are only useful on top of the whole list.
        void client.prefetchQuery(query(client));
        return unsubscribe;
      }, [client, onChange]);
    },
  };
}
