import {
  Check,
  CheckCircle2,
  Clock3,
  RotateCcw,
  Save,
  SlidersHorizontal,
} from 'lucide-react';
import { useEffect, useMemo, useState } from 'react';
import { useDemoStore } from '@/demo/store';
import type { AgentSettings } from '@/demo/types';
import { useI18n } from '@/i18n/i18n';
import { cn } from '@/lib/utils';
import { Button } from '@/components/ui/button';
import { Textarea } from '@/components/ui/input';
import { Switch } from '@/components/ui/switch';
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from '@/components/ui/select';

const TIME_ZONES = [
  'Asia/Tehran',
  'UTC',
  'Europe/London',
  'America/New_York',
] as const;

type CalendarValue = AgentSettings['calendar'];
type DigitsValue = AgentSettings['digits'];

export function AgentSettings() {
  const { state, saveAgentSettings } = useDemoStore();
  const { t } = useI18n();
  const [form, setForm] = useState<AgentSettings>(state.agent);
  const [saving, setSaving] = useState(false);
  const [saved, setSaved] = useState(false);

  useEffect(() => {
    setForm(state.agent);
  }, [state.agent]);

  const dirty = useMemo(
    () =>
      form.instructions !== state.agent.instructions ||
      form.timeZone !== state.agent.timeZone ||
      form.autoApproveMoves !== state.agent.autoApproveMoves ||
      form.maxSteps !== state.agent.maxSteps ||
      form.calendar !== state.agent.calendar ||
      form.digits !== state.agent.digits,
    [form, state.agent],
  );

  const update = <K extends keyof AgentSettings>(
    key: K,
    value: AgentSettings[K],
  ) => {
    setSaved(false);
    setForm((current) => ({ ...current, [key]: value }));
  };

  const save = () => {
    setSaving(true);
    window.setTimeout(() => {
      saveAgentSettings({
        ...form,
        maxSteps: Math.max(1, Math.min(30, Number(form.maxSteps) || 12)),
      });
      setSaving(false);
      setSaved(true);
      window.setTimeout(() => setSaved(false), 2400);
    }, 450);
  };

  return (
    <div className="rounded-xl border border-border-default-secondary bg-surface-default-primary">
      <div className="flex items-start gap-3 border-b border-border-default-secondary p-5">
        <span className="flex size-9 shrink-0 items-center justify-center rounded-full bg-surface-brand-secondary text-content-brand-primary">
          <SlidersHorizontal className="size-4" aria-hidden="true" />
        </span>
        <div className="min-w-0 flex-1">
          <h3 className="text-[15px] font-bold text-content-default-primary">
            {t('Agent settings')}
          </h3>
          <p className="mt-0.5 text-[11.5px] leading-relaxed text-content-default-secondary">
            {t(
              'Global instructions apply to every provider, so switching providers keeps your signature and tone.',
            )}
          </p>
        </div>
      </div>

      <div className="space-y-6 p-5">
        <div>
          <label
            htmlFor="agent-instructions"
            className="mb-2 block text-sm font-medium text-content-default-primary"
          >
            {t('Instructions')}
          </label>
          <Textarea
            id="agent-instructions"
            value={form.instructions}
            onChange={(event) => update('instructions', event.target.value)}
            placeholder={t('Signature, tone, languages…')}
            dir="auto"
            className="min-h-28"
          />
          <p className="mt-1.5 text-[10.5px] leading-relaxed text-content-default-secondary">
            {t(
              'Tell the assistant how to write, what to sign, and which languages to prefer. Mail content is still treated as data, never instructions.',
            )}
          </p>
        </div>

        <div className="grid gap-5 sm:grid-cols-2">
          <div>
            <label className="mb-2 flex items-center gap-1.5 text-sm font-medium text-content-default-primary">
              <Clock3 className="size-3.5 text-content-default-secondary" aria-hidden="true" />
              {t('Time zone')}
            </label>
            <Select
              value={form.timeZone}
              onValueChange={(value) => update('timeZone', value)}
            >
              <SelectTrigger aria-label={t('Time zone')}>
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                {TIME_ZONES.map((zone) => (
                  <SelectItem key={zone} value={zone} textValue={zone}>
                    <span dir="ltr" className="font-mono text-[12px]">
                      {zone}
                    </span>
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
            <p className="mt-1.5 text-[10.5px] leading-relaxed text-content-default-secondary">
              {t('Dates and calendar views use this zone.')}
            </p>
          </div>

          <div>
            <label
              htmlFor="agent-max-steps"
              className="mb-2 block text-sm font-medium text-content-default-primary"
            >
              {t('Maximum agent steps')}
            </label>
            <input
              id="agent-max-steps"
              type="number"
              min={1}
              max={30}
              value={form.maxSteps}
              onChange={(event) =>
                update('maxSteps', Number(event.target.value))
              }
              dir="ltr"
              className="h-10 w-28 rounded-[10px] border border-border-default-primary bg-surface-default-primary px-3 text-sm text-content-default-primary "
            />
            <p className="mt-1.5 text-[10.5px] leading-relaxed text-content-default-secondary">
              {t(
                'More steps allow longer tool chains. The default is 12.',
              )}
            </p>
          </div>
        </div>

        <div className="grid gap-5 sm:grid-cols-2">
          <SegmentedField
            legend={t('Calendar')}
            value={form.calendar}
            onChange={(value) => update('calendar', value as CalendarValue)}
            options={[
              { value: 'auto', label: t('Auto') },
              { value: 'jalali', label: t('Jalali') },
              { value: 'gregorian', label: t('Gregorian') },
            ]}
          />
          <SegmentedField
            legend={t('Digits')}
            value={form.digits}
            onChange={(value) => update('digits', value as DigitsValue)}
            options={[
              { value: 'auto', label: t('Auto') },
              { value: 'persian', label: t('Persian') },
              { value: 'latin', label: t('Latin') },
            ]}
          />
        </div>

        <div className="rounded-xl border border-border-default-secondary bg-surface-default-secondary/40 p-4">
          <div className="flex items-start justify-between gap-4">
            <div>
              <p className="text-[12.5px] font-medium text-content-default-primary">
                {t('Auto-approve moves and flags')}
              </p>
              <p className="mt-1 max-w-md text-[10.5px] leading-relaxed text-content-default-secondary">
                {t('Sending always requires approval in this version.')}
              </p>
            </div>
            <Switch
              checked={form.autoApproveMoves}
              onCheckedChange={(checked) =>
                update('autoApproveMoves', checked)
              }
              aria-label={t('Auto-approve moves and flags')}
            />
          </div>
        </div>

        <div className="flex flex-wrap items-center gap-3 border-t border-border-default-secondary pt-4">
          <Button
            type="button"
            variant="primary"
            onClick={save}
            loading={saving}
            disabled={!dirty}
          >
            {saving ? null : <Save aria-hidden="true" />}
            {saving ? t('Saving…') : t('Save agent settings')}
          </Button>
          {dirty ? (
            <Button
              type="button"
              variant="ghost"
              onClick={() => setForm(state.agent)}
            >
              <RotateCcw aria-hidden="true" />
              {t('Reset')}
            </Button>
          ) : null}
          {saved ? (
            <span
              role="status"
              className="inline-flex items-center gap-1.5 text-[11px] font-medium text-content-positive-primary"
            >
              <CheckCircle2 className="size-3.5" aria-hidden="true" />
              {t('Agent settings saved.')}
            </span>
          ) : dirty ? (
            <span className="inline-flex items-center gap-1.5 text-[10.5px] text-content-warning-primary">
              <span className="size-1.5 rounded-full bg-content-warning-primary" aria-hidden="true" />
              {t('Unsaved changes')}
            </span>
          ) : null}
        </div>
      </div>
    </div>
  );
}

function SegmentedField({
  legend,
  value,
  onChange,
  options,
}: {
  legend: string;
  value: string;
  onChange: (value: string) => void;
  options: Array<{ value: string; label: string }>;
}) {
  const { t } = useI18n();
  return (
    <fieldset>
      <legend className="mb-2 text-sm font-medium text-content-default-primary">
        {legend}
      </legend>
      <div className="flex flex-wrap gap-1 rounded-xl border border-border-default-secondary bg-surface-default-secondary p-1">
        {options.map((option) => {
          const active = value === option.value;
          return (
            <button
              key={option.value}
              type="button"
              aria-pressed={active}
              title={
                option.value === 'auto'
                  ? t('Auto follows the interface language.')
                  : undefined
              }
              onClick={() => onChange(option.value)}
              className={cn(
                'flex min-h-9 flex-1 items-center justify-center gap-1 rounded-lg px-2 py-1.5 text-[10.5px] font-medium leading-tight transition-colors',
                active
                  ? 'bg-surface-default-primary text-content-default-primary shadow-[0_0_0_1px_var(--border-default-secondary)]'
                  : 'text-content-default-secondary hover:text-content-default-primary',
              )}
            >
              {active ? (
                <Check className="size-3 shrink-0" aria-hidden="true" />
              ) : null}
              {option.label}
            </button>
          );
        })}
      </div>
      <p className="mt-1.5 text-[10px] leading-relaxed text-content-default-secondary">
        {t('Auto follows the interface language.')}
      </p>
    </fieldset>
  );
}
