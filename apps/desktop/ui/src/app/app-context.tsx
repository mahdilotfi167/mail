import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useRef,
  useState,
  type ReactNode,
} from 'react';
import { useQueryClient } from '@tanstack/react-query';
import { simulate } from '@/api/client';
import { openApprovalWindow } from '@/api/windows';
import type {
  Account,
  Approval,
  Banner,
  Calendar,
  CategoryDef,
  ComposerDraft,
  Folder,
  Settings,
  SyncState,
  Task,
  TriageLabel,
  TriageStatus,
} from '@/api/types';
import { useBootstrap } from '@/data/hooks';
import { AGENT_MIN_WIDTH, AGENT_STORED_MAX_WIDTH, LIST_DEFAULT_WIDTH, LIST_MAX_WIDTH, LIST_MIN_WIDTH } from '@/lib/panel-limits';
import { useSettings } from './settings-context';

export interface Toast {
  id: string;
  message: string;
  actionLabel?: string;
  action?: () => void;
  tone?: 'default' | 'positive' | 'negative';
}

export interface ComposerState {
  draft: ComposerDraft;
  inline?: boolean;
  sourceMessageId?: string;
  originalText?: string;
  popout?: boolean;
}

interface AppContextValue {
  ready: boolean;
  error: Error | null;
  accounts: Account[];
  folders: Folder[];
  categories: CategoryDef[];
  smartViewCounts: Partial<Record<TriageLabel, number>>;
  triageStatus?: TriageStatus;
  calendars: Calendar[];
  tasks: Task[];
  banners: Banner[];
  sync: SyncState;
  bootstrapApproval?: Approval;
  onboarding: NonNullable<ReturnType<typeof useBootstrap>['data']>['onboarding'];
  refresh: () => void;
  activeAccountId: string;
  setActiveAccountId: (id: string) => void;
  selectedIds: Set<string>;
  toggleSelected: (id: string, mode?: 'single' | 'toggle' | 'range', allIds?: string[]) => void;
  selectRange: (ids: string[]) => void;
  selectOnly: (id: string) => void;
  selectAll: (ids: string[]) => void;
  clearSelection: () => void;
  agentOpen: boolean;
  setAgentOpen: (open: boolean) => void;
  agentWidth: number;
  setAgentWidth: (width: number) => void;
  sidebarCollapsed: boolean;
  setSidebarCollapsed: (collapsed: boolean) => void;
  sidebarWidth: number;
  setSidebarWidth: (width: number) => void;
  listWidth: number;
  setListWidth: (width: number) => void;
  optimisticSync: SyncState | null;
  applySync: (sync: SyncState) => void;
  toast: (message: string, options?: Omit<Toast, 'id' | 'message'>) => void;
  toasts: Toast[];
  dismissToast: (id: string) => void;
  composer: ComposerState | null;
  openComposer: (state: ComposerState) => void;
  closeComposer: () => void;
  approvalOpen: boolean;
  setApprovalOpen: (open: boolean) => void;
  reviewApproval: () => Promise<void>;
  commandOpen: boolean;
  setCommandOpen: (open: boolean) => void;
  shortcutsOpen: boolean;
  setShortcutsOpen: (open: boolean) => void;
  simulateError: (kind: 'sign-in' | 'connection' | 'certificate' | 'provider' | 'offline', provider?: string) => Promise<void>;
  clearBanners: () => Promise<void>;
  markOnboardingSeen: () => void;
  showOnboarding: boolean;
  setShowOnboarding: (show: boolean) => void;
  pendingApproval: Approval | undefined;
  setPendingApproval: (approval: Approval | undefined) => void;
  currentThreadId: string | undefined;
  setCurrentThreadId: (id: string | undefined) => void;
  updateSettings: (patch: Partial<Settings>) => void;
}

const AppContext = createContext<AppContextValue | null>(null);

function usePersistentNumber(key: string, fallback: number, min: number, max: number) {
  const [value, setValue] = useState(() => {
    try {
      const raw = Number(localStorage.getItem(key));
      return Number.isFinite(raw) && raw >= min && raw <= max ? raw : fallback;
    } catch {
      return fallback;
    }
  });
  useEffect(() => {
    try {
      localStorage.setItem(key, String(value));
    } catch {
      /* ignore */
    }
  }, [key, value]);
  return [value, (next: number) => setValue(Math.min(max, Math.max(min, Math.round(next))))] as const;
}

function usePersistentBool(key: string, fallback: boolean) {
  const [value, setValue] = useState(() => {
    try {
      const raw = localStorage.getItem(key);
      return raw === null ? fallback : raw === '1';
    } catch {
      return fallback;
    }
  });
  useEffect(() => {
    try {
      localStorage.setItem(key, value ? '1' : '0');
    } catch {
      /* ignore */
    }
  }, [key, value]);
  return [value, setValue] as const;
}

