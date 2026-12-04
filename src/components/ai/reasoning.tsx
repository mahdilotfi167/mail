import { Brain, ChevronDown } from 'lucide-react';
import { Collapsible as CollapsiblePrimitive } from 'radix-ui';
import { useState } from 'react';
import { useI18n } from '@/i18n/i18n';
import { detectDirection } from '@/i18n/direction';

export function Reasoning({
  text,
  seconds,
}: {
  text: string;
  seconds: number;
}) {
  const { t, number } = useI18n();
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
        <span>{t('Thought for {seconds}s', { seconds: number(seconds) })}</span>
        <ChevronDown
          className="size-3 transition-transform group-data-[state=open]/reasoning:rotate-180"
          aria-hidden="true"
        />
      </CollapsiblePrimitive.Trigger>
      <CollapsiblePrimitive.Content className="overflow-hidden">
        <p
          className="my-2 border-s-2 border-border-default-secondary ps-3 font-content text-[12px] leading-relaxed text-content-default-secondary"
          dir={detectDirection(text)}
        >
          {text}
        </p>
      </CollapsiblePrimitive.Content>
    </CollapsiblePrimitive.Root>
  );
}
