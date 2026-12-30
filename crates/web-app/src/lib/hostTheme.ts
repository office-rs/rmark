// Host chrome theme: a data attribute on <html> that theme.css maps to
// CSS variables (the app's own chrome — the canvas theme rides the SDK).

export type HostThemeMode = 'light' | 'dark';

export function applyHostTheme(mode: HostThemeMode): void {
  document.documentElement.dataset.theme = mode;
}
