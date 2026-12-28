# PeriHub's GitHub App (Send to GitHub)

**Send to GitHub** publishes a report on `hex-dump/perihub` in the user's name. Reports are public.
Sign in with the GitHub device flow by entering the short code at <https://github.com/login/device>.
The app receives a user token. Configuring a device still works without an account.

PeriHub checks the repository for the device before publishing. It can comment on an existing
issue even if another user opened it. If the device has no matching issue, it creates one.
The lookup prefers an open issue and can reuse a closed issue that accepts comments.
An exact retail name can span connections. For a name that differs by a transport suffix,
the app also requires a matching device ID and excludes shared receivers and known OEM IDs.
Ambiguous or locked matches stop the submission. A failed lookup must stop the submission. Check the issue link in the receipt to see the result.

The backend is in `app/src-tauri/src/github.rs`. The client uses `app/src/lib/githubSend.ts`
and `app/src/components/GithubSend.svelte`. A build without a configured client ID cannot submit reports.

## What the app can do

- It is installed **only on `hex-dump/perihub`**, with **Issues: Read and write** (and **Metadata: Read-only**, which
  GitHub adds to every app). A user token can do no more than both the app and the user can: read issues, open issues and post comments there.
- PeriHub also asks for the token restricted to that one repository (`repository_id` 1423676290).
- No webhook, no client secret in PeriHub, no other permission, no email address.
- Labels cannot be set through the API by someone without push access ("silently dropped"), so the issue goes
  without them; the triage bot labels it from the issue's headings (and from the machine-readable block).

## Register it (maintainer, once)

1. GitHub → your avatar → **Settings** → **Developer settings** → **GitHub Apps** → **New GitHub App**.
2. **GitHub App name**: `PeriHub` (or `PeriHub reports` if taken; at most 34 characters, unique on GitHub).
3. **Description** (optional, shown when authorizing): "Sends PeriHub test reports and device requests to
   hex-dump/perihub as issues in your name."
4. **Homepage URL**: `https://perihub.eu`.
5. **Callback URL**: leave empty (the device flow does not use it).
6. **Expire user authorization tokens**: leave it **ticked** (GitHub's recommendation). Tokens then last 8 hours
   and PeriHub renews them with the refresh token (6 months), without a client secret: GitHub's page "Refreshing
   user access tokens" says `client_secret` is "Required unless the user access token was generated using the device
   flow". If the refresh token is refused, PeriHub asks the user to type a new code.
7. **Request user authorization (OAuth) during installation**: leave unticked.
8. **Enable Device Flow**: **tick it** (without it GitHub answers `device_flow_disabled`).
9. **Setup URL**, **Redirect on update**: leave empty.
10. **Webhook** → **Active**: **untick it** (no webhook URL, no secret, no events).
11. **Permissions** → **Repository permissions** → **Issues**: **Read and write**. Leave everything else at
    **No access** (Metadata stays Read-only, as GitHub requires). No organization or account permissions.
12. **Where can this GitHub App be installed?**: **Only on this account**.
13. **Create GitHub App**. Do **not** generate a client secret or a private key: PeriHub needs neither.
14. On the app's page: **Install App** → the `hex-dump` account → **Only select repositories** → `perihub` → **Install**.

## Put the client id in PeriHub

The app's page shows **Client ID** (it starts with `Iv23`; it is not the App ID). It is public: it identifies the
app and gives nothing without a user typing a code.

- In `app/src-tauri/src/github.rs`, in the constant `CLIENT_ID` (leave `PLACEHOLDER_CLIENT_ID` as it is), change

  ```rust
  None => PLACEHOLDER_CLIENT_ID,
  ```

  to

  ```rust
  None => "Iv23li…",
  ```

- Or, for a build only, without changing the source: `PERIHUB_GITHUB_CLIENT_ID=Iv23li… npm run tauri build`
  (read at compile time with `option_env!`).

With the placeholder, `github_status` says `configured: false` and the interface reports that submission is unavailable.

## For users

- The token is kept in the system's keyring (Secret Service on Linux: GNOME Keyring, KWallet; Credential Manager on
  Windows), under `io.github.hex_dump.perihub` / `github`; never in a file, a log line or a report. If the keyring
  cannot be reached, it is kept in memory until PeriHub quits.
- **Settings → Problems & logs → Sign out of GitHub** deletes it. To revoke PeriHub's access on GitHub too:
  <https://github.com/settings/applications> (Authorized GitHub Apps).
- The Flatpak needs `--share=network` and `--talk-name=org.freedesktop.secrets` for this
  (`packaging/flatpak/io.github.hex_dump.perihub.yml`).

## Checked in GitHub's documentation (2026-12-12)

- [Generating a user access token for a GitHub App](https://docs.github.com/en/apps/creating-github-apps/authenticating-with-a-github-app/generating-a-user-access-token-for-a-github-app):
  device flow endpoints and errors (`authorization_pending`, `slow_down` +5 s with the new `interval` in the
  answer, `expired_token`, `access_denied`, `incorrect_device_code`, `incorrect_client_credentials`,
  `device_flow_disabled`, `unsupported_grant_type`), `expires_in` 28800, `refresh_token_expires_in` 15897600,
  the optional `repository_id`.
- [Refreshing user access tokens](https://docs.github.com/en/apps/creating-github-apps/authenticating-with-a-github-app/refreshing-user-access-tokens):
  no client secret for tokens from the device flow; `bad_refresh_token` means a new sign-in.
- [Registering a GitHub App](https://docs.github.com/en/apps/creating-github-apps/registering-a-github-app/registering-a-github-app):
  the fields above.
- [REST: Create an issue](https://docs.github.com/en/rest/issues/issues#create-an-issue): 201, 403, 404, 410
  (issues disabled), 422 (validation failed or spammed), 503; `X-GitHub-Api-Version: 2026-03-10`.
