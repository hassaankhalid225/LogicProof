// Unit tests of the ADR-0052 follow-ups: layout-independent shortcuts (German keyboard
// events), remapping with conflict detection, the command palette, the sign-in page, the
// drafts policy on sign-out, and the Settings key table.
import { LocalizationProvider } from "@fluent/react";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { type ReactNode, useState } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { App } from "./App";
import { type Command, fold, matchCommands, pageActions, usePageCommands } from "./commands";
import { CommandPalette } from "./components/CommandPalette";
import { ToastProvider } from "./components/Toasts";
import { DRAFT_PREFIX, draftKeys } from "./drafts";
import { createLocalization } from "./i18n";
import { LoginPage } from "./pages/LoginPage";
import { SettingsPage } from "./pages/SettingsPage";
import { DEFAULT_PREFS, type Prefs, PrefsContext, parsePrefs } from "./prefs";
import {
  ACTIONS,
  type ActionId,
  actionDef,
  conflictFor,
  DEFAULT_KEYS,
  isPaletteEvent,
  type KeyMap,
  keyMap,
  overlaps,
  shortcutKey,
  useGlobalShortcuts,
} from "./shortcuts";
import { ENGINEER, fetchStub } from "./test/fixtures";

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

beforeEach(() => {
  window.location.hash = "";
});

function Providers({
  children,
  prefs = DEFAULT_PREFS,
  locale = "en",
  onPrefs,
}: {
  children: ReactNode;
  prefs?: Prefs;
  locale?: "en" | "de";
  onPrefs?: (p: Prefs) => void;
}) {
  const [p, setP] = useState<Prefs>(prefs);
  const set = (next: Prefs) => {
    setP(next);
    onPrefs?.(next);
  };
  return (
    <LocalizationProvider l10n={createLocalization(locale)}>
      <PrefsContext.Provider
        value={{
          prefs: p,
          update: (patch) => set({ ...p, ...patch }),
          replace: set,
          persistent: true,
          locale,
        }}
      >
        <ToastProvider>{children}</ToastProvider>
      </PrefsContext.Provider>
    </LocalizationProvider>
  );
}

/** A key event as a browser with the given layout sends it (`key` is what the layout types). */
function key(
  init: KeyboardEventInit & { altGraph?: boolean },
  target: EventTarget = document.body,
) {
  const e = new KeyboardEvent("keydown", { bubbles: true, cancelable: true, ...init });
  Object.defineProperty(e, "target", { value: target });
  if (init.altGraph) {
    Object.defineProperty(e, "getModifierState", { value: (m: string) => m === "AltGraph" });
  }
  return e;
}

describe("shortcut keys on German and other layouts", () => {
  it("accept symbols that need Shift, AltGr (Windows, Linux) or Option (Mac)", () => {
    // DE: `?` is Shift + ß, `/` is Shift + 7.
    expect(shortcutKey(key({ key: "?", code: "Minus", shiftKey: true }))).toBe("?");
    expect(shortcutKey(key({ key: "/", code: "Digit7", shiftKey: true }))).toBe("/");
    // DE: `]` is AltGr + 9. Windows reports AltGr as Ctrl + Alt.
    expect(shortcutKey(key({ key: "]", code: "Digit9", ctrlKey: true, altKey: true }))).toBe("]");
    // Linux: the AltGraph modifier state.
    expect(shortcutKey(key({ key: "[", code: "Digit8", altGraph: true }))).toBe("[");
    // Mac DE: `[` is Option + 5.
    expect(shortcutKey(key({ key: "[", code: "Digit5", altKey: true }))).toBe("[");
  });

  it("match the typed character, not the key position (QWERTZ: z sits on KeyY)", () => {
    expect(shortcutKey(key({ key: "z", code: "KeyY" }))).toBe("z");
    expect(shortcutKey(key({ key: "J", code: "KeyJ", shiftKey: true }))).toBe("j");
  });

  it("ignore browser and system combinations, typing, IME and open dialogs", () => {
    expect(shortcutKey(key({ key: "j", ctrlKey: true }))).toBeNull();
    expect(shortcutKey(key({ key: "j", altKey: true }))).toBeNull();
    expect(shortcutKey(key({ key: "€", ctrlKey: true }))).toBeNull();
    expect(shortcutKey(key({ key: "]", ctrlKey: true }))).toBeNull();
    expect(shortcutKey(key({ key: "?", metaKey: true }))).toBeNull();
    expect(shortcutKey(key({ key: "q", ctrlKey: true, altKey: true }))).toBeNull();
    expect(shortcutKey(key({ key: "Enter" }))).toBeNull();
    expect(shortcutKey(key({ key: "j", isComposing: true }))).toBeNull();
    const input = document.createElement("input");
    document.body.append(input);
    expect(shortcutKey(key({ key: "j" }, input))).toBeNull();
    input.remove();
    const d = document.createElement("dialog");
    d.setAttribute("open", "");
    document.body.append(d);
    expect(shortcutKey(key({ key: "j" }))).toBeNull();
    d.remove();
  });

  it("open the palette with Ctrl+K or ⌘+K, but not while typing", () => {
    expect(isPaletteEvent(key({ key: "k", ctrlKey: true }))).toBe(true);
    expect(isPaletteEvent(key({ key: "K", metaKey: true }))).toBe(true);
    expect(isPaletteEvent(key({ key: "k" }))).toBe(false);
    expect(isPaletteEvent(key({ key: "k", ctrlKey: true, shiftKey: true }))).toBe(false);
    const area = document.createElement("textarea");
    document.body.append(area);
    expect(isPaletteEvent(key({ key: "k", ctrlKey: true }, area))).toBe(false);
    area.remove();
  });
});

