# Marathon Mail OAuth clients

Marathon's Gmail and Outlook sign-in flows use OAuth 2.0 PKCE
installed-app authentication. PKCE gives each sign-in its own proof of
possession, so an installed app's OAuth client is not a credential. It
is safe to publish in an open-source binary. Thunderbird, Evolution,
GNOME Online Accounts, Geary and K-9 Mail all do the same.

## What ships, and why none of it is confidential

- **Google: the Desktop client's ID and its secret.** Google's token
  endpoint asks for the Desktop client's secret even when the request
  carries a PKCE verifier, so the secret ships with the ID. Google
  treats installed apps as clients that cannot keep a secret: every copy
  of the app holds the same value, and anyone can read it out of the
  binary. Google's OAuth overview says of installed apps that "the
  client secret is obviously not treated as a secret"
  (https://developers.google.com/identity/protocols/oauth2), and
  Thunderbird publishes its Google client secret in its source tree.
  Having it lets someone build an app that looks like Marathon Mail on
  the consent screen. It does not give access to anyone's mail, because
  every sign-in still needs that person's consent in their browser and
  the redirect comes back to the loopback listener on their own phone.
- **Microsoft: the client ID only.** The Entra registration is a public
  client. marathon-maild never sends a secret to Microsoft, and the
  Microsoft provider has no secret setting at all.

marathon-maild sends the Google secret only to Google's token endpoint
(`https://oauth2.googleapis.com/token`): in the code exchange and in
refresh-token requests. It is never part of the browser sign-in URL.

## How the client settings resolve

marathon-maild resolves each value through a three-tier ladder. Highest
precedence first:

| Layer | Source | Used by |
|-------|--------|---------|
| 1 | Runtime env var: `MARATHON_OAUTH_GOOGLE_CLIENT_ID`, `MARATHON_OAUTH_GOOGLE_CLIENT_SECRET`, `MARATHON_OAUTH_MICROSOFT_CLIENT_ID` | Enterprise forks, per-machine overrides, an OTA drop-in |
| 2 | Compile-time embedded: `MARATHON_DEFAULT_GOOGLE_CLIENT_ID`, `MARATHON_DEFAULT_GOOGLE_CLIENT_SECRET`, `MARATHON_DEFAULT_MICROSOFT_CLIENT_ID` (set at `cargo build` time) | Marathon's own image build |
| 3 | Empty | Community forks and builds made before registration |

A provider is offered once it has a client ID. The Google secret is
optional: without it maild sends the ID alone.

For the Marathon project's own image, layer 2 is the right one. The
project owns one Google client and one Microsoft client, their values
are baked in at build time, and "Sign in with Google" and "Sign in with
Microsoft" work out of the box. Layer 1 is the override path.

### Without a client (layer 3)

`Mail1.OAuthProviders` answers empty, and Mail's Add account page shows:

- **Google** opens a guided Gmail setup with an app password. The
  servers are filled in (`imap.gmail.com:993` and `smtp.gmail.com:465`,
  both SSL), the page links to
  https://myaccount.google.com/apppasswords, and it notes that app
  passwords need 2-Step Verification. Typing an `@gmail.com` or
  `@googlemail.com` address in Other (IMAP) gives the same setup. Work
  and school Google accounts usually can't create app passwords: since
  Google turned off password sign-in for Google Workspace in 2025, OAuth
  is their only way in, so they wait for the client.
- **Microsoft** says Outlook sign-in is coming in an update.
  Outlook.com, Hotmail, Live and MSN no longer take passwords or app
  passwords over IMAP, so Mail does not offer a password form that
  cannot work, and an Outlook.com address typed into Other (IMAP) gets
  the same note. Work or school Microsoft 365 accounts whose admins
  still allow basic authentication can use Other (IMAP).
- **Other (IMAP)** works as before for every other provider.

Once a client ID arrives, the Google and Microsoft rows switch to the
browser sign-in with no app change.

## Status

**Marathon has not yet registered shipping clients.** Builds offer the
guided Gmail app-password setup and say Outlook sign-in is coming. The
project maintainer runs the playbook below once, puts the values in
`oauth-clients.env` for the image build, and OAuth ships from then on.

## Project-maintainer playbook (one-time per provider)

This section is for the project owner or a release maintainer. It does
not concern end users.

**Register with project-owned accounts, never personal ones.** Create
the Google Cloud project under a Google account (or Workspace
organisation) the Marathon project owns, and the Entra app in a tenant
the project owns, with more than one project maintainer able to sign
in. The owning account shows on the consent screen and receives
Google's verification and policy mail. A client tied to one person's
account can't be handed over without breaking every signed-in phone,
because a new client means every user signs in again.

### Google (Gmail)

Steps as of 2026-05. Google rearranges the Cloud Console periodically,
but the OAuth concepts are stable since 2018.

1. Signed in as the project's account, open
   https://console.cloud.google.com/ and create a project named
   `Marathon Mail`.
2. *APIs & Services → Library → Gmail API → Enable*. No other API is
   needed; do not enable Drive / Calendar / Analytics.
3. *APIs & Services → OAuth consent screen*:
   - User type: **External**
   - App name: `Marathon Mail`
   - User support email: a project mailing list address
   - Logo: use the Marathon mark at `docs/brand/assets/png/marathon-mark-128.png`
   - Authorised domains: leave empty (installed-app, no web origins)
   - Scopes (added on the next step):
     - `https://mail.google.com/`: full IMAP and SMTP access via XOAUTH2
     - `https://www.googleapis.com/auth/userinfo.email`: the userinfo
       endpoint, to fill in the account's address
   - Test users: add the maintainers' accounts while the app is in
     **Testing** status. Submit for verification when shipping wider
     than the test-user list. Expect a security review for the
     `mail.google.com` scope (1–4 weeks typical).
4. *APIs & Services → Credentials → Create credentials → OAuth client
   ID*:
   - Application type: **Desktop app**
   - Name: `Marathon Mail (Linux)`
   - Copy the **Client ID** (looks like
     `842XXXXX-XXXXX.apps.googleusercontent.com`) and the **Client
     secret** (starts `GOCSPX-`). Both ship; see above for why the
     secret is not confidential.

### Microsoft (Outlook / Office 365 / Microsoft 365)

Steps as of 2026-05 against Microsoft Entra (formerly Azure AD).

1. Signed in to the project's tenant, open https://entra.microsoft.com/
   → *Identity → Applications → App registrations → New registration*.
   - Name: `Marathon Mail`
   - Supported account types: **Accounts in any organisational
     directory and personal Microsoft accounts**, so Outlook.com works
     alongside work and school accounts.
   - Redirect URI: leave blank now; add in step 3.
2. Note the *Application (client) ID*: that's the value for
   `MARATHON_DEFAULT_MICROSOFT_CLIENT_ID`.
3. *Authentication → Add a platform → Mobile and desktop applications*
   → tick the `http://localhost` redirect URI. (Marathon's loopback
   binds to `127.0.0.1:<random>`; Microsoft accepts `http://localhost`
   without a port for desktop clients.)
4. Set *Allow public client flows* to **Yes** on the same Authentication
   blade. Do not create a client secret: Marathon sends none to
   Microsoft.
5. *API permissions → Add a permission → Microsoft Graph → Delegated*:
   - `IMAP.AccessAsUser.All`
   - `SMTP.Send`
   - `User.Read`
   - `offline_access`
   For a personal-account-only build, *Grant admin consent* is not
   required. For a tenant-shipped build, it is.

## Baking the clients into Marathon's image

Copy `crates/marathon-maild/oauth-clients.env.example` to
`oauth-clients.env` beside it (gitignored) and fill in
`MARATHON_DEFAULT_GOOGLE_CLIENT_ID`, `MARATHON_DEFAULT_GOOGLE_CLIENT_SECRET`
and `MARATHON_DEFAULT_MICROSOFT_CLIENT_ID`.
`scripts/qemu/lib/build-marathon-shell-apk.sh` passes them into the
marathon-shell build, where `option_env!` in
`crates/marathon-maild/src/oauth.rs` bakes them into marathon-maild.

Check on a device: `busctl --user call org.marathonos.Mail
/org/marathonos/Shell/Mail org.marathonos.Shell.Mail1 OAuthProviders`
lists `gmail` and `outlook` once their IDs are baked in.

## Forks / enterprise overrides

The runtime variables in marathon-maild's environment win over the
baked values, no rebuild needed:

```ini
# /etc/systemd/user/marathon-maild.service.d/override.conf
[Service]
Environment=MARATHON_OAUTH_GOOGLE_CLIENT_ID=...
Environment=MARATHON_OAUTH_GOOGLE_CLIENT_SECRET=...
Environment=MARATHON_OAUTH_MICROSOFT_CLIENT_ID=...
```
