import { useId, useMemo, useState } from "react";
import { PageHeader } from "../components/PageHeader";
import { formatTime } from "../components/Time";
import { useToast } from "../components/Toasts";
import { clearAllDrafts, draftKeys } from "../drafts";
import { useT } from "../i18n/useT";
import { CHOICES, DEFAULT_PREFS, type Prefs, ROW_CHOICES, usePrefs } from "../prefs";
import {
  ACTIONS,
  type ActionId,
  conflictFor,
  type KeyMap,
  keyMap,
  normKey,
  overridesOf,
  validKey,
} from "../shortcuts";

type KeyIssue =
  | { kind: "empty" }
  | { kind: "invalid"; key: string }
  | {
      kind: "conflict";
      key: string;
      other: ActionId;
    };

/**
 * Remapping of the single-key shortcuts (ADR-0052). One text field per action: typing a
 * character assigns it at once (the last character typed counts, so selecting the field
 * is not needed). A key another action already uses where this one acts is refused with the
 * name of that action; nothing is saved until the key is free. Per-row and global reset.
 */
function KeyRemap() {
  const t = useT();
  const id = useId();
  const toast = useToast();
  const { prefs, update } = usePrefs();
  const map = useMemo(() => keyMap(prefs.keys), [prefs.keys]);
  const [typed, setTyped] = useState<Partial<Record<ActionId, string>>>({});
  const [issues, setIssues] = useState<Partial<Record<ActionId, KeyIssue>>>({});
  const [said, setSaid] = useState("");
  const scopeOf = (a: (typeof ACTIONS)[number]) =>
    a.seq ? t("kbd-scope-go") : t(`kbd-scope-${a.scope}`);

  function save(next: KeyMap) {
    update({ keys: overridesOf(next) });
  }

  function assign(a: ActionId, raw: string) {
    const chars = [...raw];
    const k = chars.length === 0 ? "" : (chars[chars.length - 1] ?? "");
    setTyped((x) => ({ ...x, [a]: k }));
    let issue: KeyIssue | null = null;
    if (k === "") issue = { kind: "empty" };
    else if (!validKey(k)) issue = { kind: "invalid", key: k };
    else {
      const other = conflictFor(map, a, k);
      if (other !== null) issue = { kind: "conflict", key: k, other };
    }
    setIssues((x) => {
      const n = { ...x };
      if (issue === null) delete n[a];
      else n[a] = issue;
      return n;
    });
    if (issue === null) {
      save({ ...map, [a]: normKey(k) });
      setTyped((x) => {
        const n = { ...x };
        delete n[a];
        return n;
      });
      setSaid(t("settings-key-saved", { action: t(`kbd-${a}`), key: normKey(k) }));
    }
  }

  function resetOne(a: ActionId) {
    const def = ACTIONS.find((x) => x.id === a)?.key ?? map[a];
    setTyped((x) => {
      const n = { ...x };
      delete n[a];
      return n;
    });
    setIssues((x) => {
      const n = { ...x };
      delete n[a];
      return n;
    });
    const other = conflictFor(map, a, def);
    if (other !== null) {
      setIssues((x) => ({ ...x, [a]: { kind: "conflict", key: def, other } }));
      return;
    }
    save({ ...map, [a]: def });
    setSaid(t("settings-key-saved", { action: t(`kbd-${a}`), key: def }));
  }

  function resetAll() {
    const before = prefs.keys;
    setTyped({});
    setIssues({});
    update({ keys: {} });
    toast({
      kind: "success",
      text: t("settings-keys-reset-done"),
      action: { label: t("undo"), run: () => update({ keys: before }) },
    });
  }

  const message = (a: ActionId, i: KeyIssue): string =>
    i.kind === "empty"
      ? t("settings-key-empty", { key: map[a] })
      : i.kind === "invalid"
        ? t("settings-key-invalid", { key: map[a] })
        : t("settings-key-conflict", {
            typed: i.key,
            other: t(`kbd-${i.other}`),
            key: map[a],
          });

  const changed = Object.keys(prefs.keys).length;
  return (
    <div className="lp-keymap">
      <h4 id={`${id}-h`}>{t("settings-keymap-heading")}</h4>
      <p className="lp-prose" id={`${id}-help`}>
        {t("settings-keymap-help")}
      </p>
      <div className="lp-table-wrap">
        <table
          className="lp-table lp-table--cards lp-keymap__table"
          aria-describedby={`${id}-help`}
        >
          <caption className="lp-visually-hidden">{t("settings-keymap-heading")}</caption>
          <thead>
            <tr>
              <th scope="col">{t("kbd-col-action")}</th>
              <th scope="col">{t("settings-keymap-col-where")}</th>
              <th scope="col">{t("settings-keymap-col-key")}</th>
              <th scope="col">{t("settings-keymap-col-default")}</th>
            </tr>
          </thead>
          <tbody>
            {ACTIONS.map((a) => {
              const issue = issues[a.id];
              const fid = `${id}-${a.id}`;
              const shown = typed[a.id] ?? map[a.id];
              return (
                <tr key={a.id}>
                  <th scope="row" data-label={t("kbd-col-action")}>
                    {t(`kbd-${a.id}`)}
                  </th>
                  <td data-label={t("settings-keymap-col-where")}>{scopeOf(a)}</td>
                  <td data-label={t("settings-keymap-col-key")}>
                    <input
                      id={fid}
                      className="lp-input lp-input--key"
                      type="text"
                      value={shown}
                      onChange={(e) => assign(a.id, e.target.value)}
                      onFocus={(e) => e.target.select()}
                      aria-label={t("settings-key-label", { action: t(`kbd-${a.id}`) })}
                      aria-invalid={issue !== undefined || undefined}
                      aria-errormessage={issue === undefined ? undefined : `${fid}-err`}
                      aria-describedby={issue === undefined ? undefined : `${fid}-err`}
                      autoComplete="off"
                      autoCapitalize="none"
                      spellCheck={false}
                      data-action={a.id}
                    />
                    {issue !== undefined && (
                      <p id={`${fid}-err`} className="lp-field-error">
                        {message(a.id, issue)}
                      </p>
                    )}
                  </td>
                  <td data-label={t("settings-keymap-col-default")}>
                    {map[a.id] === a.key && issue === undefined ? (
                      <span className="lp-note">
                        <kbd className="lp-kbd">{a.key}</kbd> {t("settings-key-is-default")}
                      </span>
                    ) : (
                      <button
                        type="button"
                        className="lp-button lp-button--small"
                        onClick={() => resetOne(a.id)}
                        aria-label={t("settings-key-reset-label", {
                          action: t(`kbd-${a.id}`),
                          key: a.key,
                        })}
                      >
                        {t("settings-key-reset", { key: a.key })}
                      </button>
                    )}
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>
      </div>
      <p className="lp-note" role="status">
        {said}
      </p>
      <p className="lp-button-row">
        <button type="button" className="lp-button" onClick={resetAll} disabled={changed === 0}>
          {t("settings-keys-reset")}
        </button>
        <span className="lp-note">{t("settings-keys-changed", { n: changed })}</span>
      </p>
    </div>
  );
}

type Option<V extends string> = { value: V; label: string; help?: string | undefined };

function RadioGroup<V extends string>({
  legend,
  name,
  value,
  options,
  onChange,
  help,
}: {
  legend: string;
  name: string;
  value: V;
  options: Option<V>[];
  onChange: (v: V) => void;
  help?: string;
}) {
  const id = useId();
  return (
    <fieldset
      className="lp-fieldset lp-radios lp-settings__group"
      aria-describedby={help === undefined ? undefined : `${id}-help`}
    >
      <legend>{legend}</legend>
      {help !== undefined && (
        <p id={`${id}-help`} className="lp-note">
          {help}
        </p>
      )}
      {options.map((o) => (
        <div key={o.value} className="lp-check">
          <input
            id={`${id}-${o.value}`}
            type="radio"
            name={`${name}-${id}`}
            value={o.value}
            checked={value === o.value}
            onChange={() => onChange(o.value)}
            aria-describedby={o.help === undefined ? undefined : `${id}-${o.value}-help`}
          />
          <label htmlFor={`${id}-${o.value}`}>
            {o.label}
            {o.help !== undefined && (
              <span id={`${id}-${o.value}-help`} className="lp-note lp-block">
                {o.help}
              </span>
            )}
          </label>
        </div>
      ))}
    </fieldset>
  );
}

/**
 * Personal settings (ADR-0049). Each change applies at once and is kept in this browser only
 * (no server, no telemetry). "Reset to defaults" can be undone from the message.
 */
export function SettingsPage({
  onShortcuts,
  clearDraftsOnSignOut = false,
}: {
  onShortcuts: () => void;
  /** Site policy from the server configuration (ADR-0052). */
  clearDraftsOnSignOut?: boolean;
}) {
  const t = useT();
  const id = useId();
  const toast = useToast();
  const { prefs, update, replace, persistent, locale } = usePrefs();
  const [drafts, setDrafts] = useState(() => draftKeys().length);
  const sample = "2026-12-16T09:55:00Z";

  function set(patch: Partial<Prefs>) {
    update(patch);
  }

  function reset() {
    const before = prefs;
    replace({ ...DEFAULT_PREFS });
    toast({
      kind: "success",
      text: t("settings-reset-done"),
      action: { label: t("undo"), run: () => replace(before) },
    });
  }

  function deleteDrafts() {
    const saved = draftKeys().map((k) => [k, window.localStorage.getItem(k) ?? ""] as const);
    const n = clearAllDrafts();
    setDrafts(0);
    toast({
      kind: "success",
      text: t("settings-drafts-deleted", { n }),
      action: {
        label: t("undo"),
        run: () => {
          for (const [k, v] of saved) window.localStorage.setItem(k, v);
          setDrafts(saved.length);
        },
      },
    });
  }

  return (
    <main className="lp-main" id="main" tabIndex={-1}>
      <PageHeader title={t("settings-heading")} intro={t("settings-intro")} />
      <p className="lp-note" role="status">
        {persistent ? t("settings-saved-local") : t("settings-not-kept")}
      </p>

      <section className="lp-card" aria-labelledby={`${id}-lang`}>
        <h3 id={`${id}-lang`}>{t("settings-language-heading")}</h3>
        <RadioGroup
          legend={t("settings-language")}
          name="locale"
          value={prefs.locale}
          onChange={(v) => set({ locale: v })}
          options={CHOICES.locale.map((v) => ({
            value: v,
            label: t(`settings-language-${v}`),
          }))}
          help={t("settings-language-help")}
        />
      </section>

      <section className="lp-card" aria-labelledby={`${id}-look`}>
        <h3 id={`${id}-look`}>{t("settings-appearance-heading")}</h3>
        <RadioGroup
          legend={t("settings-theme")}
          name="theme"
          value={prefs.theme}
          onChange={(v) => set({ theme: v })}
          options={CHOICES.theme.map((v) => ({ value: v, label: t(`settings-theme-${v}`) }))}
        />
        <RadioGroup
          legend={t("settings-density")}
          name="density"
          value={prefs.density}
          onChange={(v) => set({ density: v })}
          options={CHOICES.density.map((v) => ({
            value: v,
            label: t(`settings-density-${v}`),
            help: t(`settings-density-${v}-help`),
          }))}
        />
        <RadioGroup
          legend={t("settings-motion")}
          name="motion"
          value={prefs.motion}
          onChange={(v) => set({ motion: v })}
          options={CHOICES.motion.map((v) => ({ value: v, label: t(`settings-motion-${v}`) }))}
        />
      </section>

      <section className="lp-card" aria-labelledby={`${id}-work`}>
        <h3 id={`${id}-work`}>{t("settings-work-heading")}</h3>
        <RadioGroup
          legend={t("settings-time")}
          name="time"
          value={prefs.time}
          onChange={(v) => set({ time: v })}
          options={CHOICES.time.map((v) => ({
            value: v,
            label: t(`settings-time-${v}`),
            help: t("settings-time-example", { example: formatTime(sample, v, locale) }),
          }))}
          help={t("settings-time-help")}
        />
        <RadioGroup
          legend={t("settings-start")}
          name="start"
          value={prefs.start}
          onChange={(v) => set({ start: v })}
          options={CHOICES.start.map((v) => ({ value: v, label: t(`settings-start-${v}`) }))}
        />
        <RadioGroup
          legend={t("settings-diff")}
          name="diff"
          value={prefs.diff}
          onChange={(v) => set({ diff: v })}
          options={CHOICES.diff.map((v) => ({
            value: v,
            label: t(`settings-diff-${v}`),
            help: v === "auto" ? t("settings-diff-auto-help") : undefined,
          }))}
        />
        <div className="lp-field lp-settings__group">
          <label htmlFor={`${id}-rows`}>{t("settings-rows")}</label>
          <select
            id={`${id}-rows`}
            className="lp-input lp-input--short"
            value={prefs.rows}
            onChange={(e) => {
              const n = ROW_CHOICES.find((x) => x === Number(e.target.value));
              if (n !== undefined) set({ rows: n });
            }}
          >
            {ROW_CHOICES.map((n) => (
              <option key={n} value={n}>
                {n}
              </option>
            ))}
          </select>
        </div>
      </section>

      <section className="lp-card" aria-labelledby={`${id}-keys`}>
        <h3 id={`${id}-keys`}>{t("settings-keys-heading")}</h3>
        <p className="lp-prose" id={`${id}-keys-help`}>
          {t("settings-keys-help")}
        </p>
        <div className="lp-check">
          <input
            id={`${id}-shortcuts`}
            type="checkbox"
            checked={prefs.shortcuts}
            onChange={(e) => set({ shortcuts: e.target.checked })}
            aria-describedby={`${id}-keys-help`}
          />
          <label htmlFor={`${id}-shortcuts`}>{t("settings-shortcuts-on")}</label>
        </div>
        <p>
          <button type="button" className="lp-button" onClick={onShortcuts}>
            {t("kbd-open")}
          </button>
        </p>
        <KeyRemap />
      </section>

      <section className="lp-card" aria-labelledby={`${id}-device`}>
        <h3 id={`${id}-device`}>{t("settings-device-heading")}</h3>
        <p className="lp-prose">{t("settings-device-intro")}</p>
        <p className="lp-prose" data-testid="drafts-policy">
          <span aria-hidden="true">{clearDraftsOnSignOut ? "ⓘ " : ""}</span>
          {clearDraftsOnSignOut ? t("settings-drafts-policy-on") : t("settings-drafts-policy-off")}
        </p>
        <p>{t("settings-drafts-count", { n: drafts })}</p>
        <p className="lp-button-row">
          <button
            type="button"
            className="lp-button"
            onClick={deleteDrafts}
            disabled={drafts === 0}
          >
            {t("settings-drafts-delete")}
          </button>
          <button type="button" className="lp-button" onClick={reset}>
            {t("settings-reset")}
          </button>
        </p>
      </section>
    </main>
  );
}
