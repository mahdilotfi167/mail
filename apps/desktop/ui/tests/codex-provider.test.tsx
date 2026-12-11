import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { mailCommand } from '@/api/client';
import { SettingsProvider } from '@/app/settings-context';
import { ProvidersSection } from '@/components/settings/providers/providers-section';
import { I18nProvider } from '@/i18n/i18n';

async function showProvider(name: RegExp) {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  render(<QueryClientProvider client={client}>
    <SettingsProvider><I18nProvider><ProvidersSection /></I18nProvider></SettingsProvider>
  </QueryClientProvider>);
  fireEvent.click(await screen.findByRole('button', { name }));
}

const showCodex = () => showProvider(/OpenAI Codex subscription/);

async function chooseModel(name: string) {
  const picker = await screen.findByRole('combobox', { name: 'Model' });
  await waitFor(() => expect(picker).toBeEnabled());
  fireEvent.click(picker);
  fireEvent.click(await screen.findByRole('option', { name: new RegExp(name) }));
}

afterEach(async () => {
  vi.restoreAllMocks();
  await mailCommand('provider_auth_cancel', { kind: 'codex' });
  await mailCommand('provider_remove', { kind: 'codex' });
  await mailCommand('provider_remove', { kind: 'custom' });
  await mailCommand('provider_select', { kind: 'openrouter' });
});

describe('Codex provider', () => {
  it('has no experimental badge, provider name field or use-provider button', async () => {
    await showCodex();
    expect(screen.queryByText('Experimental')).not.toBeInTheDocument();
    expect(screen.queryByLabelText('Provider name')).not.toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'Use this provider' })).not.toBeInTheDocument();
  });

  it('authorizes, loads models by itself, and selects the provider on save', async () => {
    await showCodex();
    fireEvent.click(await screen.findByRole('button', { name: 'Authorize with OpenAI' }));
    expect(await screen.findByText('Finish signing in in your browser.')).toBeVisible();
    expect(await screen.findByText('demo@example.test · Demo', {}, { timeout: 3500 })).toBeVisible();
    expect(screen.queryByLabelText('API key')).not.toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'Load models' })).not.toBeInTheDocument();
    expect(screen.queryByRole('textbox', { name: 'Model' })).not.toBeInTheDocument();

    expect(screen.getByRole('button', { name: 'Test connection' })).toBeDisabled();
    await chooseModel('Test Codex Model');
    fireEvent.click(screen.getByRole('button', { name: 'Save provider' }));
    await waitFor(() => expect(screen.getByRole('button', { name: 'Test connection' })).toBeEnabled());
    expect(await screen.findByText('Selected')).toBeVisible();
    expect(screen.queryByRole('button', { name: 'Save provider' })).not.toBeInTheDocument();

    fireEvent.click(screen.getByRole('button', { name: 'Test connection' }));
    expect(await screen.findByText("Connection works. The model called the test tool. You're ready to chat.")).toBeVisible();

    fireEvent.click(screen.getByRole('button', { name: 'Disconnect' }));
    expect(await screen.findByRole('button', { name: 'Authorize with OpenAI' })).toBeVisible();
  });

  it('applies a different model at once on the selected provider', async () => {
    await showCodex();
    fireEvent.click(await screen.findByRole('button', { name: 'Authorize with OpenAI' }));
    expect(await screen.findByText('demo@example.test · Demo', {}, { timeout: 3500 })).toBeVisible();
    await chooseModel('Test Codex Model');
    fireEvent.click(screen.getByRole('button', { name: 'Save provider' }));
    await screen.findByText('Selected');

    await chooseModel('Test Codex Mini');
    await waitFor(async () => {
      const list = await mailCommand('provider_list', {});
      expect(list.profiles.find((item) => item.kind === 'codex')?.model).toBe('test-codex-mini');
    });
  });

  it('filters the model list as you type', async () => {
    await showCodex();
    fireEvent.click(await screen.findByRole('button', { name: 'Authorize with OpenAI' }));
    expect(await screen.findByText('demo@example.test · Demo', {}, { timeout: 3500 })).toBeVisible();
    const picker = await screen.findByRole('combobox', { name: 'Model' });
    await waitFor(() => expect(picker).toBeEnabled());
    fireEvent.click(picker);
    fireEvent.change(await screen.findByLabelText('Search models'), { target: { value: 'mini' } });
    expect(screen.getAllByRole('option')).toHaveLength(1);
    expect(screen.getByRole('option', { name: /Test Codex Mini/ })).toBeVisible();
  });

  it('shows and copies a device code and lets the user cancel', async () => {
    await showCodex();
    fireEvent.click(await screen.findByRole('button', { name: 'Authorize with OpenAI' }));
    fireEvent.click(await screen.findByRole('button', { name: 'Use a device code instead' }));
    expect(await screen.findByText('DEMO-CODE')).toBeVisible();
    fireEvent.click(screen.getByRole('button', { name: 'Copy code' }));
    expect(navigator.clipboard.writeText).toHaveBeenLastCalledWith('DEMO-CODE');
    fireEvent.click(screen.getByRole('button', { name: 'Cancel' }));
    expect(await screen.findByRole('button', { name: 'Authorize with OpenAI' })).toBeVisible();
    expect(screen.queryByText('DEMO-CODE')).not.toBeInTheDocument();
  });

  it('reports an expired attempt without authorizing', async () => {
    const start = Date.now();
    const clock = vi.spyOn(Date, 'now').mockReturnValue(start);
    await showCodex();
    fireEvent.click(await screen.findByRole('button', { name: 'Authorize with OpenAI' }));
    expect(await screen.findByText('Finish signing in in your browser.')).toBeVisible();
    clock.mockReturnValue(start + 300_001);
    expect(await screen.findByText('Sign-in timed out.', {}, { timeout: 3500 })).toBeVisible();
    expect(screen.getByRole('button', { name: 'Authorize with OpenAI' })).toBeVisible();
  });
});

