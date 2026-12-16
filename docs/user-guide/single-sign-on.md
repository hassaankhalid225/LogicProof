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
2. Open your account page (**Password** in the top bar). Under **Single sign-on**, select **Link <provider>** and sign in at the
   provider.
3. The page confirms that single sign-on is linked. From then on you can use either way to
   sign in.

An identity can be linked to one account only.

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

## Messages

| Message | What to do |
|---|---|
| An administrator must create or approve your account | Ask your LogicProof administrator. |
| The sign-in could not be matched to this browser or took too long | Start again from the LogicProof sign-in page, in the same browser, within 10 minutes. |
| The identity provider's answer failed the checks | Your administrator finds the reason in the audit log (`sso.refused`). |
| The identity provider did not ask you to sign in again | The provider ignored the request for a new sign-in. Your administrator may need to change the provider's settings. |
| You signed in at the identity provider as someone else | Sign in at the provider with your own account. |
| The identity provider could not be reached | Try again later; tell your administrator if it persists. |
