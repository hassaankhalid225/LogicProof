# Single sign-on

This page explains how to sign in to LogicProof with your organisation's identity provider,
how an account is approved and linked, and how you confirm an approval when you signed in
this way. The set-up for administrators of the server is in `deploy/README.md`
(§ Single sign-on). Background: ADR-0041 (`docs/decisions/ADR-0041-oidc-single-sign-on.md`).

Single sign-on is optional. When the server has it, the sign-in page shows
**Sign in with <provider>** above the username and password form. Local accounts keep working
in every case.

## Signing in for the first time

1. Select **Sign in with <provider>**. Your browser goes to the identity provider; sign in
   there as usual.
2. Back in LogicProof:
   - If your account is linked, you are signed in.
   - If not, the page says that **an administrator must create or approve your account**.
     Your sign-in is recorded as a request. Ask your LogicProof administrator.
   - Some sites let the first sign-in create an account at once ("just-in-time"). It has no
     roles: an administrator still grants your roles on the projects.

LogicProof identifies you by the identity provider's issuer and your subject identifier, not
by your e-mail address or name. Roles always come from LogicProof, never from the identity
provider's groups.

## Linking an existing account

If you already have a LogicProof account with a password:

1. Sign in with your username and password.
2. Open your account page (**Account** in the top bar). Under **Single sign-on**, select
   **Link <provider>**, enter your password and select **Confirm and continue to
   <provider>**. Then sign in at the provider.
3. The page confirms that single sign-on is linked and lists the linked identity: issuer,
   subject, when it was linked and by whom. From then on you can use either way to sign in.

The password is asked for so that someone who only has your signed-in browser (an unlocked
PC, a copied session cookie) cannot link their own provider identity to your account (ADR-0056;
internal review OIDC-R-08). The confirmation counts for one link within 5 minutes; wrong
passwords count towards the sign-in lockout. A link started without it (for example an old
bookmark of the provider page) is refused with "Linking needs your password first".

An identity can be linked to one account only, and an account has at most one link.

**Removing a link.** **Remove link** on the account page removes it after a confirmation; your
other sessions end, and a session you signed in to with that link ends too. An account
without a password keeps its only link (ask your administrator to set a password first).

**A password change removes the link.** Changing your password, or an administrator setting a
new one, removes the account's link, because a link made by someone with your old password
should not outlive it. Link the provider again afterwards if you still want it. Each removal
is in the audit log (`sso.unlink`, with `self`, `administrator`, `password-change` or
`password-reset`).

## Approving with single sign-on

An approval needs a fresh confirmation of who you are. If you signed in with a password, you
enter your password in the approval form, as before. If you signed in with the identity
provider:

1. Fill in the reason and confirm the approval statement.
2. Under **Confirm your identity**, select **Sign in again at <provider>**. A new tab opens and
   the provider asks you to sign in again, even if you are still signed in there.
3. After the sign-in the new tab says that your identity was confirmed. Close it and return
   to the approval form; within a few seconds it shows **Confirmed at <provider>** (or select
   **Check again**).
4. Select **Approve impact analysis** within 5 minutes.

The confirmation counts for one approval. It is refused if it is older than 5 minutes, if
someone else signed in at the provider, or if the provider did not ask you to sign in again.
Your password is not used for a session that you started with single sign-on.

The signed approval records how you confirmed (`reauthentication: oidc`). The audit log
records each sign-in, link and confirmation with the issuer and a hash of your subject
identifier; it never contains a token or a password.

## Signing out

**Sign out** ends your LogicProof session. If the identity provider supports it, your browser
then continues to the provider's sign-out page.

## For administrators

- **Users** page, **Single sign-on requests**: each request shows the identity (issuer and
  subject) and the provider's hints (name, username, e-mail address). Hints are not checked;
  decide on the identity. **Create account** makes an account without a password and without
  roles, linked to that identity; grant its roles on the project pages. **Dismiss request**
  removes it. Both are in the audit log.
- Creating an account from a request counts like setting its password in the four-eyes
  check: you cannot be in control of both the author's and the approver's account of the same
  approval.
- **Remove single sign-on link** on the Users page unlinks an account and ends its single
  sign-on sessions. An account without a password cannot sign in until it is linked again
  or you set a password.
