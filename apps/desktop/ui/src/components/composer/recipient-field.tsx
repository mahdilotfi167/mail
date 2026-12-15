import { useMemo, useRef, useState } from 'react';
import { X } from 'lucide-react';
import type { Contact } from '@/api/types';
import { useI18n } from '@/i18n/i18n';
import { usePeople } from '@/data/hooks';
import { cn } from '@/lib/utils';
import { Avatar } from '@/components/ui/avatar';
import { Badge } from '@/components/ui/badge';
import { useSettings } from '@/app/settings-context';

export function validRecipientAddress(value: string) {
  return /^[^\s@<> ,;:"\p{Cc}]+@[^\s@<> ,;:"\p{Cc}]+\.[^\s@<> ,;:"\p{Cc}]+$/u.test(value.trim());
}

export function parseRecipients(value: string): Contact[] {
  return value
    .split(/[,;]+|\s{2,}/)
    .map((part) => part.trim())
    .filter(Boolean)
    .map((part) => {
      const match = part.match(/^(.*?)\s*<([^>]+)>$/);
      if (match) return { name: match[1]!.trim() || match[2]!, email: match[2]!.trim() };
      if (part.includes('@')) return { name: part, email: part };
      return { name: part, email: part };
    });
}

export function RecipientField({
  label,
  value,
  onChange,
  autoFocus,
  onPendingChange,
  id,
}: {
  label: string;
  value: Contact[];
  onChange: (contacts: Contact[]) => void;
  autoFocus?: boolean;
  onPendingChange?: (pending: boolean) => void;
  id?: string;
}) {
  const { t, bdi } = useI18n();
  const { settings } = useSettings();
  const [query, setQuery] = useState('');
  const [open, setOpen] = useState(false);
  const inputRef = useRef<HTMLInputElement>(null);
  const people = usePeople(query.trim());
  const suggestions = useMemo(() => {
    const existing = new Set(value.map((contact) => contact.email.toLowerCase()));
    const found = (people.data?.people ?? []).filter((person) => !existing.has(person.email.toLowerCase())).slice(0, 7);
    if (validRecipientAddress(query) && !existing.has(query.trim().toLowerCase())) {
      found.unshift({ name: query.trim(), email: query.trim() });
    }
    return found;
  }, [people.data, query, value]);

  const add = (contacts: Contact[]) => {
    const existing = new Set(value.map((contact) => contact.email.toLowerCase()));
    const next = [...value];
    for (const contact of contacts) {
      if (!contact.email || existing.has(contact.email.toLowerCase())) continue;
      existing.add(contact.email.toLowerCase());
      next.push(contact);
    }
    onChange(next);
    setQuery('');
    onPendingChange?.(false);
    setOpen(false);
  };

  const commit = () => {
    if (!query.trim()) return;
    add(parseRecipients(query));
  };

  return (
    <div className="field-row relative flex min-h-9 items-start gap-2 border-b border-border-default-secondary px-3 py-1.5">
      <label htmlFor={id} className="w-16 shrink-0 pt-1 text-sm text-content-default-secondary">{t(label)}</label>
      <div className="flex min-w-0 flex-1 flex-wrap items-center gap-1">
        {value.map((contact) => {
          const valid = validRecipientAddress(contact.email);
          const external = !contact.email.toLowerCase().endsWith('@bluteam.ir');
          return (
            <span
              key={contact.email + contact.name}
              className={cn(
                'inline-flex h-6 max-w-[240px] items-center gap-1 rounded-full border bg-surface-default-secondary ps-0.5 pe-1 text-xs',
                valid ? 'border-border-default-secondary' : 'border-content-negative-primary',
              )}
              title={valid ? contact.email : t('Invalid address')}
            >
              <Avatar name={contact.name} email={contact.email} size={18} />
              <bdi className="truncate" dir="auto">{contact.name || contact.email}</bdi>
              {external ? <Badge tone="warning" className="h-4 px-1 text-2xs">{t('External')}</Badge> : null}
              <button
                type="button"
                aria-label={`${t('Remove')} ${contact.name}`}
                onClick={() => onChange(value.filter((item) => item !== contact))}
                className="flex size-4 items-center justify-center rounded-full text-content-default-secondary hover:bg-surface-hover"
              >
                <X className="size-3" />
              </button>
            </span>
          );
        })}
        <input
          id={id}
          data-bare="true"
          ref={inputRef}
          value={query}
          autoFocus={autoFocus}
          dir="auto"
          onFocus={() => setOpen(true)}
          onBlur={() => window.setTimeout(() => setOpen(false), 120)}
          onChange={(event) => {
            setQuery(event.target.value);
            onPendingChange?.(!!event.target.value.trim());
            setOpen(true);
          }}
          onKeyDown={(event) => {
            if (event.key === 'Enter' || event.key === ',' || event.key === ';' || event.key === 'Tab') {
              if (query.trim()) {
                event.preventDefault();
                commit();
              }
            } else if (event.key === 'Backspace' && !query && value.length > 0) {
              onChange(value.slice(0, -1));
            } else if (event.key === 'Escape') {
              setOpen(false);
            }
          }}
          onPaste={(event) => {
            const text = event.clipboardData.getData('text');
            if (text.includes(',') || text.includes(';') || /\s<[^>]+>/.test(text)) {
              event.preventDefault();
              add(parseRecipients(text));
            }
          }}
          placeholder={value.length === 0 ? t('Type a name or address') : ''}
          className="h-6 min-w-[120px] flex-1 bg-transparent text-sm placeholder:text-content-default-tertiary"
        />
      </div>
      {open && query.trim().length > 0 && suggestions.length > 0 ? (
        <div className="absolute inset-x-12 top-full z-30 mt-1 max-h-64 overflow-y-auto rounded-xl border border-border-default-secondary bg-surface-default-primary p-1 shadow-popover">
          {suggestions.map((person, index) => (
            <button
              key={`${person.email}-${index}`}
              type="button"
              onMouseDown={(event) => {
                event.preventDefault();
                add([person]);
              }}
              className="flex w-full items-center gap-2 rounded-md px-2 py-1.5 text-start hover:bg-surface-hover"
            >
              <Avatar name={person.name} email={person.email} size={24} />
              <span className="min-w-0 flex-1">
                <span className="block truncate text-sm" dir="auto">{bdi(person.name)}</span>
                <span className="block truncate text-2xs text-content-default-secondary" dir="ltr">{person.email}</span>
              </span>
              {person.external ? <Badge tone="warning">{t('External')}</Badge> : null}
              {person.directory ? <Badge tone="neutral">{t('Directory')}</Badge> : null}
            </button>
          ))}
          <div className="px-2 py-1 text-2xs text-content-default-secondary">
            {settings.providers.length > 0 ? t('Enter, comma, Tab or semicolon commits') : null}
          </div>
        </div>
      ) : null}
    </div>
  );
}
