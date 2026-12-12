# Kasnak accounts, sync and sharing: proposal (PLAN.md D-74)

Status: **proposal, waiting for the owner's choices** (marked ❓ below). Nothing is built yet.

The owner chose Kasnak accounts with a Kasnak server (2026-12-12), and the code moves to
AGPL-3.0-or-later (D-02). Under the AGPL the server software is open source too: anyone who runs a
changed copy as a service must publish their changes.

## What users get

- **Optional account.** Kasnak keeps working fully without one: open, edit, save, export, library.
  An account adds the features below; nothing existing moves behind a sign-in.
- **Sync.**
  - Designs: everything in a "Kasnak Cloud" folder.
  - User assets: user thread charts, machine and hoop profiles, templates, elements, fonts the
    user converted.
  - Settings.
  These follow the user to every computer and to the web edition.
- **Share links.** A link shows a preview image, size, stitches, colours and time, and lets the
  viewer download the design (.kas or a machine format). Optional expiry and password. Each
  link can be revoked.
- **The web edition** can open and save cloud designs. Then an iPad with the web edition also
  works with your designs, before a native iPad app exists (D-76).

## How it works

- **Desktop: offline first.** The desktop syncs a local folder, `Documents\Kasnak Cloud`, that the
  design library watches like any other folder (D-52, D-73). Work goes on without a connection,
  and changes upload when it returns.
- **Conflicts.** The same design changed on two computers is never merged silently: the second
  copy is kept as "<name> (conflict, <computer>, <date>).kas".
- **Server.** Rust (axum), the same language as the engine. It renders share-page previews with
  `kasnak-render`.
  - PostgreSQL holds accounts, file metadata, versions and share links.
  - S3-compatible object storage holds the design files, with versions kept for 30 days.
- **Sign-in.** Email magic link, so we store no passwords; passkeys come later. Sessions use
  short-lived tokens. The desktop keeps its refresh token in the OS keychain, as it already does
  for AI provider keys.
- **Privacy** (D-29 spirit, KVKK and GDPR):
  - data is hosted in the EU;
  - no analytics or tracking;
  - users can download all their data;
  - deleting an account removes it from the server within 30 days, and from backups within 90;
  - the privacy policy and terms are on the website before launch.

## Phases

| Phase | Delivers |
|---|---|
| C1 | Accounts (magic link), desktop folder sync, web open/save, data export, account deletion |
| C2 | Share links with server-rendered previews |
| C3 | Sync of user assets and settings |
| C4 | (later) Shared folders between accounts, comments |

## Owner choices needed ❓

1. **Hosting** (monthly cost; recommendation first):
   - **(a) Recommended:** a small EU virtual server (around €5–10 a month at the start) plus
     S3-compatible object storage (around €0–5 a month at the start).
   - (b) A managed back-end service: faster to start, but it ties Kasnak to one vendor.
   - (c) Your own server at home: not recommended for a public service. It exposes your home
     network, and an outage takes everyone's sync down.
2. **Domain:** register `kasnak.org`. This is open question Q-03 and is needed for the server,
   the share links and sign-in emails.
3. **Sign-in email sender:** a transactional email service; free tiers cover the start.
4. **Who runs it:** backups (daily, kept for 30 days, tested monthly), updates and an on-call
   contact for outages.
5. **Legal:** the privacy policy and terms of use (KVKK and GDPR), plus a published contact
   address.

Once these are chosen, C1 is planned as a wave in PLAN.md: contracts first, then server, desktop
and web.
