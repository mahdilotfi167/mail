import { useEffect, useState } from 'react';

/** Width of the icon rail at the window's start edge. */
export const RAIL_WIDTH = 56;
/** Below this the assistant's header and input no longer fit. */
export const AGENT_MIN_WIDTH = 340;
/** Width to reserve for the reader when sizing its neighbours. */
export const READER_MIN_WIDTH = 360;
export const LIST_MIN_WIDTH = 300;
export const LIST_DEFAULT_WIDTH = 380;
export const LIST_MAX_WIDTH = 560;
/** When the assistant floats over the mail, a strip of mail stays visible. */
export const OVERLAY_GUTTER = 64;
/** A sanity bound on a stored width, not a layout limit. */
export const AGENT_STORED_MAX_WIDTH = 10_000;

const SPLITTER = 1;

/** Cap the displayed list, not the saved preference; overlays take no layout space. */
export function messageListMax(viewport: number, sidebar: number, dockedAgent: boolean): number {
  const room = viewport - RAIL_WIDTH - (sidebar ? sidebar + SPLITTER : 0)
    - (dockedAgent ? AGENT_MIN_WIDTH + SPLITTER : 0) - SPLITTER - READER_MIN_WIDTH;
  return Math.max(LIST_MIN_WIDTH, Math.min(LIST_MAX_WIDTH, Math.floor(room)));
}

export interface PanelLayout {
  /** The window's inner width. */
  viewport: number;
  /** Width of the folder sidebar while it takes space beside the mail; otherwise 0. */
  sidebar: number;
  /** Width of the message list while it sits beside the reader; otherwise 0. */
  list: number;
  /** The assistant floats over the mail instead of sitting beside the reader. */
  overlay: boolean;
}

/**
 * The widest the assistant can be without crushing the reader.
 *
 * Beside the reader it gets whatever the sidebar, list and a minimum reader
 * leave over, so collapsing the sidebar or hiding the list gives it more room.
 * Floating over the mail it may cover nearly the whole workspace. It is never
 * narrower than its own minimum.
 */
export function agentPanelMax({ viewport, sidebar, list, overlay }: PanelLayout): number {
  const workspace = viewport - RAIL_WIDTH;
  const room = overlay
    ? workspace - OVERLAY_GUTTER
    : workspace - (sidebar ? sidebar + SPLITTER : 0) - (list ? list + SPLITTER : 0) - READER_MIN_WIDTH - SPLITTER;
  return Math.max(AGENT_MIN_WIDTH, Math.floor(room));
}

/**
 * The width to draw. The saved width is never rewritten here, so a window that
 * shrinks and grows again gives the panel back the width the user chose.
 */
export function clampAgentWidth(width: number, max: number): number {
  return Math.min(max, Math.max(AGENT_MIN_WIDTH, width));
}

export function useViewportWidth(): number {
  const [width, setWidth] = useState(() => (typeof window === 'undefined' ? 1440 : window.innerWidth));
  useEffect(() => {
    const update = () => setWidth(window.innerWidth);
    window.addEventListener('resize', update);
    update();
    return () => window.removeEventListener('resize', update);
  }, []);
  return width;
}
