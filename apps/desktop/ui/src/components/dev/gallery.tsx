import { Archive, Bell, Flag, Inbox, Mail, Search, Sparkles } from 'lucide-react';
import { useI18n } from '@/i18n/i18n';
import { Button } from '@/components/ui/button';
import { IconButton } from '@/components/ui/icon-button';
import { Badge, CategoryChip } from '@/components/ui/badge';
import { Avatar } from '@/components/ui/avatar';
import { Input } from '@/components/ui/input';
import { Checkbox } from '@/components/ui/checkbox';
import { Switch } from '@/components/ui/switch';
import { Skeleton } from '@/components/ui/misc';
import { AiBlock } from '@/components/ai/ai-block';
import { ToolLine } from '@/components/ai/tool-line';
import { AttachmentTile } from '@/components/mail/attachment-tile';
import { attachments, agentMessages, pendingApproval } from '@/api/mock-data';
import { ApprovalSheet } from '@/components/approval/approval-sheet';
import { SmartViewPill } from '@/components/mail/smart-view-pill';
import { CitationChip, UnknownCitation } from '@/components/ai/citation-chip';
import { TriageCard } from '@/components/ai/triage-card';
import { AgentContextTray } from '@/components/ai/agent-context-tray';
import { useApp } from '@/app/app-context';
import type { RefInfo, TriageResult } from '@/api/types';
import { navigate } from '@/router';

const galleryRefs: Record<string, RefInfo> = {
  m1: { kind: 'mail', conversationId: 'c-budget', itemId: 'm-budget-3', subject: 'Q4 budget review', from: { name: 'Sara Ahmadi', email: 'sara@bluteam.ir' }, receivedAt: '2026-12-09T07:42:00.000Z' },
  p1: { kind: 'person', name: 'Sara Ahmadi', email: 'sara@bluteam.ir', title: 'Product lead', company: 'Bluteam' },
  e1: { kind: 'event', eventId: 'ev-atlas', calendarId: 'cal-work', title: 'Atlas launch review', start: '2026-12-11T09:30:00.000Z', end: '2026-12-11T10:30:00.000Z', location: 'Room 2' },
  d1: { kind: 'draft', itemId: 'm-draft-1', subject: 'Re: Q4 budget review' },
};

const galleryTriage: TriageResult = {
  conversationId: 'c-budget',
  status: 'ready',
  view: 'needs-reply',
  viewSource: 'ai',
  reason: 'Sara asks two questions about the Q4 budget.',
  summary: 'Sara asks two questions about the Q4 budget and needs an answer by Thursday.',
  summaryState: 'present',
  actionNeeded: 'Confirm the headcount line.',
  categories: [
    { name: 'Finance', color: 'red', state: 'applied' },
    { name: 'Project', color: 'blue', state: 'suggested' },
  ],
  actions: [
    { id: 'a1', kind: 'draft_reply' },
    { id: 'a2', kind: 'create_event', hint: 'Add Thursday sign-off to the calendar' },
  ],
  updatedAt: '2026-12-09T10:33:00.000Z',
  model: 'qwen3:4b',
};

