import { Brain, ChevronDown } from 'lucide-react';
import { Collapsible as CollapsiblePrimitive } from 'radix-ui';
import { useState } from 'react';
import { useI18n } from '@/i18n/i18n';
import { detectDirection } from '@/i18n/direction';
import { Markdown } from './markdown';

export function Reasoning({
  text,
  streaming,
}: {
  text: string;
  streaming: boolean;
}) {
  const { t } = useI18n();
  const [open, setOpen] = useState(false);

  return (
    <CollapsiblePrimitive.Root
      open={open}
      onOpenChange={setOpen}
      className="group/reasoning"
    >
      <CollapsiblePrimitive.Trigger
        type="button"
        className="inline-flex min-h-8 items-center gap-1.5 rounded-lg px-1.5 text-[11.5px] text-content-default-secondary transition-colors hover:bg-surface-default-secondary hover:text-content-default-primary"
      >
        <Brain className="size-3.5" aria-hidden="true" />
        <span>{t('Reasoning')}</span>
        <ChevronDown
          className="size-3 transition-transform group-data-[state=open]/reasoning:rotate-180"
          aria-hidden="true"
        />
      </CollapsiblePrimitive.Trigger>
      <CollapsiblePrimitive.Content className="overflow-hidden">
        <div
          className="my-2 border-s-2 border-border-default-secondary ps-3"
          dir={detectDirection(text)}
        >
          <Markdown streaming={streaming} className="agent-markdown--reasoning">{text}</Markdown>
        </div>
      </CollapsiblePrimitive.Content>
    </CollapsiblePrimitive.Root>
  );
}
