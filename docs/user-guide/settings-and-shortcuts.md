# Settings, keyboard shortcuts and unsent texts

This page explains how to set up the web app for the way you work. Settings are kept in
this browser only. They are never sent to the LogicProof server and nothing is counted or
reported. Background: ADR-0049 (`docs/decisions/ADR-0049-professional-ui-and-user-control.md`).

## Settings

Open **Settings** from the menu or the page footer, or press `g` then `s`. Changes apply at
once.

| Setting | Choices | Default |
|---|---|---|
| Language of the interface | Same as the browser, English, Deutsch | Same as the browser |
| Colour scheme | Same as the operating system, light, dark | Same as the operating system |
| Table and list spacing | Comfortable, compact (click targets stay at least 24 px) | Comfortable |
| Motion | Same as the operating system, always reduce | Same as the operating system |
| Times | UTC (as stored in the records), local time of this device | UTC |
| Start page after sign-in | Dashboard, projects | Dashboard |
| Rows per table page | 10, 25, 50, 100 | 25 |
| Single-key shortcuts | On, off | On |

Records, the audit log and reports always store UTC. Point at any time to see the stored
value. Reports have their own language, chosen when you download them.

**Reset settings to defaults** restores the table above. A message offers **Undo**.

If the browser does not allow sites to keep data (private window, company policy), the page
says so: settings then last until you close the page.

## Unsent texts (drafts)

Justifications, review reasons and comments you type are kept in this browser while you
work, for up to 30 days, so a reload or a session timeout does not lose them. A restored
text is marked "restored"; **Discard** removes it (with Undo). A draft is deleted when you
send it. LogicProof never sends a draft for you.

On a shared computer, delete unsent texts under **Settings → This device**. Signing out does
not delete them.

## Confirmations

LogicProof asks before actions with a lasting effect and says what will happen:

- approving an analysis (the server signs a change record in your name),
- rejecting or sending back an analysis,
- changing a disposition after approval (this withdraws the approval),
- creating a release (a release cannot be deleted),
- disabling an account, granting or revoking administrator rights, unlinking single sign-on.

The dialog starts on **Cancel**. Escape also cancels.

## Keyboard shortcuts

Press `?` to see this list in the app. Shortcuts do nothing while you type in a field, and
none of them approves, rejects, releases, signs or sends anything.

| Keys | Where | Action |
|---|---|---|
| `?` | everywhere | Show the keyboard shortcuts |
| `/` | everywhere | Go to the filter or search field of the page |
| `g` then `d` / `p` / `s` / `h` | everywhere | Go to dashboard / projects / settings / help |
| `Esc` | everywhere | Close a dialog or the menu |
| `j` or `]` | analysis | Next finding |
| `k` or `[` | analysis | Previous finding |
| `r` | analysis | Go to the review section |
| `x` | traceability graph | Switch between graph and table |

Single-key shortcuts can interfere with speech input. Turn them off under **Settings →
Keyboard**; Tab, Enter and Escape keep working.

## Small screens

Below about 1000 px wide, navigation, language, theme and account controls are behind the
**Menu** button at the top right. Tables show each row as a labelled card below about
640 px.