- **Reset a password** on the Users page also removes the account's link (audited as
  `sso.unlink`, `password-reset`); the person links it again with the new password.
- **Rate limits** (ADR-0056). The anonymous single sign-on routes are limited in each server
  process: sign-in starts (`GET /api/v1/sso/login`, `purpose=login`) and callbacks that match
  no pending sign-in. Default: per client address 10 at once, then 10 per minute; all
  addresses together 300 at once, then 600 per minute. An IPv6 address counts by its /64
  prefix. Over the limit, the server answers `429 sso.rate-limited` with `Retry-After`. A
  browser that navigated there (the "Sign in with …" button) gets a short page in English or
  German (by the browser's language setting) that says how many seconds to wait and links
  back to the sign-in page; scripts and API clients get the problem JSON (ADR-0062). Link and
  re-authentication starts (they need a session) and the callback of a pending sign-in are
  not limited, so a flood cannot block an approver. Together the limits keep the table of
  pending sign-ins (10 000, 10 minutes each) from filling, so a flood cannot push out a
  sign-in already under way. Settings in `server.json`:

  ```json
  "rate_limit": {
    "sso_start_per_source": { "burst": 10, "per_minute": 10 },
    "sso_start_global": { "burst": 300, "per_minute": 600 },
    "sso_callback_per_source": { "burst": 10, "per_minute": 10 },
    "sso_callback_global": { "burst": 300, "per_minute": 600 },
    "trusted_proxies": ["127.0.0.1"]
  }
  ```

  `sso_start_global` must keep `burst + 10 × per_minute` below 10 000 (checked at start).
  Behind a reverse proxy, list its address in `trusted_proxies`: the server then counts the
  right-most `X-Forwarded-For` address that is not a listed proxy. Without it, every request
  comes from the proxy's address and shares one per-address allowance. With several server
  processes (PostgreSQL store), each process counts on its own: the allowance a client gets
  is the per-process allowance times the number of processes it reaches. The password sign-in
  is not rate limited by the server (the failed-login lockout applies); a limit in the
  reverse proxy is still recommended for both.
- **Start-up warnings** (ADR-0062). With single sign-on configured, the server log says at
  start-up when the client addresses are probably not what you meant; the server starts
  anyway:
  - `warning: rate_limit.trusted_proxies is empty although a reverse proxy is in front …`:
    `behind_tls` is `true` (or `bind` is not loopback) and no proxy is listed. Every sign-in
    then counts for the proxy's address, so 10 sign-ins at once and 10 per minute are shared
    by the whole site. List the address the proxy connects from (`127.0.0.1` for a proxy on
    the same host), and make the proxy append the client address to `X-Forwarded-For`
    (nginx: `proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;`, see the
    operator guide `deploy/README.md`).
  - `warning: rate_limit.trusted_proxies lists <addresses> that cannot connect to bind …`:
    for example `192.0.2.10` with `bind` `127.0.0.1:8080` (only local programs can connect),
    or `127.0.0.1` with `bind` on a network address. Those entries have no effect.

## Messages

| Message | What to do |
|---|---|
| An administrator must create or approve your account | Ask your LogicProof administrator. |
| The sign-in could not be matched to this browser or took too long | Start again from the LogicProof sign-in page, in the same browser, within 10 minutes. |
| The identity provider's answer failed the checks | Your administrator finds the reason in the audit log (`sso.refused`). |
| The identity provider did not ask you to sign in again | The provider ignored the request for a new sign-in. Your administrator may need to change the provider's settings. |
| You signed in at the identity provider as someone else | Sign in at the provider with your own account. |
| The identity provider could not be reached | Try again later; tell your administrator if it persists. |
| Linking needs your password first | Open **Account**, select **Link <provider>** again and enter your password. |
| Linking needs the account's password as proof, and this account has none | Ask your administrator to set a password, or to link the account. |
| This link is the only way this account can sign in | Ask your administrator to set a password before you remove the link. |
| Too many sign-in attempts (`sso.rate-limited`) | Wait the number of seconds the page names, then select **Back to sign-in** and start again. If the page says the server received too many requests, or it happens to many people, tell your administrator: they find `single sign-on rate limit` in the server log, and a start-up warning if `rate_limit.trusted_proxies` is missing. |
