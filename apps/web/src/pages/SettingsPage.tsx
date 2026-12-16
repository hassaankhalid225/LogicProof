import { useId, useState } from "react";
import { PageHeader } from "../components/PageHeader";
import { formatTime } from "../components/Time";
import { useToast } from "../components/Toasts";
import { clearAllDrafts, draftKeys } from "../drafts";
import { useT } from "../i18n/useT";
import { CHOICES, DEFAULT_PREFS, type Prefs, ROW_CHOICES, usePrefs } from "../prefs";

type Option<V extends string> = { value: V; label: string; help?: string };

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
export function SettingsPage({ onShortcuts }: { onShortcuts: () => void }) {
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
      </section>

      <section className="lp-card" aria-labelledby={`${id}-device`}>
        <h3 id={`${id}-device`}>{t("settings-device-heading")}</h3>
        <p className="lp-prose">{t("settings-device-intro")}</p>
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
