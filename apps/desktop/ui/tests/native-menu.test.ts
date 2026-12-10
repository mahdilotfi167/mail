import { afterEach, describe, expect, it } from 'vitest';
import { installNativeMenuGuard, shouldAllowNativeMenu } from '@/lib/native-menu';

afterEach(() => {
  document.body.innerHTML = '';
});

function fire(element: Element): MouseEvent {
  const event = new MouseEvent('contextmenu', { bubbles: true, cancelable: true, composed: true });
  element.dispatchEvent(event);
  return event;
}

describe('native webview menu', () => {
  it('is blocked on ordinary app surfaces', () => {
    document.body.innerHTML = '<div id="x">Inbox</div>';
    const off = installNativeMenuGuard();
    expect(fire(document.getElementById('x')!).defaultPrevented).toBe(true);
    off();
  });

  it('stays available in text fields so paste works', () => {
    document.body.innerHTML = '<input id="a"><textarea id="b"></textarea><div id="c" contenteditable="true">x</div>';
    const off = installNativeMenuGuard();
    for (const id of ['a', 'b', 'c']) expect(fire(document.getElementById(id)!).defaultPrevented).toBe(false);
    off();
  });

  it('stays available on selected text so copy works', () => {
    document.body.innerHTML = '<p id="p">Selected words</p>';
    const range = document.createRange();
    range.selectNodeContents(document.getElementById('p')!);
    const selection = window.getSelection()!;
    selection.removeAllRanges();
    selection.addRange(range);
    const off = installNativeMenuGuard();
    expect(fire(document.getElementById('p')!).defaultPrevented).toBe(false);
    selection.removeAllRanges();
    off();
  });

  it('leaves menus that components already handled alone', () => {
    document.body.innerHTML = '<div id="x">row</div>';
    document.getElementById('x')!.addEventListener('contextmenu', (event) => event.preventDefault());
    const off = installNativeMenuGuard();
    expect(fire(document.getElementById('x')!).defaultPrevented).toBe(true);
    off();
  });

  it('looks through shadow roots to the real target', () => {
    const host = document.createElement('div');
    document.body.appendChild(host);
    const root = host.attachShadow({ mode: 'open' });
    root.innerHTML = '<input id="field">';
    const field = root.getElementById('field')!;
    expect(shouldAllowNativeMenu({ composedPath: () => [field, root, host], target: host } as unknown as MouseEvent, '')).toBe(true);
    expect(shouldAllowNativeMenu({ composedPath: () => [host], target: host } as unknown as MouseEvent, '')).toBe(false);
  });
});