describe('Switching providers', () => {
  it('opens on the selected provider once the list has loaded', async () => {
    await mailCommand('provider_auth_start', { kind: 'codex' });
    await mailCommand('provider_auth_status', { kind: 'codex' });
    await mailCommand('provider_save', { profile: { kind: 'codex', model: 'test-codex-model' } });
    const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    render(<QueryClientProvider client={client}>
      <SettingsProvider><I18nProvider><ProvidersSection /></I18nProvider></SettingsProvider>
    </QueryClientProvider>);
    expect(await screen.findByRole('heading', { name: 'OpenAI Codex subscription' })).toBeVisible();
  });

  it('selects an authorized provider by clicking it and keeps the other one saved', async () => {
    await mailCommand('provider_auth_start', { kind: 'codex' });
    await mailCommand('provider_auth_status', { kind: 'codex' });
    await mailCommand('provider_save', { profile: { kind: 'codex', model: 'test-codex-model' } });
    expect((await mailCommand('provider_list', {})).selected).toBe('codex');

    await showProvider(/^OpenRouter/);
    await waitFor(async () => expect((await mailCommand('provider_list', {})).selected).toBe('openrouter'));
    const list = await mailCommand('provider_list', {});
    const codex = list.profiles.find((item) => item.kind === 'codex');
    expect(codex?.configured).toBe(true);
    expect(codex?.model).toBe('test-codex-model');
    expect(screen.queryByRole('button', { name: 'Use this provider' })).not.toBeInTheDocument();
  });

  it('does not select a provider that is not set up yet', async () => {
    await showProvider(/OpenAI-compatible/);
    expect((await mailCommand('provider_list', {})).selected).toBe('openrouter');
    expect(screen.getByRole('button', { name: 'Save provider' })).toBeDisabled();
  });

  it('lets an OpenAI-compatible server without a catalog take a typed model', async () => {
    await showProvider(/OpenAI-compatible/);
    fireEvent.change(screen.getByPlaceholderText('https://gateway.example/v1'), { target: { value: 'https://gateway.example.test/v1' } });
    const typed = await screen.findByRole('textbox', { name: 'Model' }, { timeout: 3000 });
    expect(await screen.findByText('This server did not list its models. Type the model ID.')).toBeVisible();
    fireEvent.change(typed, { target: { value: 'my-model' } });
    fireEvent.click(screen.getByRole('button', { name: 'Save provider' }));
    await waitFor(async () => {
      const list = await mailCommand('provider_list', {});
      expect(list.selected).toBe('custom');
      expect(list.profiles.find((item) => item.kind === 'custom')?.model).toBe('my-model');
    });
  });
});
