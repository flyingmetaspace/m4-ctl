// Resizes the native window to the page so no tab leaves a dead area below
// its last card.
import * as React from "react";
import {
  currentMonitor,
  getCurrentWindow,
  LogicalSize,
  PhysicalPosition,
  primaryMonitor,
} from "@tauri-apps/api/window";

/** Height differences below this are pixel rounding, not a real gap. */
const TOLERANCE = 1;

/**
 * Height of the pane content measured from the scroller's top edge. `offsetTop`
 * and the rect height ignore the enter animation's transform, so the value is
 * stable while a tab slides in.
 */
function contentHeight(scroller: HTMLElement): number {
  let bottom = 0;
  for (const child of Array.from(scroller.children)) {
    const element = child as HTMLElement;
    bottom = Math.max(bottom, element.offsetTop + element.getBoundingClientRect().height);
  }
  return bottom;
}

async function resize(shell: HTMLElement, natural: number): Promise<void> {
  const appWindow = getCurrentWindow();
  const monitor =
    (await currentMonitor().catch(() => null)) ?? (await primaryMonitor().catch(() => null));
  const inner = await appWindow.innerSize();
  const scale = monitor?.scaleFactor ?? (await appWindow.scaleFactor());
  const logical = inner.toLogical(scale);

  // The title bar is added on top of the page; the work area already excludes
  // the taskbar.
  const chrome = (await appWindow.outerSize()).height - inner.height;

  let target = natural;
  if (monitor) {
    const limit = Math.floor((monitor.workArea.size.height - chrome) / scale);
    target = Math.min(natural, Math.max(limit, 1));
  }
  // A tab taller than the screen keeps a viewport-sized page and scrolls inside.
  shell.toggleAttribute("data-clipped", target < natural);

  if (Math.abs(logical.height - target) > TOLERANCE) {
    await appWindow.setSize(new LogicalSize(logical.width, target));
  }

  if (monitor) {
    // A window growing near the bottom edge is pulled up so nothing goes off-screen.
    const { position: area, size: work } = monitor.workArea;
    const position = await appWindow.outerPosition();
    const height = Math.round(target * scale) + chrome;
    const y = Math.max(area.y, Math.min(position.y, area.y + work.height - height));
    if (y !== position.y) {
      await appWindow.setPosition(new PhysicalPosition(position.x, y));
    }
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

  React.useLayoutEffect(() => {
    const shell = shellRef.current;
    const scroller = scrollerRef.current;
    if (!shell || !scroller) return;

    // One resize at a time: each run reads the window the previous one left.
    const fit = () => {
      watch();
      const natural = Math.ceil(
        shell.clientHeight - scroller.clientHeight + contentHeight(scroller),
      );
      queue.current = queue.current
        .then(() => resize(shell, natural))
        .catch(() => {
          // Not inside Tauri: keep a viewport-sized page that scrolls inside.
          shell.setAttribute("data-clipped", "");
        });
    };

    // Observing an element reports its size once, so each is observed only the
    // first time it is seen; otherwise every report would ask for another one.
    const watched = new WeakSet<Element>();
    const observer = new ResizeObserver(fit);
    const watch = () => {
      for (const element of [shell, scroller, ...shell.children, ...scroller.children]) {
        if (element.isConnected && !watched.has(element)) {
          watched.add(element);
          observer.observe(element);
        }
      }
    };

    fit();
    return () => observer.disconnect();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, deps);
}
