import { type ReactNode, useEffect, useRef, useState } from "react";

/**
 * Wrapper of a data table that may scroll sideways on narrow screens (1.4.10 allows it for
 * two-dimensional content). While it scrolls it is a named, focusable region, so keyboard
 * users can scroll it with the arrow keys (2.1.1; axe `scrollable-region-focusable`). When
 * it fits, it adds no tab stop.
 */
export function TableWrap({ label, children }: { label: string; children: ReactNode }) {
  const ref = useRef<HTMLDivElement>(null);
  const [scrolls, setScrolls] = useState(false);
  useEffect(() => {
    const el = ref.current;
    if (el === null) return;
    const measure = () =>
      setScrolls(el.scrollWidth > el.clientWidth + 1 || el.scrollHeight > el.clientHeight + 1);
    measure();
    if (typeof ResizeObserver === "undefined") return;
    const ro = new ResizeObserver(measure);
    ro.observe(el);
    const table = el.firstElementChild;
    if (table !== null) ro.observe(table);
    return () => ro.disconnect();
  }, []);
  // Only while it scrolls is the wrapper a named region with a tab stop.
  const region = scrolls ? { role: "region", "aria-label": label, tabIndex: 0 } : {};
  return (
    <div ref={ref} className="lp-table-wrap" {...region}>
      {children}
    </div>
  );
}
