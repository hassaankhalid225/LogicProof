# Settings, keyboard shortcuts and unsent texts

This page explains how to set up the web app for the way you work. Settings are kept in
this browser only. They are never sent to the LogicProof server and nothing is counted or
reported. Background: ADR-0049 (`docs/decisions/ADR-0049-professional-ui-and-user-control.md`)
and ADR-0052 (`docs/decisions/ADR-0052-ui-follow-ups.md`).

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
| Rendered changes | Side by side on wide screens and stacked on narrow ones, always side by side, always stacked (old above new) | Side by side on wide, stacked on narrow |
| Single-key shortcuts | On, off | On |
| Shortcut keys | One character per action (see [Changing keys](#changing-keys)) | As in the table below |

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
not delete them, unless your administrator has switched on the site option
`clear_drafts_on_sign_out` in the server configuration (default: off). Then signing out
deletes every unsent text in this browser; **Settings → This device** says which rule
applies. A session that times out keeps them either way, so a timeout never loses a typed
justification.

## Confirmations

LogicProof asks before actions with a lasting effect and says what will happen:

- approving an analysis (the server signs a change record in your name),
- rejecting or sending back an analysis,
- changing a disposition after approval (this withdraws the approval),
- creating a release (a release cannot be deleted),
- disabling an account, granting or revoking administrator rights, unlinking single sign-on.

The dialog starts on **Cancel**. Escape also cancels.

## Keyboard shortcuts

Press `?` to see this list in the app. Shortcuts do nothing while you type in a field or
while a dialog is open, and none of them approves, rejects, releases, signs or sends
anything.

| Keys | Where | Action |
|---|---|---|
| `Ctrl` + `K` (`⌘` + `K` on a Mac) | everywhere | Command palette: search pages and actions |
| `?` | everywhere | Show the keyboard shortcuts |
| `/` | everywhere | Go to the filter or search field of the page |
| `g` then `d` / `p` / `s` / `h` | everywhere | Go to dashboard / projects / settings / help |
| `Esc` | everywhere | Close a dialog, the palette or the menu |
| `j` / `k` | analysis | Next / previous safety function or finding |
| `n` / `p` | analysis | Next / previous finding |
| `]` / `[` | analysis | Next / previous safety function |
| `e` | analysis | Evidence path of the current safety function |
| `c` | analysis | Comment on the current finding |
| `1` / `2` / `3` | analysis | Choose the first / second / third disposition of the current finding (you still save it) |
| `r` | analysis | Go to the review section |
| `n` / `p` | rendered changes | Next / previous change |
| `d` | rendered changes | Switch between side by side and stacked |
| `x` | traceability graph | Switch between graph and table |

"Current" means the card that holds the keyboard focus, for example after `n` or `]`.

Keys are matched by the character they type, so they work on German and other layouts. On
a German keyboard `[`, `]`, `/` and `?` need AltGr or Shift; that works, or change them to
letters (below).

Single-key shortcuts can interfere with speech input. Turn them off under **Settings →
Keyboard**; Tab, Enter, Escape and the command palette keep working.

### Command palette

`Ctrl` + `K` (or the **Commands** button in the top bar) opens a search box. Type part of a
page or action name; accents do not matter. Up and down arrows choose, Enter runs, Escape
closes and returns you to where you were. The palette lists the actions of the current page
(for example "Next finding" or "Go to the change path"), the main pages, and display
settings (language, colour scheme, shortcuts on or off). It never sends, approves or signs.
On an analysis, typing "trace" (German "Rückverfolgung") lists **Traceability graph of
<safety function>** for each affected safety function, in the order of the page, and
**Traceability graph of the current function** for the function card you are on (ADR-0056).

### Changing keys

**Settings → Keyboard → Shortcut keys** lists every action, where it works, its key and the
default. Type one character into a field to use it; it applies at once. If another action
on the same page already uses that character, the field says so and the key is not
changed. **Back to "…"** restores one key, **Reset shortcut keys** restores all (with Undo).
`Ctrl`/`⌘` + `K` and `Esc` cannot be changed.

## Signing in

If a field is empty or the password is wrong, the message at the top links to the field and
the field says what to fix; after a wrong password the password field is cleared. **Show
password** shows what you typed; a note appears when Caps Lock is on. **Trouble signing
in?** beside the form, and **Help** in the footer (also before you sign in), explain password
resets (an administrator sets a new password), the lock after 5 failed attempts (5 minutes)
and the session limits (30 minutes idle, 12 hours at most).

## Small screens

Below about 1000 px wide, navigation, language, theme and account controls are behind the
**Menu** button at the top right. Tables show each row as a labelled card below about
640 px. On wider screens the header row of a table that fits the page stays at the top of
the window while you scroll; a field you move to with Tab is never hidden under it.
Rendered changes are always stacked (old above new) below about 640 px; **Drawing at full
size** shows the drawing at its natural size in a scrollable area.
