// Unit tests of the ADR-0049 patterns: preferences, time display, local drafts and the
// server's sentence rule, the data table (filter, sort, pages, empty states), the shortcut
// guard (never while typing), the confirmation dialog and the Settings page.
import { LocalizationProvider } from "@fluent/react";
import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { type ReactNode, useState } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { ConfirmProvider, useConfirm } from "./components/ConfirmDialog";
import { type Column, DataTable, filterRows, sortRows } from "./components/DataTable";
import { formatTime } from "./components/Time";
import { ToastProvider } from "./components/Toasts";
import { DRAFT_PREFIX, DraftOwnerContext, draftKey, textStats, useDraft } from "./drafts";
import { createLocalization } from "./i18n";
import { SettingsPage } from "./pages/SettingsPage";
import {
  DEFAULT_PREFS,
  loadPrefs,
  PREFS_KEY,
  type Prefs,
  PrefsContext,
  parsePrefs,
  savePrefs,
} from "./prefs";
import { DEFAULT_KEYS, isShortcutEvent, isTyping, useGlobalShortcuts } from "./shortcuts";

afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

function Providers({
  children,
  prefs = DEFAULT_PREFS,
  onReplace,
}: {
  children: ReactNode;
  prefs?: Prefs;
  onReplace?: (p: Prefs) => void;
}) {
  const [p, setP] = useState<Prefs>(prefs);
  return (
    <PrefsContext.Provider
      value={{
        prefs: p,
        update: (patch) => setP((x) => ({ ...x, ...patch })),
        replace: (n) => {
          onReplace?.(n);
          setP(n);
        },
        persistent: true,
        locale: "en",
      }}
    >
      <LocalizationProvider l10n={createLocalization("en")}>
        <ToastProvider>
          <ConfirmProvider>{children}</ConfirmProvider>
        </ToastProvider>
      </LocalizationProvider>
    </PrefsContext.Provider>
  );
}

// Test components (module level, as React expects).
function Field({ initial = "" }: { initial?: string }) {
  const d = useDraft(["P-1", "CA-1", "F-1"], initial);
  return (
    <>
      <textarea aria-label="text" value={d.value} onChange={(e) => d.set(e.target.value)} />
      {d.restored && <p>restored</p>}
      <button type="button" onClick={d.clear}>
        sent
      </button>
    </>
  );
}

function Harness({ enabled }: { enabled: boolean }) {
  const [n, setN] = useState(0);
  useGlobalShortcuts({ enabled, keys: DEFAULT_KEYS, onHelp: () => setN((x) => x + 1) });
  return (
    <>
      <p>opened {n}</p>
      <input aria-label="field" />
    </>
  );
}

function Ask({ onResult }: { onResult: (ok: boolean) => void }) {
  const confirm = useConfirm();
  return (
    <button
      type="button"
      onClick={async () =>
        onResult(
          await confirm({
            title: "Approve CA-0001?",
            body: ["The server signs the record."],
            confirmLabel: "Approve and sign",
          }),
        )
      }
    >
      Approve
    </button>
  );
}

describe("preferences", () => {
  it("validates stored values and falls back to defaults", () => {
    expect(parsePrefs(null)).toEqual(DEFAULT_PREFS);
    expect(parsePrefs({ theme: "neon", rows: 7, locale: "de", shortcuts: "yes" })).toEqual({
      ...DEFAULT_PREFS,
      locale: "de",
    });
    expect(parsePrefs({ rows: 50, density: "compact", time: "local" })).toMatchObject({
      rows: 50,
      density: "compact",
      time: "local",
    });
  });

  it("saves to and loads from localStorage only", () => {
    expect(loadPrefs()).toEqual(DEFAULT_PREFS);
    expect(savePrefs({ ...DEFAULT_PREFS, theme: "dark" })).toBe(true);
    expect(JSON.parse(localStorage.getItem(PREFS_KEY) ?? "{}").theme).toBe("dark");
    expect(loadPrefs().theme).toBe("dark");
    localStorage.setItem(PREFS_KEY, "{not json");
    expect(loadPrefs()).toEqual(DEFAULT_PREFS);
  });
});

describe("time display", () => {
  it("shows UTC as stored, or local time; unknown text stays as it is", () => {
    expect(formatTime("2026-12-16T09:55:00Z", "utc", "en")).toBe("2026-12-16 09:55:00 UTC");
    expect(formatTime("2026-12-16T09:55:00Z", "local", "en")).toMatch(/2026/);
    expect(formatTime("not a time", "utc", "en")).toBe("not a time");
    expect(formatTime("2026-12-16", "utc", "en")).toBe("2026-12-16");
  });
});

