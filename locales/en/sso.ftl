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
account-sso-not-linked = You can sign in with { $provider } instead of your password after you link it to this account. To link it, you confirm with your password and then sign in at { $provider } once.
account-sso-link = Link { $provider }
account-sso-no-password = This account has no local password: you sign in only with { $provider }. An administrator can set a password if you need one.
account-sso-list = Linked identities
account-sso-issuer = Issuer
account-sso-subject = Subject (identity at the provider)
account-sso-linked-at = Linked
account-sso-linked-by = Linked by
account-sso-by-self = You, with your password as proof
account-sso-by-administrator = An administrator
account-sso-by-just-in-time = Automatically at the first sign-in (account created from single sign-on)
account-sso-unlink = Remove link
account-sso-unlink-question = Remove the link to { $provider }?
account-sso-unlink-body = You can no longer sign in with { $provider } until you link it again. You keep signing in with your password. Your other sessions end; the removal is recorded in the audit log.
account-sso-unlink-ends-session = This session signed in with { $provider }, so it ends too and you are asked to sign in again.
account-sso-unlinked = The link to { $provider } was removed. Your other sessions ended.
account-sso-proof-intro = Enter your password to confirm that it is you. Then you are sent to { $provider } to sign in; the confirmation counts for one link within 5 minutes.
account-sso-proof-password = Your password
account-sso-proof-submit = Confirm and continue to { $provider }
account-sso-password-ends-link = Changing your password also removes the link to { $provider }. You can link it again afterwards.
account-sso-ended-by-password = The link to { $provider } was removed with the password change. Link it again if you still want to sign in with { $provider }.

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
users-sso-reset = Setting a new password also removes the account's single sign-on link (recorded in the audit log). The person can link it again with the new password.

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
error-sso-link-proof = Linking needs your password first, and the confirmation counts for 5 minutes. Open Account, choose the link again and enter your password.
error-sso-link-needs-password = Linking needs the account's password as proof, and this account has none. Ask your administrator.
error-sso-unlink-last-credential = This link is the only way this account can sign in, so it stays. Ask your administrator to set a password first.
error-sso-rate-limited = Too many single sign-on requests. Wait a minute and try again.
error-reauth-sso-missing = Sign in again at the identity provider before you approve.
error-reauth-sso-failed = The confirmation at the identity provider is missing, older than 5 minutes or already used. Sign in again there.