describe("remapping", () => {
  it("has no conflicts in the defaults", () => {
    for (const a of ACTIONS) expect(conflictFor(DEFAULT_KEYS, a.id, a.key)).toBeNull();
  });

  it("knows which actions can compete for a key", () => {
    const def = (id: ActionId) => actionDef(id);
    // Page scopes never overlap each other; global overlaps every page.
    expect(overlaps(def("next-finding"), def("next-change"))).toBe(false);
    expect(overlaps(def("help"), def("next-change"))).toBe(true);
    // Second keys of "go to" only compete among themselves.
    expect(overlaps(def("go-dashboard"), def("diff-layout"))).toBe(false);
    expect(overlaps(def("go-dashboard"), def("go-projects"))).toBe(true);
    expect(conflictFor(DEFAULT_KEYS, "next-finding", "?")).toBe("help");
    expect(conflictFor(DEFAULT_KEYS, "next-finding", "x")).toBeNull();
    expect(conflictFor(DEFAULT_KEYS, "go-dashboard", "P")).toBe("go-projects");
    expect(conflictFor(DEFAULT_KEYS, "go", "n")).toBe("next-finding");
  });

  it("keeps valid changes, drops invalid ones and the later of two conflicting ones", () => {
    const m = keyMap({
      "next-finding": "M",
      "previous-finding": "m",
      help: " ",
      "trace-toggle": "xy",
      bogus: "q",
    } as never);
    expect(m["next-finding"]).toBe("m");
    expect(m["previous-finding"]).toBe("p");
    expect(m.help).toBe("?");
    expect(m["trace-toggle"]).toBe("x");
    // Swapping two keys is a valid end state.
    const swap = keyMap({ "next-item": "k", "previous-item": "j" });
    expect([swap["next-item"], swap["previous-item"]]).toEqual(["k", "j"]);
    // The preferences store only the changed keys.
    expect(parsePrefs({ keys: { "next-finding": "M", bogus: "q" } }).keys).toEqual({
      "next-finding": "m",
    });
    expect(parsePrefs({ keys: ["x"] }).keys).toEqual({});
  });
});

function Shell({
  keys = DEFAULT_KEYS,
  onHelp = () => undefined,
  enabled = true,
}: {
  keys?: KeyMap;
  onHelp?: () => void;
  enabled?: boolean;
}) {
  useGlobalShortcuts({ enabled, keys, onHelp, pageActions });
  return null;
}

function Page({ log }: { log: string[] }) {
  const [cmds] = useState<Command[]>(() => [
    { id: "n", label: "Next finding", action: "next-finding", run: () => !!log.push("next") },
    { id: "f", label: "Next function", action: "next-function", run: () => !!log.push("fn") },
  ]);
  usePageCommands(cmds);
  return <input aria-label="field" />;
}

