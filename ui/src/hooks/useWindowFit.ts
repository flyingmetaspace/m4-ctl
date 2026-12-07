// Resizes the native window to the page so no tab leaves a dead area below
// its last card and no card is cut by the window edge.
import * as React from "react";
import {
  currentMonitor,
  getCurrentWindow,
  LogicalSize,
  PhysicalPosition,
  primaryMonitor,
} from "@tauri-apps/api/window";

/**
 * Extra pixels of window height. The scroll container ends exactly where the
 * last card ends, so a fractional layout height lets the browser clip the
 * card's bottom border and rounded corner by a pixel or two. The margin keeps
 * them inside the scrollport; it reads as part of the shell's bottom padding.
 */
const SLACK = 3;
/** How many times one resize may be corrected (some platforms cut the frame). */
const MAX_PASSES = 4;

/**
 * Height the page needs: everything above the pane, the active pane itself,
 * anything after the tab area and the shell's bottom padding, measured from
 * the shell's top edge. The pane is content-sized, so the value does not
 * depend on the current window height and cannot feed back into the next
 * measurement.
 */
function naturalHeight(shell: HTMLElement, scroller: HTMLElement): number {
  const pane =
    scroller.querySelector<HTMLElement>('[data-state="active"]') ??
    (scroller.firstElementChild as HTMLElement | null);
  const padBottom = parseFloat(getComputedStyle(shell).paddingBottom) || 0;
  const shellTop = shell.getBoundingClientRect().top;
  const paneTop = scroller.getBoundingClientRect().top - shellTop;
  // The pane's rect height ignores the entrance translate and is fractional,
  // unlike `offsetHeight`, so fractional stack-ups are not rounded away.
  const paneHeight = pane ? pane.getBoundingClientRect().height : 0;

  // Siblings after the tab area (e.g. the bridge warning) sit below the pane,
  // so they are part of the height even though they are not in the scroller.
  let extra = 0;
  let after = false;
  for (const child of Array.from(shell.children)) {
    if (after) extra += child.getBoundingClientRect().height;
    if (child.contains(scroller)) after = true;
  }

  return Math.ceil(paneTop + paneHeight + extra + padBottom);
}

/** Two frames and a tick, so a native resize is visible to `innerSize()`. */
const settle = () =>
  new Promise<void>((resolve) => {
    let done = false;
    const finish = () => {
      if (done) return;
      done = true;
      resolve();
    };
    // `requestAnimationFrame` pauses when the window is hidden, so keep a timer.
    requestAnimationFrame(() => requestAnimationFrame(finish));
    setTimeout(finish, 120);
  });

async function resize(
  shell: HTMLElement,
  natural: number,
  offsetRef: React.MutableRefObject<number>,
): Promise<void> {
  const appWindow = getCurrentWindow();
  const monitor =
    (await currentMonitor().catch(() => null)) ?? (await primaryMonitor().catch(() => null));
  const scale = monitor?.scaleFactor ?? (await appWindow.scaleFactor());
  const innerSize = await appWindow.innerSize();
  const width = innerSize.toLogical(scale).width;

  // The title bar is added on top of the page; the work area already excludes
  // the taskbar or Dock.
  const chrome = (await appWindow.outerSize()).height - innerSize.height;

  let limit = Number.POSITIVE_INFINITY;
  if (monitor) {
    limit = Math.floor((monitor.workArea.size.height - chrome) / scale);
  }
  const want = Math.min(natural + SLACK, Math.max(limit, 1));

  // Some platforms take `setSize` as the outer size and hand back a smaller
  // client height (macOS subtracts the title bar), so remember the measured
  // difference and aim the request past it. Learning it once keeps a tab
  // change to a single resize instead of an intermediate wrong size.
  let offset = offsetRef.current;
  let inner = innerSize.toLogical(scale).height;
  for (let pass = 0; pass < MAX_PASSES; pass++) {
    if (Math.abs(want - inner) <= 0.5) break;
    const request = want - offset;
    await appWindow.setSize(new LogicalSize(width, request));
    await settle();
    const next = (await appWindow.innerSize()).toLogical(scale).height;
    offset = next - request;
    offsetRef.current = offset;
    // The platform ignored or clamped the request; another try will not help.
    if (Math.abs(next - inner) < 0.5) break;
    inner = next;
  }

  // The page is taller than the window: either the tab is taller than the
  // screen or the platform clamped the size. Let the pane scroll (with the
  // slim scrollbar from index.css) instead of hiding the bottom of the card.
  shell.toggleAttribute("data-clipped", natural + SLACK > inner);

  if (!monitor) return;
  // A window growing near the bottom edge is pulled up so nothing goes off-screen.
  const { position: area, size: work } = monitor.workArea;
  const position = await appWindow.outerPosition();
  const outer = await appWindow.outerSize();
  const y = Math.max(area.y, Math.min(position.y, area.y + work.height - outer.height));
  if (y !== position.y) {
    await appWindow.setPosition(new PhysicalPosition(position.x, y));
  }
}

/**
 * Keeps the window exactly as tall as the page. `shell` and `scroller` must be
 * positioned (see `.app-shell`): the scroller is the only flexible part of the
 * page, so the height its content wants is all that is needed.
 *
 * `deps` names what swaps the content, typically the active tab: the effect
 * re-runs so the new pane is watched too.
 */
export function useWindowFit(
  shellRef: React.RefObject<HTMLElement | null>,
  scrollerRef: React.RefObject<HTMLElement | null>,
  deps: React.DependencyList,
) {
  const queue = React.useRef(Promise.resolve());
  const offset = React.useRef(0);

  React.useLayoutEffect(() => {
    const shell = shellRef.current;
    const scroller = scrollerRef.current;
    if (!shell || !scroller) return;

    // A new tab opens at its top even if the previous pane was scrolled down.
    scroller.scrollTop = 0;

    // One resize at a time: each run reads the window the previous one left.
    const fit = () => {
      const natural = naturalHeight(shell, scroller);
      queue.current = queue.current
        .then(() => resize(shell, natural, offset))
        .catch(() => {
          // Not inside Tauri: keep a viewport-sized page that scrolls inside.
          shell.setAttribute("data-clipped", "");
        });
    };

    // Coalesce bursts (log lines, layout reports) into one fit per frame.
    let frame = 0;
    const schedule = () => {
      if (frame) return;
      frame = requestAnimationFrame(() => {
        frame = 0;
        fit();
      });
    };

    // Content can grow after the first fit (devices, log, locale, fonts) and
    // the window can be resized from the outside (OS clamping, docking).
    const observer = new ResizeObserver(schedule);
    observer.observe(shell);
    for (const pane of Array.from(scroller.children)) observer.observe(pane);
    const mutations = new MutationObserver(schedule);
    mutations.observe(shell, { childList: true, subtree: true, characterData: true });
    window.addEventListener("resize", schedule);
    void document.fonts?.ready.then(schedule);

    fit();
    return () => {
      if (frame) cancelAnimationFrame(frame);
      observer.disconnect();
      mutations.disconnect();
      window.removeEventListener("resize", schedule);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, deps);
}