describe("drafts", () => {
  it("counts characters and words as the server does", () => {
    expect(textStats("  ok  ")).toEqual({ chars: 2, words: 1 });
    expect(textStats("Checked - with the engineer")).toEqual({ chars: 27, words: 4 });
    expect(textStats("n/a")).toEqual({ chars: 3, words: 1 });
  });

  it("keeps unsent text per user and restores it; clearing forgets it", () => {
    const view = render(
      <DraftOwnerContext.Provider value="erik">
        <Field />
      </DraftOwnerContext.Provider>,
    );
    fireEvent.change(screen.getByLabelText("text"), { target: { value: "half a sentence" } });
    const key = draftKey("erik", ["P-1", "CA-1", "F-1"]);
    expect(key.startsWith(DRAFT_PREFIX)).toBe(true);
    expect(JSON.parse(localStorage.getItem(key) ?? "{}").text).toBe("half a sentence");
    view.unmount();

    // Another person on the same browser does not see it.
    const other = render(
      <DraftOwnerContext.Provider value="rita">
        <Field />
      </DraftOwnerContext.Provider>,
    );
    expect((screen.getByLabelText("text") as HTMLTextAreaElement).value).toBe("");
    other.unmount();

    render(
      <DraftOwnerContext.Provider value="erik">
        <Field />
      </DraftOwnerContext.Provider>,
    );
    expect((screen.getByLabelText("text") as HTMLTextAreaElement).value).toBe("half a sentence");
    expect(screen.getByText("restored")).toBeDefined();
    fireEvent.click(screen.getByRole("button", { name: "sent" }));
    expect(localStorage.getItem(key)).toBeNull();
  });

  it("keeps nothing without a signed-in owner", () => {
    render(<Field />);
    fireEvent.change(screen.getByLabelText("text"), { target: { value: "draft" } });
    expect(Object.keys(localStorage).length).toBe(0);
  });
});

type Row = { id: string; name: string; n: number };
const ROWS: Row[] = [
  { id: "a", name: "Press line 7", n: 3 },
  { id: "b", name: "Bending cell", n: 10 },
  { id: "c", name: "Press line 2", n: 1 },
];
const COLS: Column<Row>[] = [
  { key: "name", header: "Name", rowHeader: true, sort: (r) => r.name, cell: (r) => r.name },
  { key: "n", header: "Count", numeric: true, sort: (r) => r.n, cell: (r) => String(r.n) },
];

describe("data table", () => {
  it("sorts stably and filters by every word", () => {
    expect(sortRows(ROWS, COLS[1], { key: "n", dir: "descending" }).map((r) => r.id)).toEqual([
      "b",
      "a",
      "c",
    ]);
    expect(sortRows(ROWS, COLS[0], null).map((r) => r.id)).toEqual(["a", "b", "c"]);
    expect(filterRows(ROWS, COLS, "press 2").map((r) => r.id)).toEqual(["c"]);
  });

  it("renders a captioned table with sort buttons, filter, pages and empty states", () => {
    render(
      <Providers prefs={{ ...DEFAULT_PREFS, rows: 10 }}>
        <DataTable
          caption="Lines"
          rows={[
            ...ROWS,
            ...Array.from({ length: 9 }, (_, i) => ({ id: `x${i}`, name: `X ${i}`, n: i })),
          ]}
          rowKey={(r) => r.id}
          columns={COLS}
          filterLabel="Filter lines"
          empty={<p>none</p>}
        />
      </Providers>,
    );
    const table = screen.getByRole("table", { name: "Lines" });
    expect(within(table).getAllByRole("row")).toHaveLength(11); // header + 10 of 12
    expect(screen.getByText("Rows 1 to 10 of 12 (of 12 in total)")).toBeDefined();
    fireEvent.click(screen.getByRole("button", { name: "Next page" }));
    expect(screen.getByText("Page 2 of 2")).toBeDefined();

    const count = screen.getByRole("columnheader", { name: /Count/ });
    expect(count.getAttribute("aria-sort")).toBe("none");
    fireEvent.click(within(count).getByRole("button"));
    expect(count.getAttribute("aria-sort")).toBe("ascending");

    fireEvent.change(screen.getByLabelText("Filter lines"), { target: { value: "bending" } });
    expect(within(screen.getByRole("table")).getAllByRole("rowheader")[0]?.textContent).toBe(
      "Bending cell",
    );
    fireEvent.change(screen.getByLabelText("Filter lines"), { target: { value: "nothing" } });
    expect(screen.getByText("No row matches “nothing”.")).toBeDefined();
    fireEvent.click(screen.getByRole("button", { name: "Clear the filter" }));
    expect(screen.getByRole("table", { name: "Lines" })).toBeDefined();
  });

  it("shows the empty text and no table without rows", () => {
    render(
      <Providers>
        <DataTable
          caption="Lines"
          rows={[]}
          rowKey={(r: Row) => r.id}
          columns={COLS}
          empty="none yet"
        />
      </Providers>,
    );
    expect(screen.queryByRole("table")).toBeNull();
    expect(screen.getByText("none yet")).toBeDefined();
  });
});