describe("global shortcut handler", () => {
  it("runs page actions with the remapped key and German AltGr symbols", () => {
    const log: string[] = [];
    render(
      <>
        <Shell keys={keyMap({ "next-finding": "m" })} />
        <Page log={log} />
      </>,
    );
    fireEvent.keyDown(document.body, { key: "n" });
    expect(log).toEqual([]);
    fireEvent.keyDown(document.body, { key: "m" });
    expect(log).toEqual(["next"]);
    // `]` typed with AltGr on Windows (Ctrl + Alt): next safety function.
    fireEvent.keyDown(document.body, { key: "]", ctrlKey: true, altKey: true });
    expect(log).toEqual(["next", "fn"]);
    // Never while typing in a field.
    fireEvent.keyDown(screen.getByLabelText("field"), { key: "m" });
    expect(log).toEqual(["next", "fn"]);
  });

  it("goes to a page with the go key, also when both keys are remapped", () => {
    render(<Shell keys={keyMap({ go: "t", "go-projects": "o" })} />);
    fireEvent.keyDown(document.body, { key: "g" });
    fireEvent.keyDown(document.body, { key: "p" });
    expect(window.location.hash).toBe("");
    fireEvent.keyDown(document.body, { key: "t" });
    fireEvent.keyDown(document.body, { key: "Shift" });
    fireEvent.keyDown(document.body, { key: "o" });
    expect(window.location.hash).toBe("#/projects");
  });

  it("does nothing with single keys when turned off", () => {
    const onHelp = vi.fn();
    render(<Shell enabled={false} onHelp={onHelp} />);
    fireEvent.keyDown(document.body, { key: "?", shiftKey: true });
    expect(onHelp).not.toHaveBeenCalled();
  });
});

describe("command palette", () => {
  const ran: string[] = [];
  const groups = [
    {
      id: "page",
      label: "On this page",
      items: [
        { id: "a", label: "Next finding", action: "next-finding", run: () => !!ran.push("a") },
        { id: "b", label: "Go to the review section", run: () => !!ran.push("b") },
      ] as Command[],
    },
    {
      id: "go",
      label: "Go to",
      items: [
        { id: "c", label: "Projects", action: "go-projects", run: () => !!ran.push("c") },
        { id: "d", label: "Gerenderte Änderungen", run: () => !!ran.push("d") },
      ] as Command[],
    },
  ];

  it("is a labelled combobox with grouped options, filtered as you type", () => {
    const onClose = vi.fn();
    render(
      <Providers>
        <button type="button">opener</button>
        <CommandPalette groups={groups} onClose={onClose} />
      </Providers>,
    );
    const dialog = screen.getByRole("dialog", { name: "Go to or do" });
    const box = within(dialog).getByRole("combobox", { name: "Search pages and actions" });
    expect(document.activeElement).toBe(box);
    const list = within(dialog).getByRole("listbox");
    expect(box.getAttribute("aria-controls")).toBe(list.id);
    expect(within(list).getAllByRole("group")).toHaveLength(2);
    expect(within(list).getAllByRole("option")).toHaveLength(4);
    // The first option is active; its shortcut is shown.
    const first = within(list).getAllByRole("option")[0];
    expect(box.getAttribute("aria-activedescendant")).toBe(first?.id);
    expect(first?.getAttribute("aria-selected")).toBe("true");
    expect(first?.textContent).toContain("n");
    // Accent-free search finds "Änderungen"; the count is announced.
    fireEvent.change(box, { target: { value: "anderung" } });
    expect(
      within(list)
        .getAllByRole("option")
        .map((o) => o.textContent),
    ).toEqual(["Gerenderte Änderungen"]);
    expect(screen.getByText("1 result")).toBeDefined();
    fireEvent.change(box, { target: { value: "zzz" } });
    expect(screen.getByText("Nothing matches “zzz”.")).toBeDefined();
  });

  it("moves with the arrow keys, runs with Enter and closes with Escape", () => {
    ran.length = 0;
    const onClose = vi.fn();
    const view = render(
      <Providers>
        <CommandPalette groups={groups} onClose={onClose} />
      </Providers>,
    );
    const box = screen.getByRole("combobox");
    fireEvent.keyDown(box, { key: "ArrowDown" });
    fireEvent.keyDown(box, { key: "ArrowDown" });
    expect(box.getAttribute("aria-activedescendant")).toBe(screen.getAllByRole("option")[2]?.id);
    fireEvent.keyDown(box, { key: "ArrowUp" });
    fireEvent.keyDown(box, { key: "Enter" });
    expect(ran).toEqual(["b"]);
    expect(onClose).toHaveBeenCalledTimes(1);
    view.unmount();
    const onClose2 = vi.fn();
    render(
      <Providers>
        <CommandPalette groups={groups} onClose={onClose2} />
      </Providers>,
    );
    fireEvent.keyDown(screen.getByRole("combobox"), { key: "Escape" });
    expect(onClose2).toHaveBeenCalledTimes(1);
  });

  it("matches every word without accents", () => {
    expect(fold("Änderung")).toBe("anderung");
    expect(matchCommands(groups[1]?.items ?? [], "ÄND ren").map((c) => c.id)).toEqual(["d"]);
  });
});

