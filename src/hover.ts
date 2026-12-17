import { panelCursor } from "./api";

const OVER_MS = 50;
const AWAY_MS = 120;

/**
 * Hover effects for the floating panel. It never takes focus from the game, so
 * the webview gets no hover events; ask where the cursor is and mark the button
 * under it with `data-hover`, which the styles treat like `:hover`.
 * Returns a function that stops it.
 */
export function trackHover(): () => void {
  let hovered: Element | null = null;
  let timer = 0;
  let stopped = false;

  const mark = (el: Element | null) => {
    if (el === hovered) return;
    hovered?.removeAttribute("data-hover");
    el?.setAttribute("data-hover", "");
    hovered = el;
  };

  const tick = async () => {
    const at = await panelCursor().catch(() => null);
    if (stopped) return;
    mark(at && (document.elementFromPoint(at[0], at[1])?.closest("button:not(:disabled)") ?? null));
    timer = window.setTimeout(() => void tick(), at ? OVER_MS : AWAY_MS);
  };
  void tick();

  return () => {
    stopped = true;
    window.clearTimeout(timer);
    mark(null);
  };
}
