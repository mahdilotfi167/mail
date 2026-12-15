import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { waitFor } from '@testing-library/react';
import { renderApp } from './render';
import { resetMockRuntime } from '@/api/mock';

/**
 * jsdom has no layout, so the virtualizer sees a zero-size scroll pane and the
 * list falls back to a plain, unpositioned render. Give every element a size
 * (the same numbers the virtualizer reads in a real window) so the virtualized
 * branch, which is the one the app uses, is what gets tested.
 */
const original = {
  offsetHeight: Object.getOwnPropertyDescriptor(HTMLElement.prototype, 'offsetHeight'),
  offsetWidth: Object.getOwnPropertyDescriptor(HTMLElement.prototype, 'offsetWidth'),
};

describe('message list date headers (virtualized)', () => {
  beforeEach(() => {
    Object.defineProperty(HTMLElement.prototype, 'offsetHeight', { configurable: true, get: () => 600 });
    Object.defineProperty(HTMLElement.prototype, 'offsetWidth', { configurable: true, get: () => 420 });
  });
  afterEach(() => {
    for (const [key, descriptor] of Object.entries(original)) {
      if (descriptor) Object.defineProperty(HTMLElement.prototype, key, descriptor);
      else delete (HTMLElement.prototype as unknown as Record<string, unknown>)[key];
    }
  });

  it('renders the date header that is at the top as sticky, in normal flow', async () => {
    resetMockRuntime();
    const { container } = renderApp('#/mail/f-inbox');
    await waitFor(() => expect(container.querySelector('[data-index]')).toBeTruthy(), { timeout: 20000 });

    const pinned = container.querySelectorAll<HTMLElement>('[data-sticky-header]');
    expect(pinned).toHaveLength(1);
    const style = pinned[0]!.style;
    // A sticky element must be in normal flow. An absolutely positioned wrapper
    // moved by a transform (how every other row is placed) cannot pin: that was
    // the S3 defect, the header scrolled away with its rows.
    expect(style.position).toBe('sticky');
    expect(style.top).toBe('0px');
    expect(style.transform).toBe('');
    expect(pinned[0]!.textContent).toMatch(/\S/);

    // Message rows are still placed by the virtualizer.
    const wrapper = container.querySelector<HTMLElement>('[data-message-id]')!.closest<HTMLElement>('[data-index]')!;
    expect(wrapper.style.position).toBe('absolute');
    expect(wrapper.style.transform).toMatch(/translateY/);
  });
});
