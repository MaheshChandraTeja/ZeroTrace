
import { ref, watchEffect, onMounted } from 'vue';

export type ThemeChoice = 'light' | 'dark' | 'system';

const STORAGE_KEY = 'zerotrace.theme';

const choice = ref<ThemeChoice>('system');
const isDark = ref(false);

function apply(theme: ThemeChoice) {
  const prefersDark = window.matchMedia?.('(prefers-color-scheme: dark)').matches ?? false;

  const resolvedDark = theme === 'system' ? prefersDark : theme === 'dark';
  isDark.value = resolvedDark;

  const root = document.documentElement;
  root.dataset.theme = resolvedDark ? 'dark' : 'light';
}

export function useTheme() {
  onMounted(() => {
    const saved = (localStorage.getItem(STORAGE_KEY) as ThemeChoice | null) ?? 'system';
    choice.value = saved;
    apply(saved);

    const mm = window.matchMedia('(prefers-color-scheme: dark)');
    const cb = () => { if (choice.value === 'system') apply('system'); };
    mm.addEventListener?.('change', cb);
  });

  watchEffect(() => {
    localStorage.setItem(STORAGE_KEY, choice.value);
    apply(choice.value);
  });

  return { choice, isDark, set: (t: ThemeChoice) => (choice.value = t) };
}

