import { Component, type ErrorInfo, type ReactNode } from 'react';
import { useI18n } from '@/i18n/i18n';

interface BoundaryProps {
  children: ReactNode;
  fallback: ReactNode;
}

class Boundary extends Component<BoundaryProps, { failed: boolean }> {
  state = { failed: false };

  static getDerivedStateFromError() {
    return { failed: true };
  }

  componentDidCatch(error: Error, info: ErrorInfo) {
    // Keep the failure visible in the console without exposing it to the user.
    console.error('Mail reader render failed', error, info.componentStack);
  }

  render() {
    return this.state.failed ? this.props.fallback : this.props.children;
  }
}

/**
 * Keeps one broken body from unmounting the whole reader.
 *
 * The fallback is already-sanitized plain text, drawn as text nodes only so it
 * cannot fail for the same reason the rich render did.
 */
export function MailErrorBoundary({ text, children }: { text?: string; children: ReactNode }) {
  const { t } = useI18n();
  const paragraphs = (text ?? '')
    .trim()
    .split(/\n{2,}/)
    .filter((paragraph) => paragraph.trim().length > 0);

  return (
    <Boundary
      fallback={(
        <div
          className="rounded-lg border border-border-default-secondary bg-surface-default-secondary px-3 py-2"
          data-mail-error="true"
          role="alert"
        >
          <p className="mb-2 text-2xs text-content-default-secondary">
            {t('This message could not be displayed. Showing its text instead.')}
          </p>
          <div className="space-y-1.5 text-sm text-content-default-primary" dir="auto">
            {paragraphs.length
              ? paragraphs.map((paragraph, index) => (
                <p key={index} className="whitespace-pre-wrap break-words">{paragraph}</p>
              ))
              : <p className="text-content-default-secondary">{t('No message text')}</p>}
          </div>
        </div>
      )}
    >
      {children}
    </Boundary>
  );
}

/**
 * Root safety net. Any render error outside a mail body gets a readable screen
 * with a reload action instead of a blank window.
 */
export function AppErrorBoundary({ children }: { children: ReactNode }) {
  const { t } = useI18n();
  return (
    <Boundary
      fallback={(
        <div
          className="flex min-h-full items-center justify-center bg-surface-default-primary p-6"
          data-app-error="true"
          role="alert"
        >
          <div className="max-w-sm rounded-xl border border-border-default-secondary bg-surface-default-secondary p-5 text-center">
            <p className="text-sm text-content-default-primary">{t('Something went wrong.')}</p>
            <button
              type="button"
              className="mt-3 rounded-md bg-surface-brand-primary px-3 py-1.5 text-sm text-content-brand-on-primary"
              onClick={() => window.location.reload()}
            >
              {t('Reload')}
            </button>
          </div>
        </div>
      )}
    >
      {children}
    </Boundary>
  );
}