describe("sign-in page", () => {
  function setup(status = 401, code = "auth.invalid") {
    const stub = fetchStub({
      "POST /api/v1/session": {
        status,
        body: { type: "about:blank", title: "", status, code, detail: "" },
      },
    });
    vi.stubGlobal("fetch", vi.fn(stub.impl));
    const onLogin = vi.fn();
    render(
      <Providers>
        <LoginPage onLogin={onLogin} />
      </Providers>,
    );
    return onLogin;
  }

  it("names each empty field, links to it and focuses the first", () => {
    setup();
    fireEvent.click(screen.getByRole("button", { name: "Sign in" }));
    const alert = screen.getByRole("alert");
    expect(alert.textContent).toContain("Enter your username and password.");
    expect(within(alert).getByRole("link", { name: "Username" })).toBeDefined();
    const user = screen.getByLabelText("Username");
    expect(user.getAttribute("aria-invalid")).toBe("true");
    expect(document.getElementById(user.getAttribute("aria-errormessage") ?? "")?.textContent).toBe(
      "Enter your username.",
    );
    expect(document.activeElement).toBe(user);
    fireEvent.click(within(alert).getByRole("link", { name: "Password" }));
    expect(document.activeElement).toBe(screen.getByLabelText("Password"));
  });

  it("clears the password and focuses it after a wrong password; Show password and Caps Lock", async () => {
    setup();
    fireEvent.change(screen.getByLabelText("Username"), { target: { value: "eng" } });
    const pw = screen.getByLabelText("Password") as HTMLInputElement;
    fireEvent.change(pw, { target: { value: "wrong" } });
    const show = screen.getByRole("button", { name: "Show password" });
    expect(pw.type).toBe("password");
    fireEvent.click(show);
    expect(pw.type).toBe("text");
    expect(show.getAttribute("aria-pressed")).toBe("true");
    const caps = new KeyboardEvent("keydown", { key: "A", bubbles: true });
    Object.defineProperty(caps, "getModifierState", { value: (m: string) => m === "CapsLock" });
    act(() => {
      pw.dispatchEvent(caps);
    });
    expect(screen.getByText("Caps Lock is on.")).toBeDefined();
    fireEvent.click(screen.getByRole("button", { name: "Sign in" }));
    expect(await screen.findByText("Username or password is not correct.")).toBeDefined();
    expect(pw.value).toBe("");
    expect(document.activeElement).toBe(pw);
    expect((screen.getByLabelText("Username") as HTMLInputElement).value).toBe("eng");
  });

  it("says what to do when signing in does not work (fixed server limits)", () => {
    setup();
    const help = screen.getByRole("complementary", { name: "Trouble signing in?" });
    expect(help.textContent).toContain("After 5 failed attempts the account is locked for 5");
    expect(help.textContent).toContain("30 minutes without activity");
  });
});

