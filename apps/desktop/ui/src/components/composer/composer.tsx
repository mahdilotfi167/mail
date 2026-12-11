import { useEffect, useRef, useState } from 'react';
import {
  AlignLeft,
  AlignRight,
  Bold,
  ChevronDown,
  Indent,
  Italic,
  Link2,
  List,
  ListOrdered,
  Outdent,
  Paperclip,
  Send,
  Sparkles,
  Strikethrough,
  Underline,
  X,
} from 'lucide-react';
import type { Attachment, ComposerDraft } from '@/api/types';
import { useApp } from '@/app/app-context';
import { useAction } from '@/app/actions';
import { useSettings } from '@/app/settings-context';
import { useI18n } from '@/i18n/i18n';
import { useComposerActions, useProviderList } from '@/data/hooks';
import { openComposerWindow } from '@/api/windows';
import { cn } from '@/lib/utils';
import { Button } from '@/components/ui/button';
import { IconButton } from '@/components/ui/icon-button';
import { Input, Textarea } from '@/components/ui/input';
import { Avatar } from '@/components/ui/avatar';
import { Dialog, DialogContent, DialogFooter, DialogHeader } from '@/components/ui/dialog';
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuLabel, DropdownMenuSeparator, DropdownMenuTrigger } from '@/components/ui/dropdown-menu';
import { AiBlock } from '@/components/ai/ai-block';
import { ProviderChip } from '@/components/ai/provider-chip';
import { AttachmentTile } from '@/components/mail/attachment-tile';
import { RecipientField } from './recipient-field';

const AI_ACTIONS = [
  'Improve writing',
  'Make shorter',
  'Make more formal',
  'Make friendlier',
  'Fix spelling and grammar',
  'Translate to Persian',
  'Translate to English',
  'Write a reply for me',
];

