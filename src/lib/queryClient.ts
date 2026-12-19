import { focusManager, QueryClient } from '@tanstack/react-query';

// By default only a hidden page that becomes visible counts as focused. A desktop window usually
// stays visible behind others, so use the window's own focus event.
focusManager.setEventListener((setFocused) => {
  const onFocus = () => setFocused();
  window.addEventListener('focus', onFocus);
  return () => window.removeEventListener('focus', onFocus);
});

/** The backend is local: a failed call will fail again, and most data changes only through Rust. */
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
