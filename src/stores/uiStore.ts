import { create } from 'zustand';

export type NavTab = 'workbench' | 'knowledge' | 'extensions' | 'settings';
export type RightPanelMode = 'none' | 'diff' | 'docs';
export type DrawerMode = 'none' | 'ssh' | 'im' | 'browser';

interface UiState {
  theme: 'light' | 'dark';
  activeTab: NavTab;
  rightPanel: RightPanelMode;
  activeDrawer: DrawerMode;
  terminalOpen: boolean;
  workspaceDir: string;
  toastMessage: string | null;
  toggleTheme: () => void;
  setActiveTab: (tab: NavTab) => void;
  setRightPanel: (panel: RightPanelMode) => void;
  setActiveDrawer: (drawer: DrawerMode) => void;
  toggleTerminal: () => void;
  setWorkspaceDir: (dir: string) => void;
  showToast: (msg: string) => void;
  clearToast: () => void;
}

const initialTheme: 'light' | 'dark' =
  typeof window !== 'undefined' && window.localStorage.getItem('ls-agent-theme') === 'dark'
    ? 'dark'
    : 'light';

export const useUiStore = create<UiState>((set) => ({
  theme: initialTheme,
  activeTab: 'workbench',
  rightPanel: 'diff',
  activeDrawer: 'none',
  terminalOpen: false,
  workspaceDir: '',
  toastMessage: null,
  toggleTheme: () =>
    set((s) => {
      const next = s.theme === 'light' ? 'dark' : 'light';
      if (typeof window !== 'undefined') {
        window.localStorage.setItem('ls-agent-theme', next);
        document.documentElement.classList.toggle('dark', next === 'dark');
      }
      return { theme: next };
    }),
  setActiveTab: (activeTab) => set({ activeTab }),
  setRightPanel: (rightPanel) => set({ rightPanel }),
  setActiveDrawer: (activeDrawer) => set({ activeDrawer }),
  toggleTerminal: () => set((s) => ({ terminalOpen: !s.terminalOpen })),
  setWorkspaceDir: (workspaceDir) => set({ workspaceDir }),
  showToast: (toastMessage) => set({ toastMessage }),
  clearToast: () => set({ toastMessage: null }),
}));
