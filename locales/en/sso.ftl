# LogicProof web app — English: single sign-on (OpenID Connect, ADR-0041). Loaded after
# web.ftl; keys must exist in every locale (NFR-070).
# Wording rules: POLICIES_DRAFT §6 (flags, suggests, evidence; never certifies or guarantees).

## Sign-in page

login-sso = Sign in with { $provider }
login-sso-or = or sign in with a local account
login-sso-help = You are sent to { $provider } and back. Your administrator must have created or approved your account first.

## Notices after a round trip to the identity provider

sso-notice-linked = Single sign-on with { $provider } is now linked to your account.
sso-notice-reauth-ok = Your identity was confirmed at { $provider }. Return to the tab with the approval form to finish the approval; you can close this tab.
sso-notice-dismiss = Dismiss
sso-provider-fallback = your identity provider

## Account page

account-sso-heading = Single sign-on
account-sso-linked = Single sign-on with { $provider } is linked to this account.
account-sso-not-linked = You can sign in with { $provider } instead of your password after you link it to this account. You sign in at { $provider } once to link it.
account-sso-link = Link { $provider }
account-sso-no-password = This account has no local password: you sign in only with { $provider }. An administrator can set a password if you need one.

## Approval with single sign-on (re-authentication at the provider)

approve-sso-heading = Confirm your identity
approve-sso-help = Sign in again at { $provider } in a new tab. The confirmation counts for one approval within 5 minutes. A password is not used for this session.
approve-sso-confirm = Sign in again at { $provider }
approve-sso-new-tab = (opens in a new tab)
approve-sso-waiting = Not confirmed yet. After you have signed in at { $provider }, this form notices it within a few seconds.
approve-sso-fresh = Confirmed at { $provider }. Approve within 5 minutes.
approve-sso-check = Check again

## Administration: sign-in requests and links

users-sso-requests-heading = Single sign-on requests
users-sso-requests-intro = People who signed in at { $provider } without a linked account. Create an account to let them in (it has no roles until you grant them), or dismiss the request. The provider's name and username are only hints; the identity is the issuer and subject.
users-sso-requests-none = No open requests.
col-sso-subject = Identity (issuer, subject)
col-sso-hints = Provider hints
col-sso-last = Last attempt
col-sso-attempts = Attempts
users-sso-username = Username for the new account
users-sso-display-name = Display name for the new account
users-sso-create = Create account
users-sso-dismiss = Dismiss request
users-sso-created = Account { $username } created and linked. Grant its roles on the project pages.
users-sso-dismissed = Request dismissed.
users-sso-linked = linked to single sign-on
users-sso-unlink = Remove single sign-on link
users-sso-unlinked = The single sign-on link of { $username } was removed; its single sign-on sessions ended.

## Error codes (lp-server single sign-on routes)

error-sso-not-configured = Single sign-on is not configured on this server.
error-sso-unavailable = The identity provider could not be reached or answered with an error. Try again later or ask your administrator.
error-sso-state = The sign-in could not be matched to this browser or took too long. Start again.
error-sso-token = The identity provider did not complete the sign-in. Start again or ask your administrator.
error-sso-id-token = The identity provider's answer failed the checks and was refused. Your administrator can find the reason in the audit log.
error-sso-reauth-stale = The identity provider did not ask you to sign in again. Your administrator may need to change the provider's settings.
error-sso-denied = The sign-in was cancelled or refused at the identity provider.
error-sso-pending = Your sign-in was recorded. An administrator must create or approve your account before you can use LogicProof.
error-sso-refused = This account cannot sign in. Ask your administrator.
error-sso-link-taken = This identity is already linked to another account.
error-sso-already-linked = Single sign-on is already linked to this account.
error-sso-reauth-other-user = You signed in at the identity provider as someone else. Sign in there as yourself.
error-sso-reauth-not-sso = This session signed in with a password; confirm the approval with your password.
error-sso-request-not-found = This sign-in request no longer exists.
error-sso-not-linked = This account has no single sign-on link.
error-reauth-sso-missing = Sign in again at the identity provider before you approve.
error-reauth-sso-failed = The confirmation at the identity provider is missing, older than 5 minutes or already used. Sign in again there.
