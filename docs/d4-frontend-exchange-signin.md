# D4 frontend production Exchange sign-in — implementation handoff

Status: frontend implemented and stable for serial verification, 2026-12-09.
Owner: desktop UI. Scope: `apps/desktop/ui` only. Rust, native credential
storage and provider settings are outside this change; the native contract is
[`d4-exchange-signin-contract.md`](d4-exchange-signin-contract.md).

## Non-negotiable rule

Credentials never enter the webview or JavaScript. PLAN-platform.md §5.1 and §8
require that the webview receives only non-secret account metadata, and §6.2
keeps credentials in the OS keychain/SSPI path. Therefore:

- There is **no password input** in the production sign-in form.
- No credential is put in a `MailRequest`, `localStorage`, `sessionStorage`, a
  URL, a log or a mock fixture.
- The native runtime loads the NTLM password from the OS keychain itself and
  returns only the resulting `Account` and `SyncState`.

## UI behaviour

Onboarding step 2 has an explicit connection choice:

- **Production Exchange** — non-secret fields only: mailbox address, EWS server
  URL, username, and optional domain. The primary action is **Sign in**. A
  short notice says the password is handled by the OS and is never typed into
  the app. NTLM is the only production method in this build.
- **Local mock** — the existing demo flow is preserved: loopback endpoint and
  **Connect demo**, which calls `connect_mock`.

Production requires HTTPS. The native network layer uses its system-proxy
configuration; the form does not expose a per-account proxy setting.

When Production Exchange is selected, the cloud AI choices are not offered in
the native build (there is no Cloud tool in this pass). The mock/browser demo
keeps those choices. Provider setup is likewise labeled unavailable in native
instead of presenting cloud providers the runtime cannot use.

## IPC contract (matches the native contract)

The frontend sends:

```ts
{ op: 'discover_account', email: string }   // alias: discover_exchange
```

and then:

```ts
{ op: 'connect_exchange',
  endpoint: string;   // https://.../EWS/Exchange.asmx
  username: string;   // DOMAIN\user, user@domain or bare name
  domain?: string;    // optional NetBIOS domain when not in username
  mailbox?: string    // SMTP address
}
```

Removed from the old draft: `password`, `sign_in` and `method`. No replacement
secret field is added. `connect_exchange` rejects unknown fields, including any
password field.

Response:

```ts
{ status: 'ok', accountId, inboxId, encrypted, serverVersion,
  account: Account, sync: SyncState }
```

The account may connect successfully while `sync.status` is `'error'`. The UI
shows that message on the first-sync step and does not fake a 1,204-item
progress bar. It offers **Continue** so the user can reach the mail view;
Settings remains the place to retry sync.

`connect_mock` is unchanged, loopback-only, and remains the demo path.

## Final credential setup mode (confirmed)

- The production form collects only mailbox, endpoint, username and optional
  domain.
- Native resolves the password from the OS keychain (service `mail-agent/ews`,
  account `<accountId>/password`) before activating the mailbox.
- No credential IPC, no password-bearing draft op, no secret returned to the
  webview.
- Local mock remains a separate explicit path for native smoke compatibility.

## Files

- `apps/desktop/ui/src/components/onboarding/onboarding-view.tsx`
- `apps/desktop/ui/src/api/types.ts`
- `apps/desktop/ui/src/api/mock.ts`
- `apps/desktop/ui/src/lib/account-setup.ts`
- `apps/desktop/ui/tests/account-setup.test.ts`
- `apps/desktop/ui/tests/user-flow.test.tsx`
- `apps/desktop/ui/src/i18n/dictionary.ts`
- `apps/desktop/CONTRACT.md`
