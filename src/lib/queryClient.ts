import { QueryClient } from '@tanstack/react-query';

/** The backend is local: a failed call will fail again, and data changes only when Rust says so. */
export function createQueryClient() {
  return new QueryClient({
    defaultOptions: {
      queries: {
        retry: false,
        staleTime: Infinity,
        refetchOnWindowFocus: false,
        networkMode: 'always',
      },
      mutations: { networkMode: 'always' },
    },
  });
}
