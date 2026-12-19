import { ErrorNotice } from '../../components/ErrorNotice';
import { Screen } from '../../components/Screen';
import type { Theme } from '../../types/generated/Theme';
import { RunnerSection } from './RunnerSection';
import { useSaveSettings, useSettings } from './useSettings';

const themes: { value: Theme; label: string }[] = [
  { value: 'dark', label: 'Dark' },
  { value: 'light', label: 'Light' },
  { value: 'system', label: 'Match system' },
];

export function SettingsScreen() {
  const settings = useSettings();
  const save = useSaveSettings();

  return (
    <Screen title="Settings">
      {settings.isPending && <p className="text-muted">Loading settings…</p>}
      {settings.isError && (
        <ErrorNotice
          title="Settings could not be loaded"
          error={settings.error}
          onRetry={() => void settings.refetch()}
        />
      )}
      {settings.data && (
        <fieldset>
          <legend className="mb-2 font-medium">Theme</legend>
          <div className="flex gap-2">
            {themes.map(({ value, label }) => (
              <label
                key={value}
                className="border-line hover:bg-raised has-checked:border-accent has-checked:bg-raised flex cursor-pointer items-center gap-2 rounded-md border px-3 py-2"
              >
                <input
                  type="radio"
                  name="theme"
                  className="accent-accent"
                  checked={settings.data.theme === value}
                  onChange={() => save.mutate({ ...settings.data, theme: value })}
                />
                {label}
              </label>
            ))}
          </div>
        </fieldset>
      )}
      {save.isError && <ErrorNotice title="The theme was not saved" error={save.error} />}
      <RunnerSection />
    </Screen>
  );
}
