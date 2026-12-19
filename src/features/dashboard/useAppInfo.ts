import { useQuery } from '@tanstack/react-query';

import { ipc } from '../../services/ipc';

export function useAppInfo() {
  return useQuery({ queryKey: ['app-info'], queryFn: ipc.appInfo });
}
