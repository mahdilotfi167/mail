import { fireEvent, render, renderHook, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { useState } from 'react';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { resetMockRuntime } from '@/api/mock';
import { AppProvider } from '@/app/app-context';
import { SettingsProvider } from '@/app/settings-context';
import { AgentPanel } from '@/components/ai/agent-panel';
import { Input, Textarea } from '@/components/ui/input';
import { TooltipProvider } from '@/components/ui/tooltip';
import { I18nProvider } from '@/i18n/i18n';
import { useInputDirection } from '@/i18n/direction';
import { liveTurns } from '@/lib/agent-live';

const setInterface = (dir: 'ltr' | 'rtl') => {
  document.documentElement.dir = dir;
};

beforeEach(() => setInterface('ltr'));
afterEach(() => setInterface('ltr'));

function typing(initial = '') {
  return renderHook(({ value }) => useInputDirection(value), { initialProps: { value: initial } });
}

describe('useInputDirection', () => {
  it('follows the interface while the field is empty', () => {
    expect(typing('').result.current).toBe('ltr');
    setInterface('rtl');
    expect(typing('').result.current).toBe('rtl');
  });

  it('ignores digits, spaces and punctuation, which carry no direction', () => {
    setInterface('rtl');
    expect(typing('  123 ?!').result.current).toBe('rtl');
    setInterface('ltr');
    expect(typing('۱۲۳ ؟').result.current).toBe('ltr');
  });

  it('flips with the first letter in either direction', () => {
    const { result, rerender } = typing('');
    rerender({ value: 'م' });
    expect(result.current).toBe('rtl');
    rerender({ value: '' });
    rerender({ value: 'a' });
    expect(result.current).toBe('ltr');
  });

  it('keeps a Persian sentence right to left when a Latin word follows', () => {
    const { result, rerender } = typing('');
    for (const value of ['میتونی', 'میتونی draft', 'میتونی draft هم تنظیم کنی؟']) {
      rerender({ value });
      expect(result.current).toBe('rtl');
    }
  });

  it('locks after enough letters, so a long Latin tail cannot flip the line', () => {
    const { result, rerender } = typing('');
    rerender({ value: 'میتونی لطفا اینو' });
    expect(result.current).toBe('rtl');
    rerender({ value: 'میتونی لطفا اینو deployment pipeline configuration review' });
    expect(result.current).toBe('rtl');
  });

  it('starts over after the field is cleared', () => {
    const { result, rerender } = typing('');
    rerender({ value: 'میتونی لطفا اینو انجام بدی' });
    expect(result.current).toBe('rtl');
    rerender({ value: '' });
    expect(result.current).toBe('ltr');
    rerender({ value: 'Can you check the inbox please' });
    expect(result.current).toBe('ltr');
  });

  it('decides at once for pasted text that is already long', () => {
    expect(typing('این یک متن طولانی فارسی است با چند Word انگلیسی').result.current).toBe('rtl');
    expect(typing('This is a long English text with a few کلمه فارسی inside').result.current).toBe('ltr');
  });
});

function Controlled({ kind }: { kind: 'input' | 'textarea' }) {
  const [value, setValue] = useState('');
  const props = { 'aria-label': 'field', value, onChange: (event: { target: { value: string } }) => setValue(event.target.value) };
  return kind === 'input' ? <Input {...props} /> : <Textarea {...props} />;
}

describe.each(['input', 'textarea'] as const)('shared %s', (kind) => {
  it('follows what is typed and returns to the interface direction when emptied', async () => {
    const user = userEvent.setup();
    render(<Controlled kind={kind} />);
    const field = screen.getByLabelText('field');
    expect(field).toHaveAttribute('dir', 'ltr');
    await user.type(field, 'میتونی draft');
    expect(field).toHaveAttribute('dir', 'rtl');
    await user.clear(field);
    expect(field).toHaveAttribute('dir', 'ltr');
    await user.type(field, 'hello');
    expect(field).toHaveAttribute('dir', 'ltr');
  });

  it('puts the empty field on the interface side in a Persian interface', () => {
    setInterface('rtl');
    render(<Controlled kind={kind} />);
    expect(screen.getByLabelText('field')).toHaveAttribute('dir', 'rtl');
  });

  it('keeps a direction the caller set', async () => {
    const user = userEvent.setup();
    const Field = kind === 'input' ? Input : Textarea;
    render(<Field aria-label="url" dir="ltr" defaultValue="" />);
    const field = screen.getByLabelText('url');
    await user.type(field, 'سلام');
    expect(field).toHaveAttribute('dir', 'ltr');
  });

  it('works without a value prop', async () => {
    const user = userEvent.setup();
    const Field = kind === 'input' ? Input : Textarea;
    render(<Field aria-label="free" />);
    await user.type(screen.getByLabelText('free'), 'سلام');
    expect(screen.getByLabelText('free')).toHaveAttribute('dir', 'rtl');
  });

  it('still reports changes to the caller', () => {
    const seen: string[] = [];
    const Field = kind === 'input' ? Input : Textarea;
    render(<Field aria-label="x" onChange={(event) => seen.push(event.target.value)} />);
    fireEvent.change(screen.getByLabelText('x'), { target: { value: 'سلام' } });
    expect(seen).toEqual(['سلام']);
  });
});

describe('fields that are not prose', () => {
  it.each(['password', 'number', 'email', 'url'])('a %s field keeps the interface direction', async (type) => {
    const user = userEvent.setup();
    render(<Input aria-label="f" type={type} defaultValue="" />);
    const field = screen.getByLabelText('f');
    expect(field).not.toHaveAttribute('dir', 'rtl');
    if (type === 'password') {
      await user.type(field, 'سلام');
      expect(field).not.toHaveAttribute('dir', 'rtl');
    }
  });
});

describe('assistant chat input', () => {
  beforeEach(() => {
    window.location.hash = '#/mail/f-inbox';
    resetMockRuntime();
    liveTurns.reset();
  });
  afterEach(() => liveTurns.reset());

  function mount() {
    const client = new QueryClient({ defaultOptions: { queries: { retry: false, staleTime: 0 }, mutations: { retry: false } } });
    return render(
      <QueryClientProvider client={client}>
        <SettingsProvider>
          <I18nProvider>
            <TooltipProvider delayDuration={0}>
              <AppProvider>
                <AgentPanel width={420} />
              </AppProvider>
            </TooltipProvider>
          </I18nProvider>
        </SettingsProvider>
      </QueryClientProvider>,
    );
  }

  it('lays out a Persian question with an English word right to left, then resets after sending', async () => {
    const user = userEvent.setup();
    mount();
    const input = await screen.findByPlaceholderText('Ask about your mail…', {}, { timeout: 20000 });
    expect(input).toHaveAttribute('dir', 'ltr');

    await user.type(input, 'میتونی draft هم تنظیم کنی؟');
    expect(input).toHaveAttribute('dir', 'rtl');

    await user.type(input, '{Enter}');
    // "draft" makes the mock answer with its draft reply.
    await screen.findByText(/I can prepare that reply/, {}, { timeout: 10000 });
    expect(input).toHaveValue('');
    expect(input).toHaveAttribute('dir', 'ltr');

    await user.type(input, 'Summarize my unread mail');
    expect(input).toHaveAttribute('dir', 'ltr');
  }, 40000);
});