describe("shortcuts", () => {
  it("never act while typing, with modifiers or under a dialog", () => {
    const input = document.createElement("input");
    const box = document.createElement("input");
    box.type = "checkbox";
    document.body.append(input, box);
    expect(isTyping(input)).toBe(true);
    expect(isTyping(box)).toBe(false);
    const typed = new KeyboardEvent("keydown", { key: "?" });
    Object.defineProperty(typed, "target", { value: input });
    expect(isShortcutEvent(typed)).toBe(false);
    const plain = new KeyboardEvent("keydown", { key: "?" });
    Object.defineProperty(plain, "target", { value: document.body });
    expect(isShortcutEvent(plain)).toBe(true);
    expect(isShortcutEvent(new KeyboardEvent("keydown", { key: "?", ctrlKey: true }))).toBe(false);
    input.remove();
    box.remove();
  });

  it("open the list with ?, not in a text field and not when turned off", () => {
    const view = render(<Harness enabled />);
    fireEvent.keyDown(document.body, { key: "?" });
    expect(screen.getByText("opened 1")).toBeDefined();
    fireEvent.keyDown(screen.getByLabelText("field"), { key: "?" });
    expect(screen.getByText("opened 1")).toBeDefined();
    view.unmount();
    render(<Harness enabled={false} />);
    fireEvent.keyDown(document.body, { key: "?" });
    expect(screen.getByText("opened 0")).toBeDefined();
  });
});

describe("confirmation dialog", () => {
  it("states the consequence, starts on Cancel, Escape cancels and focus returns", async () => {
    const results: boolean[] = [];
    render(
      <Providers>
        <Ask onResult={(ok) => results.push(ok)} />
      </Providers>,
    );
    const opener = screen.getByRole("button", { name: "Approve" });
    opener.focus();
    fireEvent.click(opener);
    const dialog = await screen.findByRole("dialog", { name: "Approve CA-0001?" });
    expect(dialog.textContent).toContain("The server signs the record.");
    expect(document.activeElement?.textContent).toBe("Cancel");
    await act(async () => {
      fireEvent.keyDown(dialog, { key: "Escape" });
    });
    expect(results).toEqual([false]);
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(document.activeElement).toBe(opener);

    fireEvent.click(opener);
    await act(async () => {
      fireEvent.click(await screen.findByRole("button", { name: "Approve and sign" }));
    });
    expect(results).toEqual([false, true]);
  });
});

describe("settings page", () => {
  it("changes preferences at once and resets them with undo", async () => {
    const replaced: Prefs[] = [];
    render(
      <Providers onReplace={(p) => replaced.push(p)}>
        <SettingsPage onShortcuts={() => undefined} />
      </Providers>,
    );
    expect(screen.getByRole("heading", { level: 2, name: "Settings" })).toBeDefined();
    const compact = screen.getByRole("radio", { name: /^Compact/ }) as HTMLInputElement;
    fireEvent.click(compact);
    expect(compact.checked).toBe(true);
    const shortcuts = screen.getByRole("checkbox", { name: "Single-key shortcuts on" });
    fireEvent.click(shortcuts);
    expect((shortcuts as HTMLInputElement).checked).toBe(false);

    fireEvent.click(screen.getByRole("button", { name: "Reset settings to defaults" }));
    expect(replaced.at(-1)).toEqual(DEFAULT_PREFS);
    expect((screen.getByRole("radio", { name: /^Compact/ }) as HTMLInputElement).checked).toBe(
      false,
    );
    fireEvent.click(await screen.findByRole("button", { name: "Undo" }));
    expect(replaced.at(-1)).toMatchObject({ density: "compact", shortcuts: false });
  });
});
