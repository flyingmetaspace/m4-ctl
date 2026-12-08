// Resizes the native window to the page so no tab leaves a dead area below
// its last card and no card is cut by the window edge.
import * as React from "react";
import {
  currentMonitor,
  getCurrentWindow,
  LogicalSize,
  PhysicalPosition,
  primaryMonitor,
  type Monitor,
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
 * Below this a width is a bad measurement (a minimized window reports 0×0), not
 * a real window. The app is 440 px wide and not user-resizable.
 */
const MIN_WIDTH = 200;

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

/**
 * Height of the display's work area (the screen without its menu bar, Dock or
 * taskbar) in CSS pixels. The caller subtracts the native title bar from it.
 *
 * `monitor` is the host's answer only when it is trustworthy: macOS reports no
 * screen until AppKit assigns one (`window().screen()` is `nil`), and then the
 * work area silently degrades to the whole display measured with a scale factor
 * of 1. That turned the cap into the full display and let the window grow past
 * the bottom of the screen, so such an answer is rejected by the caller and the
 * page's own screen is used instead. Whichever source answers, the smaller one
 * wins: overrunning the screen is the failure being fixed, while erring small
 * only makes a tall tab scroll.
 */
function workAreaHeight(monitor: Monitor | null): number {
  const availHeight = window.screen?.availHeight;
  const fromPage =
    typeof availHeight === "number" && availHeight > 0 ? availHeight : Number.POSITIVE_INFINITY;
  const fromHost = monitor
    ? monitor.workArea.size.height / monitor.scaleFactor
    : Number.POSITIVE_INFINITY;
  return Math.min(fromHost, fromPage);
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
  widthRef: React.MutableRefObject<number>,
): Promise<void> {
  const appWindow = getCurrentWindow();
  // A minimized window has no client area: reading its size and resizing from
  // that answer collapsed the window to a sliver. Leave it alone until it is
  // back on screen.
  if (await appWindow.isMinimized().catch(() => false)) return;
  const monitor =
    (await currentMonitor().catch(() => null)) ?? (await primaryMonitor().catch(() => null));
  // Physical sizes must be divided by the CSS pixel ratio, and the page's own
  // ratio is the one that matches `window.innerHeight`. The monitor reports its
  // own scale factor, but that is exactly what macOS gets wrong when it cannot
  // resolve the window's screen (it falls back to 1 while the display is 2x),
  // which would make the title-bar height below absurdly large.
  const scale =
    window.devicePixelRatio || monitor?.scaleFactor || (await appWindow.scaleFactor());
  // A monitor that describes the whole display in 1x units cannot be used for
  // either the size cap or the position clamp; see `workAreaHeight`.
  const hostMonitor =
    monitor && Math.abs(monitor.scaleFactor - scale) < 0.01 ? monitor : null;
  const innerSize = await appWindow.innerSize();
  // The width must survive every resize. `setSize(LogicalSize)` converts back
  // with the window's own scale factor, so divide the physical width by that
  // same factor. Using the page's ratio (which can lag behind a monitor change)
  // or re-measuring after each fit let the two disagree and changed the width on
  // every callback — the feedback loop that collapsed the window to a sliver.
  const measuredWidth = innerSize.toLogical(await appWindow.scaleFactor()).width;
  if (Number.isFinite(measuredWidth) && measuredWidth >= MIN_WIDTH) {
    widthRef.current = measuredWidth;
  }
  const width = widthRef.current;
  // No trustworthy width yet: keep the configured size rather than guess.
  if (width < MIN_WIDTH) return;

  // `window.innerHeight` is the height the page really gets. `innerSize()` can
  // report the requested or outer size before macOS applies it, so correcting
  // against it leaves the window a title bar short.
  let page = window.innerHeight;
  // The title bar is added on top of the page; the work area already excludes
  // the taskbar or Dock.
  const chrome = Math.max(0, (await appWindow.outerSize()).toLogical(scale).height - page);

  // Never ask for more than the screen can show: a tab taller than the display
  // is capped here and scrolls inside the pane instead of running off-screen.
  const limit = Math.max(workAreaHeight(hostMonitor) - chrome, 1);
  const want = Math.min(natural + SLACK, limit);

  // Some platforms take `setSize` as the outer size and hand back a smaller
  // page (macOS subtracts the title bar), so remember the measured difference
  // and aim the request past it. Learning it once keeps a tab change to a
  // single resize instead of an intermediate wrong size.
  let offset = offsetRef.current;
  for (let pass = 0; pass < MAX_PASSES; pass++) {
    if (Math.abs(want - page) <= 0.5) break;
    const request = want - offset;
    await appWindow.setSize(new LogicalSize(width, request));
    await settle();
    const next = window.innerHeight;
    const measured = next - request;
    // Learn the frame offset only when the gap is about a title bar. A bigger
    // gap means the platform clamped the request (a window cannot be taller
    // than the display), and treating that as an offset would make every later
    // request overshoot by the clamped amount.
    if (Math.abs(measured) <= chrome + 2) {
      offset = measured;
      offsetRef.current = offset;
    }
    // The platform ignored or clamped the request; another try will not help.
    if (Math.abs(next - page) < 0.5) break;
    page = next;
  }

  // The page is taller than the window: either the tab is taller than the
  // screen or the platform clamped the size. Let the pane scroll (with the
  // slim scrollbar from index.css) instead of hiding the bottom of the card.
  shell.toggleAttribute("data-clipped", natural + SLACK > page);

  // A window growing near the bottom edge is pulled up so nothing goes
  // off-screen. The host's work area is exact; the page's own screen metrics
  // stand in when the host could not name one (see `workAreaHeight`).
  const outer = await appWindow.outerSize();
  const position = await appWindow.outerPosition();

  let areaTop: number;
  let areaBottom: number;
  if (hostMonitor) {
    const { position: area, size: work } = hostMonitor.workArea;
    areaTop = area.y;
    areaBottom = area.y + work.height;
  } else {
    // `availHeight` is in CSS pixels while `position` is physical; only the
    // primary display's origin is known, so a window whose origin is outside
    // it is left to the window manager.
    const screenHeight = window.screen.height * scale;
    if (position.y < 0 || position.y >= screenHeight) return;
    areaTop = 0;
    areaBottom = window.screen.availHeight * scale;
  }

  const y = Math.max(areaTop, Math.min(position.y, areaBottom - outer.height));
  if (Math.abs(y - position.y) >= 0.5) {
    await appWindow.setPosition(new PhysicalPosition(position.x, Math.round(y)));
  }
}

/**
 * Sizes the window once, to the page it opens on. `shell` and `scroller` must
 * be positioned (see `.app-shell`): the scroller is the only flexible part of
 * the page, so the height its content wants is all that is needed.
 *
 * Later tab switches never resize the window: a taller tab scrolls inside the
 * pane, a shorter one simply leaves the shell at viewport height. Re-fitting on
 * every switch made the app jump between heights (and on macOS animated the
 * window frame), which is exactly what this avoids.
 *
 * `deps` names what swaps the content, typically the active tab.
 */
export function useWindowFit(
  shellRef: React.RefObject<HTMLElement | null>,
  scrollerRef: React.RefObject<HTMLElement | null>,
  deps: React.DependencyList,
) {
  const queue = React.useRef(Promise.resolve());
  const offset = React.useRef(0);
  // The window width never changes (the app is not user-resizable); remember the
  // first trustworthy measurement so no later fit can alter it.
  const windowWidth = React.useRef(0);
  // The window height is chosen on the first tab and then kept.
  const sized = React.useRef(false);

  React.useLayoutEffect(() => {
    const shell = shellRef.current;
    const scroller = scrollerRef.current;
    if (!shell || !scroller) return;

    // A new tab opens at its top even if the previous pane was scrolled down.
    scroller.scrollTop = 0;

    // The overflow flag follows the content for the life of the app: the log
    // grows, a card appears, the locale changes. Without it the shell would
    // grow past the fixed window and the pane could not scroll.
    const updateClip = () => {
      const natural = naturalHeight(shell, scroller);
      shell.toggleAttribute("data-clipped", natural + SLACK > window.innerHeight + 0.5);
    };
    updateClip();

    let clipFrame = 0;
    const scheduleClip = () => {
      if (clipFrame) return;
      clipFrame = requestAnimationFrame(() => {
        clipFrame = 0;
        updateClip();
      });
    };
    const clipObserver = new ResizeObserver(scheduleClip);
    clipObserver.observe(scroller);
    for (const pane of Array.from(scroller.children)) clipObserver.observe(pane);
    const clipMutations = new MutationObserver(scheduleClip);
    clipMutations.observe(scroller, { childList: true, subtree: true, characterData: true });
    window.addEventListener("resize", scheduleClip);

    // The window itself is sized once, on the first tab. Later tab switches and
    // content changes never move it; a taller pane scrolls instead.
    let fitFrame = 0;
    let freeze = 0;
    let fitObserver: ResizeObserver | null = null;
    let fitMutations: MutationObserver | null = null;
    let scheduleFit: (() => void) | null = null;

    if (!sized.current) {
      sized.current = true;

      // One resize at a time: each run reads the window the previous one left.
      const fit = () => {
        const natural = naturalHeight(shell, scroller);
        queue.current = queue.current
          .then(() => resize(shell, natural, offset, windowWidth))
          .catch(() => {
            // Not inside Tauri: keep a viewport-sized page that scrolls inside.
            shell.setAttribute("data-clipped", "");
          });
      };

      // Coalesce bursts (log lines, layout reports) into one fit per frame.
      const schedule = () => {
        if (fitFrame) return;
        fitFrame = requestAnimationFrame(() => {
          fitFrame = 0;
          fit();
        });
      };
      scheduleFit = schedule;

      // Content can grow after the first fit (fonts, the first state read) and
      // the window can be resized from the outside (OS clamping, docking).
      // Follow that briefly so the opening tab is measured correctly, then
      // freeze: a late log line or locale change must not move the window.
      fitObserver = new ResizeObserver(schedule);
      fitObserver.observe(shell);
      for (const pane of Array.from(scroller.children)) fitObserver.observe(pane);
      fitMutations = new MutationObserver(schedule);
      fitMutations.observe(shell, { childList: true, subtree: true, characterData: true });
      window.addEventListener("resize", schedule);
      void document.fonts?.ready.then(schedule);
      freeze = window.setTimeout(() => {
        fitObserver?.disconnect();
        fitMutations?.disconnect();
        window.removeEventListener("resize", schedule);
      }, 2000);

      fit();
    }

    return () => {
      if (clipFrame) cancelAnimationFrame(clipFrame);
      clipObserver.disconnect();
      clipMutations.disconnect();
      window.removeEventListener("resize", scheduleClip);
      if (fitFrame) cancelAnimationFrame(fitFrame);
      window.clearTimeout(freeze);
      fitObserver?.disconnect();
      fitMutations?.disconnect();
      if (scheduleFit) window.removeEventListener("resize", scheduleFit);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, deps);
}