export function Composer({
  initial,
  inline = false,
  onClose,
  standalone = false,
}: {
  initial: ComposerDraft;
  inline?: boolean;
  onClose: () => void;
  standalone?: boolean;
}) {
  const { t, time } = useI18n();
  const { accounts, activeAccountId, toast, setAgentOpen } = useApp();
  const { settings } = useSettings();
  const providers = useProviderList();
  const provider = providers.data?.profiles.find((item) => item.selected) ?? providers.data?.profiles.find((item) => item.configured);
  const actions = useComposerActions();
  const [draft, setDraft] = useState<ComposerDraft>({ ...initial });
  const [ccOpen, setCcOpen] = useState(initial.cc.length > 0);
  const [bccOpen, setBccOpen] = useState(initial.bcc.length > 0);
  const [savedAt, setSavedAt] = useState<Date | null>(null);
  const [saving, setSaving] = useState(false);
  const [check, setCheck] = useState<string[] | null>(null);
  const [discardOpen, setDiscardOpen] = useState(false);
  const [aiPreview, setAiPreview] = useState<{ before: string; after: string; label: string } | null>(null);
  const [dragOver, setDragOver] = useState(false);
  const [sending, setSending] = useState(false);
  const fileRef = useRef<HTMLInputElement>(null);
  const saveTimer = useRef<number | null>(null);
  const dirty = useRef(false);

  const account = accounts.find((item) => item.id === (draft.accountId || activeAccountId)) ?? accounts[0];
  const hasContent = draft.to.length > 0 || draft.subject.trim().length > 0 || draft.body.trim().length > 0 || draft.attachments.length > 0;

  useEffect(() => {
    if (!dirty.current) return;
    setSaving(true);
    if (saveTimer.current) window.clearTimeout(saveTimer.current);
    saveTimer.current = window.setTimeout(() => {
      void actions.saveDraft.mutateAsync(draft).then(
        () => {
          setSaving(false);
          setSavedAt(new Date());
        },
        () => setSaving(false),
      );
    }, 900);
    return () => {
      if (saveTimer.current) window.clearTimeout(saveTimer.current);
    };
    // Intentionally keyed only on the draft content: mutation objects are
    // recreated on render and must not retrigger autosave.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [draft]);

  const update = (patch: Partial<ComposerDraft>) => {
    dirty.current = true;
    setDraft((current) => ({ ...current, ...patch }));
  };

  const addFiles = (files: FileList | null) => {
    if (!files?.length) return;
    const next: Attachment[] = Array.from(files).map((file, index) => ({
      id: `att-new-${Date.now()}-${index}`,
      name: file.name,
      size: file.size,
      mime: file.type || 'application/octet-stream',
      kind: file.type.startsWith('image/') ? 'image' : /\.(xlsx?|csv)$/i.test(file.name) ? 'document' : 'file',
      inline: false,
      dangerous: /\.(exe|js|scr|bat|msi|ps1|vbs|lnk)$/i.test(file.name),
    }));
    update({ attachments: [...draft.attachments, ...next] });
  };

  const applyAi = (label: string) => {
    const before = draft.body;
    let after = before;
    if (label === 'Make shorter') after = before.split(/\n{2,}/).slice(0, 2).join('\n\n');
    else if (label === 'Make more formal') after = `Dear ${draft.to[0]?.name ?? 'colleague'},\n\n${before}\n\nKind regards,\n${account?.displayName ?? ''}`;
    else if (label === 'Make friendlier') after = `${before}\n\nThanks so much!`;
    else if (label === 'Fix spelling and grammar') after = before.replace(/\s+/g, ' ').replace(/\s([,.!?])/g, '$1');
    else if (label === 'Translate to Persian') after = `سلام،\n\n${before}`;
    else if (label === 'Translate to English') after = `Hello,\n\n${before}`;
    else if (label === 'Write a reply for me') after = `Hi ${draft.to[0]?.name ?? 'there'},\n\nThanks for the message. I will review the details and get back to you by Thursday.\n\nBest,\n${account?.displayName ?? ''}`;
    else after = before.replace(/\bvery\b/gi, '').trim();
    setAiPreview({ before, after, label });
  };

  const preSend = () => {
    const problems: string[] = [];
    if (!draft.subject.trim()) problems.push(t('The subject is empty.'));
    if (/(attached|attachment|پیوست)/i.test(draft.body) && draft.attachments.length === 0) problems.push(t('You mentioned an attachment, but none is attached.'));
    const external = [...draft.to, ...draft.cc, ...draft.bcc].some((person) => !person.email.toLowerCase().endsWith('@bluteam.ir'));
    if (external && settings.warnExternal) problems.push(t('This message has external recipients.'));
    if (problems.length > 0) {
      setCheck(problems);
      return;
    }
    void send();
  };

  const send = async () => {
    setCheck(null);
    setSending(true);
    try {
      const response = await actions.send.mutateAsync(draft);
      toast(t('Sending… Undo'), {
        actionLabel: t('Undo'),
        action: () => toast(t('Message sent.')),
      });
      void response;
      onClose();
    } catch (error) {
      toast(error instanceof Error ? error.message : t('Something went wrong.'), { tone: 'negative' });
    } finally {
      setSending(false);
    }
  };

  const discard = () => {
    if (hasContent) setDiscardOpen(true);
    else onClose();
  };

  const popOut = async () => {
    const opened = await openComposerWindow({ draft });
    if (opened) onClose();
    else toast(t('This action is not available right now.'), { tone: 'negative' });
  };

  useAction('send', () => { preSend(); return true; }, { when: ['composer'] });
  useAction('dismiss', () => { discard(); return true; }, { when: ['composer'] });

  return (
    <section
      aria-label={t('New message')}
      data-composer
      onDragOver={(event) => {
        event.preventDefault();
        setDragOver(true);
      }}
      onDragLeave={() => setDragOver(false)}
      onDrop={(event) => {
        event.preventDefault();
        setDragOver(false);
        addFiles(event.dataTransfer.files);
      }}
      className={cn(
        'relative flex min-h-0 flex-col bg-surface-default-primary',
        inline ? 'm-3 max-h-[520px] rounded-xl border border-border-default-secondary shadow-popover' : 'h-full',
        standalone && 'h-full',
      )}
    >
      {dragOver ? (
        <div className="absolute inset-0 z-20 flex items-center justify-center rounded-xl border-2 border-dashed border-border-brand-primary bg-surface-brand-secondary/90 text-sm font-medium text-content-brand-on-secondary">
          {t('Drop files to attach')}
        </div>
      ) : null}

      <header className="flex h-12 shrink-0 items-center gap-2 border-b border-border-default-secondary px-3">
        <span className="text-sm font-medium">{t(inline ? 'Reply' : 'New message')}</span>
        <div className="ms-auto flex items-center gap-1">
          {inline ? <Button variant="ghost" size="sm" onClick={() => void popOut()}>{t('Pop out')}</Button> : null}
          <IconButton label={t('Discard')} size="sm" onClick={discard}><X /></IconButton>
        </div>
      </header>

      <div className="min-h-0 flex-1 overflow-y-auto">
        <div className="flex min-h-9 items-center gap-2 border-b border-border-default-secondary px-3 py-1.5">
          <span className="w-16 shrink-0 text-sm text-content-default-secondary">{t('From')}</span>
          <DropdownMenu>
            <DropdownMenuTrigger asChild>
              <button type="button" className="inline-flex h-6 items-center gap-1.5 rounded-md px-1 text-sm hover:bg-surface-hover">
                {account ? <Avatar name={account.displayName} email={account.email} size={18} /> : null}
                <span className="truncate">{account?.email}</span>
                <ChevronDown className="size-3.5" />
              </button>
            </DropdownMenuTrigger>
            <DropdownMenuContent align="start">
              {accounts.map((item) => (
                <DropdownMenuItem key={item.id} onSelect={() => update({ accountId: item.id })}>
                  <span className="flex items-center gap-2"><Avatar name={item.displayName} email={item.email} size={20} />{item.email}</span>
                </DropdownMenuItem>
              ))}
            </DropdownMenuContent>
          </DropdownMenu>
        </div>
        <RecipientField id="composer-to" label="To" value={draft.to} onChange={(to) => update({ to })} autoFocus />
        {ccOpen ? <RecipientField id="composer-cc" label="Cc" value={draft.cc} onChange={(cc) => update({ cc })} /> : null}
        {bccOpen ? <RecipientField id="composer-bcc" label="Bcc" value={draft.bcc} onChange={(bcc) => update({ bcc })} /> : null}
        <div className="flex items-center gap-2 border-b border-border-default-secondary px-3 py-1">
          {!ccOpen ? <Button variant="ghost" size="sm" className="h-6 px-1 text-2xs" onClick={() => setCcOpen(true)}>{t('Add Cc')}</Button> : null}
          {!bccOpen ? <Button variant="ghost" size="sm" className="h-6 px-1 text-2xs" onClick={() => setBccOpen(true)}>{t('Add Bcc')}</Button> : null}
        </div>
        <div className="field-row flex items-center gap-2 border-b border-border-default-secondary px-3 py-1.5">
          <label htmlFor="composer-subject" className="w-16 shrink-0 text-sm text-content-default-secondary">{t('Subject')}</label>
          <Input
            id="composer-subject"
            bare
            value={draft.subject}
            onChange={(event) => update({ subject: event.target.value })}
            dir="auto"
            placeholder={t('Add a subject')}
            className="h-7 border-0 px-1 text-sm"
          />
        </div>

        <div className="flex flex-wrap items-center gap-0.5 border-b border-border-default-secondary px-2 py-1">
          {[
            { icon: Bold, label: 'Bold' },
            { icon: Italic, label: 'Italic' },
            { icon: Underline, label: 'Underline' },
            { icon: Strikethrough, label: 'Strikethrough' },
          ].map(({ icon: Icon, label }) => (
            <TooltipButton key={label} label={t(label)} onClick={() => update({ body: draft.body })}><Icon /></TooltipButton>
          ))}
          <span className="mx-1 h-4 w-px bg-border-default-secondary" />
          <TooltipButton label={t('Bulleted list')} onClick={() => update({ body: `${draft.body}\n• ` })}><List /></TooltipButton>
          <TooltipButton label={t('Numbered list')} onClick={() => update({ body: `${draft.body}\n1. ` })}><ListOrdered /></TooltipButton>
          <TooltipButton label={t('Outdent')} onClick={() => update({ body: draft.body })}><Outdent /></TooltipButton>
          <TooltipButton label={t('Indent')} onClick={() => update({ body: draft.body })}><Indent /></TooltipButton>
          <span className="mx-1 h-4 w-px bg-border-default-secondary" />
          <TooltipButton label={t('Right to left')} onClick={() => update({ body: draft.body })}><AlignRight data-mirror-rtl /></TooltipButton>
          <TooltipButton label={t('Left to right')} onClick={() => update({ body: draft.body })}><AlignLeft data-mirror-rtl /></TooltipButton>
          <span className="mx-1 h-4 w-px bg-border-default-secondary" />
          <TooltipButton label={t('Link')} onClick={() => update({ body: `${draft.body} [link](https://)` })}><Link2 /></TooltipButton>
          <TooltipButton label={t('Attach')} onClick={() => fileRef.current?.click()}><Paperclip /></TooltipButton>
          <DropdownMenu>
            <DropdownMenuTrigger asChild>
              <Button variant="ghost" size="sm" className="h-7"><Sparkles className="size-3.5 text-content-ai-primary" /> {t('AI menu')} <ChevronDown className="size-3" /></Button>
            </DropdownMenuTrigger>
            <DropdownMenuContent align="start">
              <DropdownMenuLabel>{t('AI menu')}</DropdownMenuLabel>
              {AI_ACTIONS.map((label) => (
                <DropdownMenuItem key={label} icon={<Sparkles />} onSelect={() => applyAi(label)}>{t(label)}</DropdownMenuItem>
              ))}
              <DropdownMenuSeparator />
              <DropdownMenuItem icon={<Sparkles />} onSelect={() => setAgentOpen(true)}>{t('Ask AI')}</DropdownMenuItem>
            </DropdownMenuContent>
          </DropdownMenu>
        </div>

        {aiPreview ? (
          <div className="p-2">
            <AiBlock label={aiPreview.label} model={settings.defaultModel} footer={false}>
              <div className="space-y-2 rounded-lg border border-border-default-secondary bg-surface-default-primary p-2 text-sm">
                <div className="text-content-negative-primary line-through decoration-content-negative-primary/60">{aiPreview.before || '—'}</div>
                <div className="text-content-positive-primary underline decoration-content-positive-primary/50">{aiPreview.after || '—'}</div>
              </div>
              <div className="mt-2 flex items-center gap-1">
                <Button size="sm" variant="primary" onClick={() => { update({ body: aiPreview.after }); setAiPreview(null); }}>{t('Replace')}</Button>
                <Button size="sm" variant="secondary" onClick={() => { update({ body: `${draft.body}\n\n${aiPreview.after}` }); setAiPreview(null); }}>{t('Insert below')}</Button>
                <Button size="sm" variant="ghost" onClick={() => applyAi(aiPreview.label)}>{t('Try again')}</Button>
                <Button size="sm" variant="ghost" onClick={() => setAiPreview(null)}>{t('Discard')}</Button>
              </div>
            </AiBlock>
          </div>
        ) : null}

        <div className="relative min-h-[180px] flex-1 px-4 py-3">
          <Textarea
            bare
            value={draft.body}
            onChange={(event) => update({ body: event.target.value })}
            dir="auto"
            placeholder={t('Write your message…')}
            className="min-h-[180px] resize-none border-0 bg-transparent px-0 py-0 font-content text-content leading-6"
          />
          <div className="mt-2 border-t border-border-default-secondary pt-2 text-xs text-content-default-secondary">-- {t('Signature')}</div>
        </div>

        {draft.attachments.length > 0 ? (
          <div className="flex flex-wrap gap-2 border-t border-border-default-secondary px-3 py-2">
            {draft.attachments.map((attachment) => (
              <div key={attachment.id} className="relative">
                <AttachmentTile attachment={attachment} />
                <button type="button" aria-label={t('Remove')} onClick={() => update({ attachments: draft.attachments.filter((item) => item.id !== attachment.id) })} className="absolute -end-1 -top-1 flex size-4 items-center justify-center rounded-full border border-border-default-secondary bg-surface-default-primary text-content-default-secondary">×</button>
              </div>
            ))}
          </div>
        ) : null}
      </div>

      <footer className="flex min-h-12 shrink-0 items-center gap-2 border-t border-border-default-secondary px-3 py-2">
        <div className="inline-flex">
          <Button variant="primary" size="lg" disabled={sending} onClick={preSend} className="rounded-e-none">
            {sending ? t('Sending…') : t('Send')}
          </Button>
          <DropdownMenu>
            <DropdownMenuTrigger asChild>
              <Button variant="primary" size="lg" className="rounded-s-none border-s border-black/10 px-1.5"><ChevronDown className="size-3.5" /></Button>
            </DropdownMenuTrigger>
            <DropdownMenuContent align="start">
              <DropdownMenuItem onSelect={() => toast(t('Send later…'))}>{t('Send later…')}</DropdownMenuItem>
              <DropdownMenuItem onSelect={() => void send()}>{t('Send and archive')}</DropdownMenuItem>
            </DropdownMenuContent>
          </DropdownMenu>
        </div>
        <Button variant="ghost" size="sm" onClick={discard}>{t('Discard')}</Button>
        <span className="ms-auto flex items-center gap-2 text-2xs text-content-default-secondary">
          {saving ? t('Saving') : savedAt ? t('Saved {time}', { time: time(savedAt) }) : draft.body ? t('Saved just now') : null}
          <ProviderChip provider={provider} compact />
        </span>
        <input ref={fileRef} type="file" multiple hidden onChange={(event) => addFiles(event.target.files)} aria-label={t('Add attachment')} />
      </footer>

      <Dialog open={discardOpen} onOpenChange={setDiscardOpen}>
        <DialogContent width={420}>
          <DialogHeader title={t('Keep draft?')} onClose={() => setDiscardOpen(false)} closeLabel={t('Close')} />
          <DialogFooter>
            <Button variant="ghost" onClick={() => { setDiscardOpen(false); onClose(); }}>{t('Discard')}</Button>
            <Button variant="secondary" onClick={() => setDiscardOpen(false)}>{t('Keep')}</Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>

      <Dialog open={check !== null} onOpenChange={(open) => !open && setCheck(null)}>
        <DialogContent width={460}>
          <DialogHeader title={t('Send')} onClose={() => setCheck(null)} closeLabel={t('Close')} />
          <div className="space-y-1.5 px-6 py-4">
            {(check ?? []).map((problem) => (
              <div key={problem} className="flex items-start gap-2 rounded-lg bg-surface-warning-secondary px-2.5 py-2 text-sm text-content-warning-on-secondary">{problem}</div>
            ))}
          </div>
          <DialogFooter>
            <Button variant="ghost" onClick={() => setCheck(null)}>{t('Cancel')}</Button>
            <Button variant="primary" onClick={() => void send()}>{t('Send anyway')}</Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </section>
  );
}

function TooltipButton({ label, onClick, children }: { label: string; onClick: () => void; children: React.ReactNode }) {
  return (
    <button type="button" aria-label={label} title={label} onClick={onClick} className="flex size-7 items-center justify-center rounded-md text-content-default-secondary hover:bg-surface-hover hover:text-content-default-primary [&_svg]:size-3.5">
      {children}
    </button>
  );
}

export function shouldOpenWindow(draft: ComposerDraft, setting: boolean): boolean {
  return setting && draft.kind === 'new';
}
