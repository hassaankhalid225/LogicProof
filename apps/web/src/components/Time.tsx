import { useCallback } from "react";
import { type TimeDisplay, usePrefs } from "../prefs";

const pad = (n: number) => String(n).padStart(2, "0");

/**
 * A server time (RFC 3339) as the user chose to read it (ADR-0049): "utc" gives
 * `2026-12-16 09:55:00 UTC` (built from the UTC fields, the same in every browser), "local"
 * gives the browser's time zone in the UI language. A value that does not parse is shown as
 * it came. The ISO value itself is always in the `title` and `dateTime` attributes.
 */
export function formatTime(iso: string, mode: TimeDisplay, locale: string): string {
  const d = new Date(iso);
  if (Number.isNaN(d.getTime()) || !/\d{4}-\d{2}-\d{2}T/.test(iso)) return iso;
  if (mode === "utc") {
    return `${d.getUTCFullYear()}-${pad(d.getUTCMonth() + 1)}-${pad(d.getUTCDate())} ${pad(
      d.getUTCHours(),
    )}:${pad(d.getUTCMinutes())}:${pad(d.getUTCSeconds())} UTC`;
  }
  try {
    return new Intl.DateTimeFormat(locale, {
      year: "numeric",
      month: "short",
      day: "2-digit",
      hour: "2-digit",
      minute: "2-digit",
      second: "2-digit",
      timeZoneName: "short",
    }).format(d);
  } catch {
    return iso;
  }
}

/** `fmt(iso)` for messages that take a time argument. */
export function useFormatTime(): (iso: string) => string {
  const { prefs, locale } = usePrefs();
  return useCallback((iso: string) => formatTime(iso, prefs.time, locale), [prefs.time, locale]);
}

/** A `<time>` element in the chosen display; the ISO value is in `title` and `dateTime`. */
export function Time({ value }: { value: string }) {
  const fmt = useFormatTime();
  return (
    <time dateTime={value} title={value}>
      {fmt(value)}
    </time>
  );
}
