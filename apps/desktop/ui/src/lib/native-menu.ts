/**
 * The webview's own right-click menu (Back, Reload, Inspect Element, ...) has
 * no place in the app. It is allowed only where it does real work: text fields
 * and selected text, so copy, paste and spell-check keep working. Components
 * that show their own menu call `preventDefault()` themselves.
 */
export function shouldAllowNativeMenu(event: Pick<MouseEvent, 'composedPath' | 'target'>, selection: string): boolean {
  const path = typeof event.composedPath === 'function' ? event.composedPath() : [];
  const origin = (path[0] ?? event.target) as Element | null;
  if (origin && typeof (origin as Element).closest === 'function') {
    if ((origin as Element).closest('input, textarea, [contenteditable=""], [contenteditable="true"]')) return true;
  }
  return selection.trim().length > 0;
}

export function installNativeMenuGuard(target: Document = document): () => void {
  const handler = (event: MouseEvent) => {
    if (event.defaultPrevented) return;
    const selection = target.defaultView?.getSelection()?.toString() ?? '';
    if (!shouldAllowNativeMenu(event, selection)) event.preventDefault();
  };
  target.addEventListener('contextmenu', handler);
  return () => target.removeEventListener('contextmenu', handler);
}
