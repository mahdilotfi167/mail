import { describe, expect, it, vi } from 'vitest';
import { render } from '@testing-library/react';
import type { ReactNode } from 'react';
import { I18nProvider } from '@/i18n/i18n';
import { SettingsProvider } from '@/app/settings-context';
import type { CalendarEvent } from '@/api/types';

vi.mock('@/app/app-context', () => ({
  useApp: () => ({
    activeAccountId: 'acc-1',
    calendars: [],
    toast: vi.fn(),
    openComposer: vi.fn(),
  }),
}));

vi.mock('@/api/attachments', () => ({
  openExternalUrl: vi.fn(async () => {}),
  getAttachmentBytes: vi.fn(),
  loadRemoteImages: vi.fn(async () => []),
}));

import { EventDialog } from '@/components/calendar/calendar-view';

function Providers({ children }: { children: ReactNode }) {
  return <SettingsProvider><I18nProvider>{children}</I18nProvider></SettingsProvider>;
}

const base: CalendarEvent = {
  id: 'e-1',
  calendarId: 'cal-work',
  title: 'Beyond Scrum & Agile',
  start: '2026-12-08T10:30:00Z',
  end: '2026-12-08T12:30:00Z',
};

function body(): HTMLElement {
  const holder = document.body.querySelector('[data-testid="event-body"]') as HTMLElement;
  expect(holder).toBeTruthy();
  return holder;
}

function shadow(): ShadowRoot {
  const host = body().querySelector('[aria-label="Message content"]') as HTMLElement;
  expect(host?.shadowRoot).toBeTruthy();
  return host.shadowRoot!;
}

function show(event: CalendarEvent) {
  return render(
    <Providers>
      <EventDialog open event={event} onClose={() => {}} onEdit={() => {}} onDelete={() => {}} />
    </Providers>,
  );
}

describe('EventDialog body', () => {
  it('renders HTML notes as formatted content, not as literal markup', () => {
    show({
      ...base,
      notes: 'سلام دوستان',
      content: {
        html: '<p dir="rtl"><span lang="ar">سلام دوستان</span></p><p>Agenda</p>',
        text: 'سلام دوستان\nAgenda',
        split: 'none',
        quoted: [],
      },
    });
    const root = shadow();
    expect(root.querySelectorAll('p').length).toBe(2);
    expect(root.textContent).toContain('سلام دوستان');
    expect(document.body.textContent).not.toContain('<p');
    expect(document.body.textContent).not.toContain('&quot;');
  });

  it('applies the mail pipeline: scripts are removed and direction is set', () => {
    show({
      ...base,
      content: {
        html: '<p>hello</p><script>alert(1)</script><p>سلام</p>',
        split: 'none',
        quoted: [],
      },
    });
    const root = shadow();
    expect(root.querySelector('script')).toBeNull();
    expect(root.textContent).not.toContain('alert(1)');
    const directions = Array.from(root.querySelectorAll('p')).map((paragraph) => paragraph.getAttribute('dir'));
    expect(directions).toEqual(['ltr', 'rtl']);
  });

  it('falls back to plain notes when no prepared content is present', () => {
    show({ ...base, notes: 'Bring slides' });
    expect(shadow().textContent).toContain('Bring slides');
  });

  it('shows no body area for an event without notes', () => {
    show(base);
    expect(document.body.querySelector('[data-testid="event-body"]')).toBeNull();
  });
});
