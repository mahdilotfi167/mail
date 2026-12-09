import '@testing-library/jest-dom/vitest';
import { cleanup } from '@testing-library/react';
import { afterEach, vi } from 'vitest';

class ResizeObserverMock {
  observe() {}
  unobserve() {}
  disconnect() {}
}
class IntersectionObserverMock {
  observe() {}
  unobserve() {}
  disconnect() {}
  takeRecords() { return []; }
}

Object.defineProperty(window, 'matchMedia', {
  writable: true,
  value: (query: string) => ({
    matches: false,
    media: query,
    onchange: null,
    addEventListener: () => {},
    removeEventListener: () => {},
    addListener: () => {},
    removeListener: () => {},
    dispatchEvent: () => false,
  }),
});
Object.defineProperty(window, 'ResizeObserver', { writable: true, value: ResizeObserverMock });
Object.defineProperty(window, 'IntersectionObserver', { writable: true, value: IntersectionObserverMock });
Object.defineProperty(Element.prototype, 'scrollTo', { writable: true, value: () => {} });
Object.defineProperty(Element.prototype, 'getBoundingClientRect', {
  configurable: true,
  writable: true,
  value() {
    return { x: 0, y: 0, top: 0, left: 0, right: 900, bottom: 800, width: 900, height: 800, toJSON: () => ({}) };
  },
});
Object.defineProperty(HTMLElement.prototype, 'scrollIntoView', { writable: true, value: () => {} });
Object.defineProperty(navigator, 'clipboard', { configurable: true, writable: true, value: { writeText: vi.fn().mockResolvedValue(undefined) } });
window.open = vi.fn(() => null) as unknown as typeof window.open;

afterEach(() => {
  cleanup();
  localStorage.clear();
  sessionStorage.clear();
});
