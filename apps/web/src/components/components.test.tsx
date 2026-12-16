import { LocalizationProvider } from "@fluent/react";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import type { ReactNode } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { AnalysisDetail } from "../api/types";
import { createLocalization } from "../i18n";
import { analysisDetail, fetchStub } from "../test/fixtures";
import { VerdictBadge } from "./Badges";
import { parseHop } from "./EvidencePath";
import { ReviewPanel } from "./ReviewPanel";

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

function wrap(node: ReactNode, locale: "en" | "de" = "en") {
  return render(
    <LocalizationProvider l10n={createLocalization(locale)}>{node}</LocalizationProvider>,
  );
}

describe("VerdictBadge", () => {
  it("shows a glyph and text, never colour alone", () => {
    const { container } = wrap(<VerdictBadge verdict="affected" />);
    expect(container.textContent).toBe("▲Affected");
    expect(container.querySelector('[aria-hidden="true"]')?.textContent).toBe("▲");
  });

  it("shows unexpected values as Unknown, never as Not affected", () => {
    const { container } = wrap(<VerdictBadge verdict="maybe" />, "de");
    expect(container.textContent).toBe("?Unbestimmt");
    expect(container.querySelector(".lp-pattern-unknown")).not.toBeNull();
  });
});

describe("parseHop", () => {
  it("splits the edge kind from the node", () => {
    expect(parseHop("  --NS--> Fo Main [x]")).toEqual({ edge: "NS", node: "Fo Main [x]" });
    expect(parseHop("Op SafetyMain n4/op0")).toEqual({ edge: null, node: "Op SafetyMain n4/op0" });
  });
});

function approvable(): AnalysisDetail {
  return analysisDetail({
    actions: {
      submit: { allowed: false, reason: "workflow.status" },
      approve: { allowed: true, reason: null },
      reject: { allowed: true, reason: null },
      needs_analysis: { allowed: true, reason: null },
    },
  });
}

describe("ReviewPanel", () => {
  it("explains the four-eyes rule to the author instead of offering approval", () => {
    wrap(<ReviewPanel detail={analysisDetail()} pid="P-0001" onChange={() => undefined} />);
    expect(screen.queryByRole("button", { name: "Approve impact analysis" })).toBeNull();
    expect(screen.getByText("You cannot approve this analysis")).toBeDefined();
    expect(screen.getByText(/Four-eyes rule: you authored this analysis/)).toBeDefined();
  });

  it("validates reason, statement and password before calling the server", () => {
    const fetch = vi.fn();
    vi.stubGlobal("fetch", fetch);
    wrap(<ReviewPanel detail={approvable()} pid="P-0001" onChange={() => undefined} />);
    const statement = screen.getByRole("checkbox") as HTMLInputElement;
    expect(statement.checked).toBe(false);
    fireEvent.change(screen.getByLabelText(/^Reason/, { selector: "textarea[id$=-reason]" }), {
      target: { value: "too short" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Approve impact analysis" }));
    const alert = screen.getByRole("alert");
    expect(alert.textContent).toContain("The reason is too short.");
    expect(alert.textContent).toContain("Confirm the approval statement.");
    expect(alert.textContent).toContain("Enter your password.");
    expect(fetch).not.toHaveBeenCalled();
  });

  it("sends the approval with reason, statement and password", async () => {
    const approved = analysisDetail({
      summary: { ...analysisDetail().summary, status: "approved" },
    });
    const stub = fetchStub({
      "POST /api/v1/projects/P-0001/analyses/CA-0001/decisions": { status: 200, body: approved },
    });
    vi.stubGlobal("fetch", vi.fn(stub.impl));
    const onChange = vi.fn();
    wrap(<ReviewPanel detail={approvable()} pid="P-0001" onChange={onChange} />);
    fireEvent.change(screen.getByLabelText(/^Reason/, { selector: "textarea[id$=-reason]" }), {
      target: { value: "Re-test VT-03 planned and evidence path checked." },
    });
    fireEvent.click(screen.getByRole("checkbox"));
    fireEvent.change(screen.getByLabelText(/^Your password/), { target: { value: "secret pw" } });
    fireEvent.click(screen.getByRole("button", { name: "Approve impact analysis" }));
    expect(
      await screen.findByText("Approved. The signed change record was created."),
    ).toBeDefined();
    expect(onChange).toHaveBeenCalledWith(approved);
    expect(stub.calls[0]?.body).toEqual({
      action: "approve",
      reason: "Re-test VT-03 planned and evidence path checked.",
      password: "secret pw",
      statement_confirmed: true,
    });
  });

  it("shows server violations, for example a wrong password", async () => {
    const stub = fetchStub({
      "POST /api/v1/projects/P-0001/analyses/CA-0001/decisions": {
        status: 403,
        body: {
          type: "about:blank",
          title: "",
          status: 403,
          code: "reauth.failed",
          detail: "",
          violations: ["reauth.failed"],
        },
      },
    });
    vi.stubGlobal("fetch", vi.fn(stub.impl));
    wrap(<ReviewPanel detail={approvable()} pid="P-0001" onChange={() => undefined} />);
    fireEvent.change(screen.getByLabelText(/^Reason/, { selector: "textarea[id$=-reason]" }), {
      target: { value: "Re-test VT-03 planned and evidence path checked." },
    });
    fireEvent.click(screen.getByRole("checkbox"));
    fireEvent.change(screen.getByLabelText(/^Your password/), { target: { value: "wrong" } });
    fireEvent.click(screen.getByRole("button", { name: "Approve impact analysis" }));
    expect(await screen.findByText("The password is not correct.")).toBeDefined();
    expect((screen.getByLabelText(/^Your password/) as HTMLInputElement).value).toBe("");
  });
});
