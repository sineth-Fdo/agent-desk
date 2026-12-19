import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';

import { ipc } from '../../services/ipc';
import type { AppSettings } from '../../types/generated/AppSettings';

const settingsKey = ['settings'];

export function useSettings() {
  return useQuery({ queryKey: settingsKey, queryFn: ipc.getSettings });
}

export function useSaveSettings() {
  const client = useQueryClient();
  return useMutation({
    // Saves run one at a time, so the last choice wins.
    scope: { id: 'settings' },
    mutationFn: (settings: AppSettings) => ipc.setSettings(settings),
    // Applied only after Rust has saved it, so the screen never shows an unsaved choice.
    onSuccess: (_result, settings) => client.setQueryData(settingsKey, settings),
  });
}