export function AppProvider({ children }: { children: ReactNode }) {
  const bootstrap = useBootstrap();
  const queryClient = useQueryClient();
  const { settings, replaceSettings, setSettings } = useSettings();
  const settingsApplied = useRef(false);
  const [activeAccountId, setActiveAccountIdState] = useState('acc-1');
  const [selectedIds, setSelectedIds] = useState<Set<string>>(new Set());
  const [lastSelectedIndex, setLastSelectedIndex] = useState<number | null>(null);
  const [agentOpen, setAgentOpen] = usePersistentBool('mailagent:agent-open:v1', true);
  const [agentWidth, setAgentWidth] = usePersistentNumber('mailagent:agent-width:v1', 400, AGENT_MIN_WIDTH, AGENT_STORED_MAX_WIDTH);
  const [sidebarCollapsed, setSidebarCollapsed] = usePersistentBool('mailagent:sidebar-collapsed:v1', false);
  const [sidebarWidth, setSidebarWidth] = usePersistentNumber('mailagent:sidebar-width:v1', 240, 200, 360);
  const [listWidth, setListWidth] = usePersistentNumber('mailagent:message-list-width:v1', LIST_DEFAULT_WIDTH, LIST_MIN_WIDTH, LIST_MAX_WIDTH);
  const [optimisticSync, setOptimisticSync] = useState<SyncState | null>(null);
  const [toasts, setToasts] = useState<Toast[]>([]);
  const [composer, setComposer] = useState<ComposerState | null>(null);
  const [approvalOpen, setApprovalOpen] = useState(false);
  const [commandOpen, setCommandOpen] = useState(false);
  const [shortcutsOpen, setShortcutsOpen] = useState(false);
  // Onboarding is decided by the backend (bootstrap.onboarding.complete), not by
  // a stored flag. Starting false avoids flashing the wizard before bootstrap.
  const [showOnboarding, setShowOnboardingState] = useState(false);
  const [pendingApproval, setPendingApproval] = useState<Approval | undefined>(undefined);
  const [currentThreadId, setCurrentThreadId] = useState<string | undefined>(undefined);

  useEffect(() => {
    if (bootstrap.data && !settingsApplied.current) {
      settingsApplied.current = true;
      replaceSettings(bootstrap.data.settings);
      setPendingApproval(bootstrap.data.agent.approval);
    }
    // The backend is the source of truth for sign-in. A saved session restores
    // at launch, so a connected account must leave onboarding even when an older
    // browser flag still says it is pending.
    if (bootstrap.data && !bootstrap.data.onboarding.complete) {
      setShowOnboardingState(true);
    } else if (bootstrap.data?.onboarding.complete) {
      setShowOnboardingState(false);
      try {
        localStorage.setItem('mailagent:onboarding:v1', 'complete');
      } catch {
        /* ignore */
      }
    }
    // The initial active account is a mock id. Adopt the first real account once
    // the backend reports one, so list requests target the signed-in mailbox.
    const first = bootstrap.data?.accounts[0];
    if (first && !bootstrap.data?.accounts.some((account) => account.id === activeAccountId)) {
      setActiveAccountIdState(first.id);
    }
  }, [bootstrap.data, replaceSettings, activeAccountId]);

  const toast = useCallback((message: string, options?: Omit<Toast, 'id' | 'message'>) => {
    const id = Math.random().toString(36).slice(2);
    setToasts((current) => [...current.slice(-2), { id, message, ...options }]);
    window.setTimeout(() => {
      setToasts((current) => current.filter((item) => item.id !== id));
    }, 4200);
  }, []);

  const dismissToast = useCallback((id: string) => {
    setToasts((current) => current.filter((item) => item.id !== id));
  }, []);

  const refresh = useCallback(() => {
    void queryClient.invalidateQueries();
  }, [queryClient]);

  const setActiveAccountId = useCallback((id: string) => {
    setActiveAccountIdState(id);
    setSelectedIds(new Set());
  }, []);

  const selectOnly = useCallback((id: string) => setSelectedIds(new Set([id])), []);
  const selectRange = useCallback((ids: string[]) => setSelectedIds(new Set(ids)), []);
  const selectAll = useCallback((ids: string[]) => setSelectedIds(new Set(ids)), []);
  const clearSelection = useCallback(() => {
    setSelectedIds(new Set());
    setLastSelectedIndex(null);
  }, []);

  const toggleSelected = useCallback(
    (id: string, mode: 'single' | 'toggle' | 'range' = 'toggle', allIds: string[] = []) => {
      setSelectedIds((current) => {
        const next = new Set(current);
        if (mode === 'single') return new Set([id]);
        if (mode === 'range' && lastSelectedIndex !== null) {
          const target = allIds.indexOf(id);
          if (target >= 0) {
            const start = Math.min(lastSelectedIndex, target);
            const end = Math.max(lastSelectedIndex, target);
            for (const item of allIds.slice(start, end + 1)) next.add(item);
            return next;
          }
        }
        if (next.has(id)) next.delete(id);
        else next.add(id);
        return next;
      });
      setLastSelectedIndex(allIds.indexOf(id));
    },
    [lastSelectedIndex],
  );

  const openComposer = useCallback((state: ComposerState) => setComposer((current) => state.sourceMessageId ? current ?? state : state), []);
  const closeComposer = useCallback(() => setComposer(null), []);

  const reviewApproval = useCallback(async () => {
    const opened = await openApprovalWindow();
    if (!opened) setApprovalOpen(true);
  }, []);

  const simulateError = useCallback<AppContextValue['simulateError']>(
    async (kind, provider = 'OpenRouter') => {
      const banners: Banner[] = [];
      if (kind === 'sign-in') {
        banners.push({ id: 'sign-in', kind: 'sign-in', message: 'Signed out of mina@bluteam.ir.', actionLabel: 'Sign in again' });
      } else if (kind === 'connection') {
        banners.push({ id: 'connection', kind: 'connection', message: "Can't reach mail.bluteam.ir.", actionLabel: 'Retry' });
      } else if (kind === 'certificate') {
        banners.push({ id: 'certificate', kind: 'certificate', message: "The server's certificate changed.", actionLabel: 'Review' });
      } else if (kind === 'provider') {
        banners.push({ id: 'provider', kind: 'provider', message: `${provider} isn’t responding.`, actionLabel: 'Try again' });
      } else {
        await simulate({ offline: true });
        await queryClient.invalidateQueries();
        return;
      }
      await simulate({ banners });
      await queryClient.invalidateQueries();
    },
    [queryClient],
  );

  const clearBanners = useCallback(async () => {
    await simulate({ banners: [] });
    await queryClient.invalidateQueries();
  }, [queryClient]);

  const markOnboardingSeen = useCallback(() => {
    try {
      localStorage.setItem('mailagent:onboarding:v1', 'complete');
    } catch {
      /* ignore */
    }
    setShowOnboardingState(false);
  }, []);

  const setShowOnboarding = useCallback((show: boolean) => {
    try {
      localStorage.setItem('mailagent:onboarding:v1', show ? 'pending' : 'complete');
    } catch {
      /* ignore */
    }
    setShowOnboardingState(show);
  }, []);

  const value = useMemo<AppContextValue>(
    () => ({
      ready: bootstrap.isSuccess,
      error: bootstrap.error instanceof Error ? bootstrap.error : null,
      accounts: bootstrap.data?.accounts ?? [],
      folders: bootstrap.data?.folders ?? [],
      categories: bootstrap.data?.categories ?? [],
      smartViewCounts: bootstrap.data?.smartViewCounts ?? {},
      triageStatus: bootstrap.data?.triageStatus,
      calendars: bootstrap.data?.calendars ?? [],
      tasks: bootstrap.data?.tasks ?? [],
      banners: bootstrap.data?.banners ?? [],
      sync: optimisticSync ?? bootstrap.data?.sync ?? { status: 'idle', message: 'Loading…' },
      bootstrapApproval: bootstrap.data?.agent.approval,
      onboarding: bootstrap.data?.onboarding ?? { complete: true, step: 5 },
      refresh,
      activeAccountId,
      setActiveAccountId,
      selectedIds,
      toggleSelected,
      selectRange,
      selectOnly,
      selectAll,
      clearSelection,
      agentOpen,
      setAgentOpen,
      agentWidth,
      setAgentWidth,
      sidebarCollapsed,
      setSidebarCollapsed,
      sidebarWidth,
      setSidebarWidth,
      listWidth,
      setListWidth,
      optimisticSync,
      applySync: setOptimisticSync,
      toast,
      toasts,
      dismissToast,
      composer,
      openComposer,
      closeComposer,
      approvalOpen,
      setApprovalOpen,
      reviewApproval,
      commandOpen,
      setCommandOpen,
      shortcutsOpen,
      setShortcutsOpen,
      simulateError,
      clearBanners,
      markOnboardingSeen,
      showOnboarding,
      setShowOnboarding,
      pendingApproval,
      setPendingApproval: (approval) => setPendingApproval(approval),
      currentThreadId,
      setCurrentThreadId,
      updateSettings: (patch) => setSettings(patch),
    }),
    [
      bootstrap,
      refresh,
      activeAccountId,
      setActiveAccountId,
      selectedIds,
      toggleSelected,
      selectRange,
      selectOnly,
      selectAll,
      clearSelection,
      agentOpen,
      agentWidth,
      setAgentWidth,
      sidebarCollapsed,
      setSidebarCollapsed,
      sidebarWidth,
      setSidebarWidth,
      listWidth,
      setListWidth,
      optimisticSync,
      toast,
      toasts,
      dismissToast,
      composer,
      openComposer,
      closeComposer,
      approvalOpen,
      reviewApproval,
      commandOpen,
      shortcutsOpen,
      simulateError,
      clearBanners,
      markOnboardingSeen,
      showOnboarding,
      setShowOnboarding,
      pendingApproval,
      currentThreadId,
      setSettings,
    ],
  );

  return <AppContext.Provider value={value}>{children}</AppContext.Provider>;
}

export function useApp(): AppContextValue {
  const context = useContext(AppContext);
  if (!context) throw new Error('useApp must be used inside AppProvider');
  return context;
}
