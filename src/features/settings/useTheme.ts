import { useEffect } from 'react';

import type { Theme } from '../../types/generated/Theme';

/** Sets the theme on the document, following the system when asked to. */
export function useTheme(theme: Theme) {
  useEffect(() => {
    const systemLight = window.matchMedia('(prefers-color-scheme: light)');
    const apply = () => {
      const system = systemLight.matches ? 'light' : 'dark';
      document.documentElement.dataset.theme = theme === 'system' ? system : theme;
    };
    apply();
    systemLight.addEventListener('change', apply);
    return () => systemLight.removeEventListener('change', apply);
  }, [theme]);
}
