/** The editors answer only when they paint, and a covered window or a sleeping
    display stops painting and slows every timer to one a second. While the
    window is hidden a worker's clock takes over, so a long edit carries on. */
type Job = { due: number; run: () => void };
const pages = new Map<Window, () => void>();
let clock: Worker | undefined;

function watch() {
  if (document.hidden && !clock) {
    clock = new Worker(new URL("./tick.ts", import.meta.url), { type: "module" });
    clock.onmessage = () => pages.forEach((turn) => turn());
  } else if (!document.hidden) {
    clock?.terminate();
    clock = undefined;
  }
}

/** Returns a function that lets go of the page. */
export function keepAwake(page: Window) {
  if (pages.has(page)) return () => {};
  const waiting = new Map<number, Job>();
  const paint = page.requestAnimationFrame.bind(page);
  const cancelPaint = page.cancelAnimationFrame.bind(page);
  const later = page.setTimeout.bind(page) as (run: () => void, ms?: number) => number;
  const cancelLater = page.clearTimeout.bind(page);
  // Frames and timers number their own calls, so frames get the negatives.
  const once = (id: number, run: () => void) => {
    if (waiting.delete(id)) run();
  };
  page.requestAnimationFrame = (draw) => {
    const id = paint((now) => once(-id, () => draw(now)));
    waiting.set(-id, {
      due: performance.now() + 15,
      run: () => {
        cancelPaint(id);
        once(-id, () => draw(page.performance.now()));
      },
    });
    return id;
  };
  page.cancelAnimationFrame = (id) => {
    waiting.delete(-id);
    cancelPaint(id);
  };
  page.setTimeout = ((task: TimerHandler, ms = 0, ...args: unknown[]) => {
    const work = () => typeof task === "function" && task(...args);
    const id = later(() => once(id, work), ms);
    waiting.set(id, {
      due: performance.now() + ms,
      run: () => {
        cancelLater(id);
        once(id, work);
      },
    });
    return id;
  }) as typeof page.setTimeout;
  page.clearTimeout = (id) => {
    if (id !== undefined) waiting.delete(Number(id));
    cancelLater(id);
  };
  const turn = () => {
    const now = performance.now();
    // Work added during this turn waits for the next one.
    for (const job of [...waiting.values()]) if (job.due <= now) job.run();
  };
  pages.set(page, turn);
  document.addEventListener("visibilitychange", watch);
  watch();
  return () => void pages.delete(page);
}