describe("drafts policy on sign-out", () => {
  async function signOut(policy: boolean | undefined) {
    window.localStorage.setItem(
      `${DRAFT_PREFIX}eng:P-0001:CA-0001:reason`,
      JSON.stringify({ text: "A reason I did not send yet.", at: Date.now() }),
    );
    const session =
      policy === undefined ? ENGINEER : { ...ENGINEER, clear_drafts_on_sign_out: policy };
    const stub = fetchStub({
      "GET /api/v1/session": { status: 200, body: session },
      "GET /api/v1/dashboard": { status: 200, body: { projects: [] } },
      "DELETE /api/v1/session": { status: 204 },
    });
    vi.stubGlobal("fetch", vi.fn(stub.impl));
    render(<App initialLocale="en" initialTheme="light" />);
    fireEvent.click(await screen.findByRole("button", { name: "Sign out" }));
    await waitFor(() => expect(screen.getByRole("heading", { name: "Sign in" })).toBeDefined());
  }

  it("deletes unsent texts when the site sets it", async () => {
    await signOut(true);
    expect(draftKeys()).toEqual([]);
  });

  it("keeps them by default and on older servers", async () => {
    await signOut(false);
    expect(draftKeys()).toHaveLength(1);
    cleanup();
    window.localStorage.clear();
    await signOut(undefined);
    expect(draftKeys()).toHaveLength(1);
  });

  it("is stated on the Settings page", () => {
    render(
      <Providers>
        <SettingsPage onShortcuts={() => undefined} clearDraftsOnSignOut />
      </Providers>,
    );
    expect(screen.getByTestId("drafts-policy").textContent).toContain(
      "delete unsent texts on this device when you sign out",
    );
  });
});

describe("Settings: shortcut keys", () => {
  it("assigns a typed key at once, refuses a conflict and resets", () => {
    const seen: Prefs[] = [];
    render(
      <Providers onPrefs={(p) => seen.push(p)}>
        <SettingsPage onShortcuts={() => undefined} />
      </Providers>,
    );
    const field = screen.getByLabelText("Key for: Next finding") as HTMLInputElement;
    expect(field.value).toBe("n");
    // The last character typed counts (no need to select the field first).
    fireEvent.change(field, { target: { value: "nm" } });
    expect(seen.at(-1)?.keys).toEqual({ "next-finding": "m" });
    expect(screen.getByText("Next finding: now “m”.")).toBeDefined();
    expect(screen.getByText("1 key changed.")).toBeDefined();
    // `?` is the help key everywhere: refused, named, not saved.
    fireEvent.change(field, { target: { value: "?" } });
    expect(field.getAttribute("aria-invalid")).toBe("true");
    expect(
      document.getElementById(field.getAttribute("aria-errormessage") ?? "")?.textContent,
    ).toBe(
      "“?” is already used for “Show this list of shortcuts”. Not saved; the key stays “m”. Change the other action first or choose another key.",
    );
    expect(seen.at(-1)?.keys).toEqual({ "next-finding": "m" });
    // A page key may repeat on another page: `x` (trace) for findings is fine.
    fireEvent.change(field, { target: { value: "x" } });
    expect(field.getAttribute("aria-invalid")).toBeNull();
    expect(seen.at(-1)?.keys).toEqual({ "next-finding": "x" });
    // Back to the default, per row.
    fireEvent.click(screen.getByRole("button", { name: "Back to “n”: Next finding" }));
    expect(seen.at(-1)?.keys).toEqual({});
    expect(field.value).toBe("n");
  });

  it("resets every key with undo, in German", () => {
    const seen: Prefs[] = [];
    render(
      <Providers
        locale="de"
        prefs={{ ...DEFAULT_PREFS, keys: { "next-finding": "m", help: "h" } }}
        onPrefs={(p) => seen.push(p)}
      >
        <SettingsPage onShortcuts={() => undefined} />
      </Providers>,
    );
    expect(screen.getByText("2 Tasten geändert.")).toBeDefined();
    fireEvent.click(screen.getByRole("button", { name: "Tastenbelegung zurücksetzen" }));
    expect(seen.at(-1)?.keys).toEqual({});
    fireEvent.click(screen.getByRole("button", { name: "Rückgängig" }));
    expect(seen.at(-1)?.keys).toEqual({ "next-finding": "m", help: "h" });
  });
});
