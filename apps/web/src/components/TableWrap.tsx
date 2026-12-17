import { type ReactNode, useEffect, useId, useRef, useState } from "react";

/**
 * Header heights of the tables on screen whose header row sticks to the page (ADR-0052 A-24).
 * The tallest one becomes `--lp-sticky-head` on `<html>`, which the style sheet uses as
 * `scroll-padding-top`: a control that receives focus is scrolled below the sticky header
 * row, never under it (WCAG 2.4.11 focus not obscured).
 */
const heads = new Map<string, number>();
function publish(): void {
  const max = Math.max(0, ...heads.values());
  const root = document.documentElement;
  if (max > 0) root.style.setProperty("--lp-sticky-head", `${Math.ceil(max) + 8}px`);
  else root.style.removeProperty("--lp-sticky-head");
}

/**
 * Wrapper of a data table that may scroll sideways on narrow screens (1.4.10 allows it for
 * two-dimensional content). While it scrolls it is a named, focusable region, so keyboard
 * users can scroll it with the arrow keys (2.1.1; axe `scrollable-region-focusable`). When
 * it fits, it adds no tab stop, does not clip (`data-scrolls="false"`), and on wide screens
 * its header row stays visible at the top of the window while the table is read
 * (ADR-0052 A-24; the top bar of the app is not sticky, so nothing else covers it).
 */
export function TableWrap({ label, children }: { label: string; children: ReactNode }) {
  const ref = useRef<HTMLDivElement>(null);
  const id = useId();
  const [scrolls, setScrolls] = useState(false);
  // biome-ignore lint/correctness/useExhaustiveDependencies: `scrolls` re-runs the measurement
  useEffect(() => {
    const el = ref.current;
    if (el === null) return;
    const measure = () => {
      setScrolls(el.scrollWidth > el.clientWidth + 1 || el.scrollHeight > el.clientHeight + 1);
      const head = el.querySelector("thead");
      const sticky = head !== null && getComputedStyle(head.querySelector("th") ?? head).position;
      if (head !== null && sticky === "sticky") heads.set(id, head.getBoundingClientRect().height);
      else heads.delete(id);
      publish();
    };
    measure();
    if (typeof ResizeObserver === "undefined") {
      return () => {
        heads.delete(id);
        publish();
      };
    }
    const ro = new ResizeObserver(measure);
    ro.observe(el);
    const table = el.firstElementChild;
    if (table !== null) ro.observe(table);
    const head = el.querySelector("thead");
    if (head !== null) ro.observe(head);
    return () => {
      ro.disconnect();
      heads.delete(id);
      publish();
    };
    // Re-measured when the wrapper starts or stops scrolling: the header sticks only when not.
  }, [id, scrolls]);
  // Only while it scrolls is the wrapper a named region with a tab stop.
  const region = scrolls ? { role: "region", "aria-label": label, tabIndex: 0 } : {};
  return (
    <div ref={ref} className="lp-table-wrap" data-scrolls={scrolls} {...region}>
      {children}
    </div>
  );
}
