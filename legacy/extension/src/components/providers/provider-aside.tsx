import { LockKeyhole, ShieldCheck } from 'lucide-react';
import { PROVIDERS, type ProviderId } from '@/providers/config';
import { useI18n } from '@/i18n/i18n';

const ASIDE_COPY: Record<ProviderId, string> = {
  codex:
    "Sign in on OpenAI's website with the displayed device code. Device-code login must be enabled in your ChatGPT account or workspace security settings. No local callback server is needed.",
  openrouter:
    'Requests go directly to OpenRouter. Your API key, available models, and billing are managed in your OpenRouter account.',
  custom:
    'Hosted OpenAI-compatible APIs, local servers such as Ollama or LM Studio, and your own gateways are supported. Use HTTPS remotely, or loopback HTTP locally.',
};

export function ProviderAside({ providerId }: { providerId: ProviderId }) {
  const { t } = useI18n();
  const provider = PROVIDERS[providerId];

  return (
    <aside className="space-y-4">
      <div className="rounded-xl border border-border-default-secondary bg-surface-default-secondary/45 p-4">
        <div className="flex items-center gap-2">
          <span className="flex size-7 items-center justify-center rounded-full bg-surface-default-primary text-content-brand-primary">
            <LockKeyhole className="size-3.5" aria-hidden="true" />
          </span>
          <h3 className="text-[12.5px] font-bold text-content-default-primary">
            {t('What leaves your browser?')}
          </h3>
        </div>
        <p className="mt-2.5 text-[11px] leading-relaxed text-content-default-secondary">
          {t(
            'Your chat, assistant instructions, and mailbox data the assistant reads go to your selected AI provider. Tool results are saved in local chat history. Your Outlook session stays in the browser.',
          )}
        </p>
        <p className="mt-2 text-[10.5px] leading-relaxed text-content-default-secondary">
          {t('Start a new chat if you do not want your previous messages sent to a different provider.')}
        </p>

        <div className="my-3 h-px bg-border-default-secondary" />

        <div className="flex items-center gap-2">
          <span className="flex size-7 items-center justify-center rounded-full bg-surface-default-primary text-content-brand-primary">
            <ShieldCheck className="size-3.5" aria-hidden="true" />
          </span>
          <h3 className="text-[12.5px] font-bold text-content-default-primary">
            {t('Provider notes')}
          </h3>
        </div>
        <p className="mt-2.5 text-[11px] leading-relaxed text-content-default-secondary">
          {t(ASIDE_COPY[providerId])}
        </p>

        <div className="my-3 h-px bg-border-default-secondary" />

        <p className="text-[10.5px] leading-relaxed text-content-default-secondary">
          {t(
            'Tokens and API keys are stored in Chrome local storage. They are not encrypted at rest and are excluded from any export.',
          )}
        </p>
        <p className="mt-2 text-[10.5px] leading-relaxed text-content-default-secondary">
          {t(
            "Connection tests make a small request and use your provider's allowance.",
          )}
        </p>
      </div>

      <div className="rounded-xl border border-border-default-secondary p-3.5">
        <p className="text-[11px] font-bold text-content-default-primary">
          {t('One provider at a time')}
        </p>
        <p className="mt-1 text-[10.5px] leading-relaxed text-content-default-secondary">
          {t(
            'Switching the selection never overwrites another provider’s key, model, or session. This panel is editing {provider}.',
            { provider: t(provider.name) },
          )}
        </p>
      </div>
    </aside>
  );
}
