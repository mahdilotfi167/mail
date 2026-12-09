/** Move focus through a list of role="option" elements inside a container. */
import type { KeyboardEvent } from 'react';

export function focusAdjacentOption(
  container: HTMLElement | null,
  direction: 1 | -1,
): boolean {
  if (!container) return false;
  const options = Array.from(
    container.querySelectorAll<HTMLElement>('[role="option"]'),
  ).filter((element) => !element.hasAttribute('disabled'));
  if (options.length === 0) return false;

  const index = options.indexOf(document.activeElement as HTMLElement);
  const next =
    index === -1
      ? direction === 1
        ? 0
        : options.length - 1
      : (index + direction + options.length) % options.length;
  options[next]?.focus();
  return true;
}

export function optionKeyHandler(
  event: KeyboardEvent,
  container: HTMLElement | null,
  close: () => void,
): void {
  if (event.key === 'ArrowDown') {
    event.preventDefault();
    focusAdjacentOption(container, 1);
  } else if (event.key === 'ArrowUp') {
    event.preventDefault();
    focusAdjacentOption(container, -1);
  } else if (event.key === 'Escape') {
    event.preventDefault();
    close();
  }
}
