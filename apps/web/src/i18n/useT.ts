import { useLocalization } from "@fluent/react";
import { useCallback } from "react";
import { errorMessageId, type Translate } from "./index";

/** `t(id, args)` for the current locale (falls back to English, then to the id). */
export function useT(): Translate {
  const { l10n } = useLocalization();
  return useCallback(
    (id: string, args?: Record<string, string | number>) => l10n.getString(id, args ?? null, id),
    [l10n],
  );
}

/** Text for an API error code; unknown codes get the generic message with the code. */
export function useErrorText(): (code: string) => string {
  const { l10n } = useLocalization();
  return useCallback(
    (code: string) => {
      const id = errorMessageId(code);
      return l10n.getBundle(id) !== null
        ? l10n.getString(id)
        : l10n.getString("error-generic", { code }, code);
    },
    [l10n],
  );
}
