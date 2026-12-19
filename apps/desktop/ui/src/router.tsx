import { useMemo, useSyncExternalStore } from 'react';
import type { TriageLabel } from '@/api/types';

export type View = 'mail' | 'calendar' | 'people' | 'tasks' | 'agent' | 'automations' | 'settings' | 'onboarding' | 'gallery' | 'composer';

export type Route =
  | { name: 'mail'; folderId: string; conversationId?: string; messageId?: string; smartView?: TriageLabel; category?: string }
  | { name: 'calendar'; view: 'day' | 'work-week' | 'week' | 'month' | 'agenda'; date?: string; eventId?: string }
  | { name: 'people'; id?: string }
  | { name: 'tasks' }
  | { name: 'agent'; threadId?: string }
  | { name: 'automations' }
  | { name: 'settings'; section?: string }
  | { name: 'onboarding' }
  | { name: 'gallery' }
  | { name: 'composer'; draftId?: string };

function subscribe(callback: () => void) {
  window.addEventListener('hashchange', callback);
  return () => window.removeEventListener('hashchange', callback);
}

function getHash() {
  return window.location.hash || '#/mail/f-inbox';
}

export function parseHash(hash: string): Route {
  const clean = hash.replace(/^#\/?/, '');
  const parts = clean.split('/').filter(Boolean).map(decodeURIComponent);
  const [head, ...rest] = parts;
  switch (head) {
    case 'calendar': {
      const view = (rest[0] as Extract<Route, { name: 'calendar' }>['view']) ?? 'week';
      return { name: 'calendar', view: ['day', 'work-week', 'week', 'month', 'agenda'].includes(view) ? view : 'week', date: rest[1], eventId: rest[2] };
    }
    case 'people':
      return { name: 'people', id: rest[0] };
    case 'tasks':
      return { name: 'tasks' };
    case 'agent':
      return { name: 'agent', threadId: rest[0] };
    case 'automations':
      return { name: 'automations' };
    case 'settings':
      return { name: 'settings', section: rest[0] };
    case 'onboarding':
      return { name: 'onboarding' };
    case 'gallery':
      return { name: 'gallery' };
    case 'composer':
      return { name: 'composer', draftId: rest[0] };
    case 'mail':
    default:
      if (rest[0] === 'smart' && rest[1]) {
        return { name: 'mail', folderId: 'f-inbox', smartView: rest[1] as TriageLabel };
      }
      if (rest[0] === 'category' && rest[1]) {
        return { name: 'mail', folderId: 'f-inbox', category: rest[1] };
      }
      return { name: 'mail', folderId: rest[0] || 'f-inbox', conversationId: rest[1], messageId: rest[1] };
  }
}

export function useRoute(): Route {
  const hash = useSyncExternalStore(subscribe, getHash, () => '#/mail/f-inbox');
  return useMemo(() => parseHash(hash), [hash]);
}

export function navigate(to: string): void {
  const hash = to.startsWith('#') ? to : `#${to.startsWith('/') ? to : `/${to}`}`;
  if (window.location.hash === hash) return;
  window.location.hash = hash;
}

export function pathFor(route: Route): string {
  switch (route.name) {
    case 'mail':
      if (route.smartView) return `/mail/smart/${encodeURIComponent(route.smartView)}`;
      if (route.category) return `/mail/category/${encodeURIComponent(route.category)}`;
      return `/mail/${encodeURIComponent(route.folderId)}${route.conversationId ? `/${encodeURIComponent(route.conversationId)}` : ''}`;
    case 'calendar':
      return `/calendar/${route.view}${route.date ? `/${encodeURIComponent(route.date)}` : ''}${route.eventId ? `/${encodeURIComponent(route.eventId)}` : ''}`;
    case 'people':
      return `/people${route.id ? `/${encodeURIComponent(route.id)}` : ''}`;
    case 'agent':
      return `/agent${route.threadId ? `/${encodeURIComponent(route.threadId)}` : ''}`;
    case 'settings':
      return `/settings${route.section ? `/${encodeURIComponent(route.section)}` : ''}`;
    case 'composer':
      return `/composer${route.draftId ? `/${encodeURIComponent(route.draftId)}` : ''}`;
    default:
      return `/${route.name}`;
  }
}
