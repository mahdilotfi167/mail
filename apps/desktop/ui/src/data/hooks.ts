import { useInfiniteQuery, useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { mailCommand } from '@/api/client';
import type {
  AgentSendContext,
  AgentThread,
  CalendarEvent,
  ComposerDraft,
  ConversationSort,
  MailRequest,
  ProviderKind,
  ProviderSaveInput,
  Settings,
  Task,
} from '@/api/types';

export const queryKeys = {
  bootstrap: ['bootstrap'] as const,
  conversations: (accountId: string, folderId: string, filterKey: string) =>
    ['conversations', accountId, folderId, filterKey] as const,
  categories: (accountId: string) => ['categories', accountId] as const,
  triageStatus: ['triage-status'] as const,
  inboxRules: (accountId: string) => ['inbox-rules', accountId] as const,
  conversation: (accountId: string, conversationId: string) =>
    ['conversation', accountId, conversationId] as const,
  search: (accountId: string, query: string) => ['search', accountId, query] as const,
  people: (query: string) => ['people', query] as const,
  tasks: ['tasks'] as const,
  calendar: (accountId: string, start: string, end: string) => ['calendar', accountId, start, end] as const,
  agent: ['agent'] as const,
  activity: ['activity'] as const,
  automations: ['automations'] as const,
  providers: ['providers'] as const,
};

export function useBootstrap() {
  return useQuery({ queryKey: queryKeys.bootstrap, queryFn: () => mailCommand('bootstrap', {}), staleTime: 30_000 });
}

export function useConversations(
  accountId: string,
  folderId: string,
  options: {
    filter?: Extract<MailRequest, { op: 'list_conversations' }>['filter'];
    sort?: ConversationSort;
    focused?: 'focused' | 'other';
    query?: string;
    smartView?: Extract<MailRequest, { op: 'list_conversations' }>['smartView'];
    category?: string;
    enabled?: boolean;
  } = {},
) {
  const filterKey = JSON.stringify(options);
  return useQuery({
    queryKey: queryKeys.conversations(accountId, folderId, filterKey),
    queryFn: () =>
      mailCommand('list_conversations', {
        accountId,
        folderId,
        limit: 100,
        filter: options.filter,
        sort: options.sort,
        focused: options.focused,
        query: options.query,
        smartView: options.smartView,
        category: options.category,
      }),
    enabled: options.enabled ?? true,
    staleTime: 15_000,
  });
}

export function useInfiniteConversations(
  accountId: string,
  folderId: string,
  options: {
    filter?: Extract<MailRequest, { op: 'list_conversations' }>['filter'];
    sort?: ConversationSort;
    focused?: 'focused' | 'other';
    query?: string;
    smartView?: Extract<MailRequest, { op: 'list_conversations' }>['smartView'];
    category?: string;
    enabled?: boolean;
    limit?: number;
    unifiedAccountIds?: string[];
  } = {},
) {
  const filterKey = JSON.stringify(options);
  return useInfiniteQuery({
    queryKey: [...queryKeys.conversations(accountId, folderId, filterKey), 'infinite'],
    initialPageParam: 0,
    queryFn: async ({ pageParam }) => {
      if (folderId === 'f-unified' && options.unifiedAccountIds?.length && !options.smartView && !options.category) {
        const responses = await Promise.all(
          options.unifiedAccountIds.map((id) =>
            mailCommand('list_conversations', {
              accountId: id,
              folderId: id === 'acc-1' ? 'f-inbox' : 'f-inbox-2',
              offset: pageParam,
              limit: options.limit ?? 50,
              filter: options.filter,
              sort: options.sort,
              focused: options.focused,
              query: options.query,
            }),
          ),
        );
        const items = responses.flatMap((response) => response.items).sort((a, b) => Date.parse(b.receivedAt) - Date.parse(a.receivedAt));
        const total = responses.reduce((sum, response) => sum + response.total, 0);
        return { items, total, hasMore: responses.some((response) => response.hasMore) };
      }
      return mailCommand('list_conversations', {
        accountId,
        folderId,
        offset: pageParam,
        limit: options.limit ?? 50,
        filter: options.filter,
        sort: options.sort,
        focused: options.focused,
        query: options.query,
        smartView: options.smartView,
        category: options.category,
      });
    },
    getNextPageParam: (lastPage, pages) =>
      lastPage.hasMore ? pages.reduce((sum, page) => sum + page.items.length, 0) : undefined,
    enabled: options.enabled ?? true,
    staleTime: 15_000,
  });
}

export function useConversation(accountId: string, conversationId: string | null) {
  return useQuery({
    queryKey: queryKeys.conversation(accountId, conversationId ?? 'none'),
    queryFn: () => mailCommand('get_conversation', { accountId, conversationId: conversationId! }),
    enabled: Boolean(accountId && conversationId),
  });
}

export function useSearch(accountId: string, query: string) {
  return useQuery({
    queryKey: queryKeys.search(accountId, query),
    queryFn: () => mailCommand('search', { accountId, query, limit: 50 }),
    enabled: query.trim().length > 0,
  });
}

export function usePeople(query = '') {
  return useQuery({
    queryKey: queryKeys.people(query),
    queryFn: () => mailCommand('search_people', { query }),
    staleTime: 60_000,
  });
}

export function useTasks() {
  return useQuery({ queryKey: queryKeys.tasks, queryFn: () => mailCommand('list_tasks', {}) });
}

export function useCalendarEvents(accountId: string, start: Date, end: Date) {
  return useQuery({
    queryKey: queryKeys.calendar(accountId, start.toISOString(), end.toISOString()),
    queryFn: () => mailCommand('list_calendar_events', { accountId, start: start.toISOString(), end: end.toISOString() }),
  });
}

export function useAgent() {
  return useQuery({ queryKey: queryKeys.agent, queryFn: () => mailCommand('bootstrap', {}) });
}

export function useAgentThread(threadId?: string) {
  return useQuery({
    queryKey: ['agent-thread', threadId ?? 'active'],
    queryFn: () => mailCommand('agent_thread', { threadId: threadId ?? 'thread-1' }),
    enabled: Boolean(threadId),
  });
}

export function useActivity() {
  return useQuery({ queryKey: queryKeys.activity, queryFn: () => mailCommand('activity_list', {}) });
}

export function useAutomations() {
  return useQuery({ queryKey: queryKeys.automations, queryFn: () => mailCommand('list_automations', {}) });
}

export function useProviderList() {
  return useQuery({ queryKey: queryKeys.providers, queryFn: () => mailCommand('provider_list', {}) });
}

export function useProviderActions() {
  const client = useQueryClient();
  const refresh = () => {
    void client.invalidateQueries({ queryKey: queryKeys.providers });
    void client.invalidateQueries({ queryKey: queryKeys.bootstrap });
  };
  return {
    save: useMutation({ mutationFn: (profile: ProviderSaveInput) => mailCommand('provider_save', { profile }), onSuccess: refresh }),
    remove: useMutation({ mutationFn: (kind: ProviderKind) => mailCommand('provider_remove', { kind }), onSuccess: refresh }),
    select: useMutation({ mutationFn: (kind: ProviderKind | null) => mailCommand('provider_select', { kind }), onSuccess: refresh }),
    test: useMutation({ mutationFn: (kind: ProviderKind) => mailCommand('provider_test', { kind }) }),
    models: useMutation({
      mutationFn: (input: { kind: ProviderKind; baseUrl?: string; preset?: string; apiKey?: string }) => mailCommand('provider_models', input),
    }),
    authStart: useMutation({ mutationFn: ({ kind, device }: { kind: ProviderKind; device?: boolean }) => mailCommand('provider_auth_start', { kind, device }) }),
    authStatus: useMutation({ mutationFn: (kind: ProviderKind) => mailCommand('provider_auth_status', { kind }) }),
    authCancel: useMutation({ mutationFn: (kind: ProviderKind) => mailCommand('provider_auth_cancel', { kind }), onSuccess: refresh }),
  };
}

function useInvalidate() {
  const client = useQueryClient();
  return (keys: readonly unknown[][]) => {
    for (const key of keys) void client.invalidateQueries({ queryKey: key });
  };
}

export function useMessageActions() {
  const invalidate = useInvalidate();
  const client = useQueryClient();
  return {
    markRead: useMutation({
      mutationFn: (input: { accountId: string; ids: string[]; read: boolean }) =>
        mailCommand(input.read ? 'mark_read' : 'mark_unread', { accountId: input.accountId, ids: input.ids }),
      onSuccess: () => invalidate([['conversations'], ['conversation'], ['bootstrap']]),
    }),
    toggleFlag: useMutation({
      mutationFn: (input: { accountId: string; ids: [string]; value: boolean }) =>
        mailCommand('toggle_flag', input),
      retry: false,
      onSettled: async () => {
        await Promise.all(['conversations', 'conversation', 'search'].map((key) => client.invalidateQueries({ queryKey: [key] })));
      },
    }),
    archive: useMutation({
      mutationFn: (input: { accountId: string; ids: string[] }) => mailCommand('archive_messages', input),
      onSuccess: () => invalidate([['conversations'], ['conversation'], ['bootstrap']]),
    }),
    remove: useMutation({
      mutationFn: (input: { accountId: string; ids: string[] }) => mailCommand('delete_messages', input),
      onSuccess: () => invalidate([['conversations'], ['conversation'], ['bootstrap']]),
    }),
    move: useMutation({
      mutationFn: (input: { accountId: string; ids: string[]; folderId: string }) => mailCommand('move_messages', input),
      onSuccess: () => invalidate([['conversations'], ['conversation'], ['bootstrap']]),
    }),
    categorize: useMutation({
      mutationFn: (input: { accountId: string; ids: string[]; add?: string[]; remove?: string[]; source?: 'user' | 'triage-accept' }) =>
        mailCommand('categorize_messages', input),
      onSuccess: () => invalidate([['conversations'], ['conversation'], ['bootstrap']]),
    }),
  };
}

export function useComposerActions() {
  const invalidate = useInvalidate();
  return {
    saveDraft: useMutation({
      mutationFn: (draft: ComposerDraft) => mailCommand('save_draft', { draft }),
      retry: false,
      onSuccess: (result) => { if (result?.status === 'confirmed') invalidate([['conversations'], ['bootstrap']]); },
    }),
    send: useMutation({
      mutationFn: (draft: ComposerDraft) => mailCommand('send_message', { draft }),
      retry: false,
      onSuccess: (result) => { if (result?.status === 'confirmed') invalidate([['conversations'], ['bootstrap']]); },
    }),
    acknowledgeSend: (accountId: string, receipt: string) => mailCommand('acknowledge_composer_send', { accountId, receipt }),
  };
}

export function useCalendarActions() {
  const invalidate = useInvalidate();
  return {
    save: useMutation({
      mutationFn: (input: { accountId: string; event: Omit<CalendarEvent, 'id'> & { id?: string } }) =>
        mailCommand('save_calendar_event', input),
      onSuccess: () => invalidate([['calendar']]),
    }),
    remove: useMutation({
      mutationFn: (input: { accountId: string; eventId: string }) => mailCommand('delete_calendar_event', input),
      onSuccess: () => invalidate([['calendar']]),
    }),
    respond: useMutation({
      mutationFn: (input: { accountId: string; messageId: string; response: 'accepted' | 'declined' | 'tentative' }) =>
        mailCommand('respond_to_meeting', input),
      onSuccess: () => invalidate([['conversation'], ['calendar']]),
    }),
  };
}

export function useTaskActions() {
  const invalidate = useInvalidate();
  return {
    toggle: useMutation({
      mutationFn: (input: { id: string; done: boolean }) => mailCommand('toggle_task', input),
      onSuccess: () => invalidate([['tasks']]),
    }),
    save: useMutation({
      mutationFn: (task: Omit<Task, 'id'> & { id?: string }) => mailCommand('save_task', { task }),
      onSuccess: () => invalidate([['tasks']]),
    }),
  };
}

export function useAgentActions() {
  const invalidate = useInvalidate();
  return {
    send: useMutation({
      mutationFn: (input: { threadId?: string; text: string; context?: AgentSendContext }) =>
        mailCommand('agent_send', input),
      onSuccess: () => invalidate([['agent'], ['bootstrap']]),
    }),
    newThread: useMutation({
      mutationFn: () => mailCommand('agent_new_thread', {}),
      onSuccess: () => invalidate([['agent'], ['bootstrap']]),
    }),
    stop: useMutation({ mutationFn: (threadId: string) => mailCommand('agent_stop', { threadId }) }),
  };
}

export function useCategories(accountId: string, enabled = true) {
  return useQuery({
    queryKey: queryKeys.categories(accountId),
    queryFn: () => mailCommand('list_categories', { accountId }),
    enabled: Boolean(accountId) && enabled,
    staleTime: 10_000,
  });
}

export function useTriageStatus() {
  return useQuery({
    queryKey: queryKeys.triageStatus,
    queryFn: () => mailCommand('triage_status', {}),
    staleTime: 5_000,
  });
}

export function useInboxRules(accountId: string) {
  return useQuery({
    queryKey: queryKeys.inboxRules(accountId),
    queryFn: () => mailCommand('list_inbox_rules', { accountId }),
    staleTime: 5_000,
  });
}

export function useCategoryActions(accountId: string) {
  const client = useQueryClient();
  const refresh = () => {
    void client.invalidateQueries({ queryKey: queryKeys.categories(accountId) });
    void client.invalidateQueries({ queryKey: ['bootstrap'] });
    void client.invalidateQueries({ queryKey: ['conversations'] });
    void client.invalidateQueries({ queryKey: ['conversation'] });
  };
  const remove = useMutation({
    mutationFn: (name: string) => mailCommand('delete_category', { accountId, name }),
    onSuccess: refresh,
  });
  return { remove, refresh };
}

export function useSettingsMutation() {
  const invalidate = useInvalidate();
  return useMutation({
    mutationFn: (patch: Partial<Settings>) => mailCommand('update_settings', { patch }),
    onSuccess: () => invalidate([['bootstrap']]),
  });
}

export type { AgentThread };