export function GalleryView() {
  const { t } = useI18n();
  const { activeAccountId } = useApp();
  const tool = agentMessages[1]?.parts.find((part) => part.type === 'tool');
  return (
    <div className="min-h-0 flex-1 overflow-y-auto bg-surface-default-primary p-6">
      <div className="mx-auto max-w-[1000px] space-y-6">
        <header className="flex items-center gap-2">
          <h1 className="text-xl font-medium">{t('Component gallery')}</h1>
          <Badge tone="ai">{t('Dev')}</Badge>
          <Button variant="ghost" size="sm" className="ms-auto" onClick={() => navigate('/mail/f-inbox')}>{t('Back')}</Button>
        </header>

        <Section title="Buttons">
          <div className="flex flex-wrap gap-2">
            <Button variant="primary">{t('Continue')}</Button>
            <Button variant="secondary">{t('Cancel')}</Button>
            <Button variant="outline">{t('Edit')}</Button>
            <Button variant="ghost">{t('More')}</Button>
            <Button variant="soft"><Sparkles className="size-4" /> {t('Ask AI')}</Button>
            <Button variant="destructive">{t('Delete')}</Button>
            <Button variant="link">{t('Search the server too')}</Button>
            <Button variant="primary" loading>{t('Send')}</Button>
            <Button disabled>{t('Disabled')}</Button>
          </div>
          <div className="mt-2 flex gap-1">
            <IconButton label={t('Archive')}><Archive /></IconButton>
            <IconButton label={t('Flag')} active><Flag /></IconButton>
            <IconButton label={t('Search')} tone="brand"><Search /></IconButton>
          </div>
        </Section>

        <Section title="Inputs">
          <div className="grid max-w-[520px] gap-2">
            <Input placeholder={t('Search mail')} />
            <Input placeholder={t('Search mail')} dir="rtl" />
            <div className="flex items-center gap-2"><Checkbox defaultChecked /> <span className="text-sm">{t('All day')}</span><Switch defaultChecked className="ms-4" /><span className="text-sm">{t('Enabled')}</span></div>
          </div>
        </Section>

        <Section title="Badges">
          <div className="flex flex-wrap gap-2">
            <Badge tone="neutral">{t('FYI')}</Badge>
            <Badge tone="brand">{t('Unread')}</Badge>
            <Badge tone="positive">{t('Connected')}</Badge>
            <Badge tone="negative">{t('External')}</Badge>
            <Badge tone="warning">{t('Tentative')}</Badge>
            <Badge tone="special">{t('New recipient')}</Badge>
            <Badge tone="ai" icon={<Sparkles className="size-3" />}>{t('AI')}</Badge>
            <CategoryChip name={t('Finance')} color="red" />
            <CategoryChip name={t('Project')} color="blue" />
            <CategoryChip name={t('Travel')} color="teal" />
            <CategoryChip name={t('Invoices')} color="red" variant="suggested" onAccept={() => undefined} onDismiss={() => undefined} />
            <CategoryChip name="red" color="gray" variant="uncatalogued" />
          </div>
          <div className="mt-3 flex flex-wrap items-center gap-2">
            {(['needs-reply', 'waiting-reply', 'needs-action', 'fyi', 'newsletter', 'notification', 'done'] as const).map((view) => (
              <SmartViewPill key={view} view={view} reason="Sara asks a question" showAllLabels />
            ))}
            <SmartViewPill view="waiting-reply" overdue waitingDays={4} showAllLabels />
          </div>
        </Section>

        <Section title="AI triage">
          <div className="grid gap-3">
            <TriageCard accountId={activeAccountId} conversationId="gallery-ready" triage={galleryTriage} subject="Q4 budget review" />
            <TriageCard accountId={activeAccountId} conversationId="gallery-skipped" triage={{ conversationId: 'gallery-skipped', status: 'ready', view: 'fyi', viewSource: 'ai', reason: 'Short informational note.', summaryState: 'skipped', categories: [], actions: [{ id: 'a1', kind: 'summarize' }] }} />
            <TriageCard accountId={activeAccountId} conversationId="gallery-pending" triage={{ conversationId: 'gallery-pending', status: 'pending', categories: [], actions: [] }} />
            <TriageCard accountId={activeAccountId} conversationId="gallery-failed" triage={{ conversationId: 'gallery-failed', status: 'failed', errorKind: 'timeout', categories: [], actions: [] }} />
            <TriageCard accountId={activeAccountId} conversationId="gallery-off" triage={{ conversationId: 'gallery-off', status: 'off', categories: [], actions: [] }} />
            <div className="flex flex-wrap items-center gap-2 text-sm">
              <CitationChip refId="m1" info={galleryRefs.m1!} />
              <CitationChip refId="p1" info={galleryRefs.p1!} />
              <CitationChip refId="e1" info={galleryRefs.e1!} />
              <CitationChip refId="d1" info={galleryRefs.d1!} />
              <UnknownCitation refId="m9" />
            </div>
            <AgentContextTray
              accountId={activeAccountId}
              items={[
                { id: 'auto', kind: 'conversation', targetIds: ['c-budget'], label: t('This email'), sublabel: 'Q4 budget review', origin: 'auto-open', state: 'ready', tokens: 640 },
                { id: 'manual', kind: 'person', targetIds: ['sara@bluteam.ir'], label: 'Sara Ahmadi', origin: 'manual', state: 'ready', tokens: 24 },
                { id: 'chat', kind: 'conversation', targetIds: ['c-atlas'], label: 'Atlas launch review', origin: 'auto-open', state: 'in-chat', tokens: 640 },
              ]}
              pickerOpen={false}
              onPickerOpenChange={() => undefined}
              pickerQuery=""
              onPickerQueryChange={() => undefined}
              onRemove={() => undefined}
              onPin={() => undefined}
              onPick={() => undefined}
            />
          </div>
        </Section>

        <Section title="People">
          <div className="flex items-center gap-3">
            <Avatar name="Sara Ahmadi" email="sara@bluteam.ir" size={64} />
            <Avatar name="Ali R." email="ali@ext.com" size={40} />
            <Avatar name="Roya Karimi" email="roya@bluteam.ir" size={32} stacked />
            <Avatar name="مریم حسینی" email="maryam@bluteam.ir" size={24} />
          </div>
        </Section>

        <Section title="Attachments">
          <div className="flex flex-wrap gap-2">{Object.values(attachments).map((attachment) => <AttachmentTile key={attachment.id} attachment={attachment} />)}</div>
        </Section>

        <Section title="AI">
          <div className="space-y-2">
            <AiBlock label="AI summary" model="llama3.3">The thread is about the Q4 budget. Sara needs a reply before Thursday.</AiBlock>
            <AiBlock label="AI suggestion" model="llama3.3" loading>loading</AiBlock>
            {tool?.type === 'tool' ? <ToolLine tool={tool.tool} /> : null}
          </div>
        </Section>

        <Section title="States">
          <div className="grid gap-2">
            <div className="space-y-1"><Skeleton className="h-4 w-2/3" /><Skeleton className="h-4 w-1/2" /></div>
            <div className="flex items-center gap-2 rounded-lg bg-surface-warning-secondary px-3 py-2 text-sm text-content-warning-on-secondary">{t('Pictures in this message are hidden to protect your privacy.')}</div>
          </div>
        </Section>

        <Section title="Approval">
          <div className="max-w-[560px] overflow-hidden rounded-3xl border border-border-default-secondary shadow-popover">
            <ApprovalSheet approval={pendingApproval} index={0} count={1} embedded onDecide={() => undefined} />
          </div>
        </Section>
      </div>
    </div>
  );
}

function Section({ title, children }: { title: string; children: React.ReactNode }) {
  const { t } = useI18n();
  return (
    <section className="rounded-xl border border-border-default-secondary p-4">
      <h2 className="mb-3 text-sm font-medium">{t(title)}</h2>
      {children}
    </section>
  );
}
