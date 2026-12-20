# Fix Neverest IMAP Moves on OVH Through Nix

## Published Upstream Fix

- Fork: https://github.com/Mickael-Roger/neverest
- Issue: https://github.com/pimalaya/neverest/issues/35
- Pull request: https://github.com/pimalaya/neverest/pull/36
- Patch commit: `f3727940c9966ef8bc2169c56833890ed493f8ea`
- Branch: `fix/imap-move-without-move-capability`

The pull request targets current upstream master and is awaiting review. Its fallback requires a searchable, non-minted Message-ID and searches the destination before copying on retries. Automated offline checks passed; live OVH validation and Nix deployment remain pending. Current master includes breaking configuration and store changes relative to the affected October build, so backport the patch or explicitly handle those migrations before changing the Nix pin.

## Objective

Deploy a corrected Neverest build through the existing Nix configuration so that
the `ovh` account can synchronize pending message moves without requiring the
server to support the IMAP MOVE extension.

Inspect the existing packaging conventions and verify any upstream revision
before updating the dependency.

## Affected Build

```text
neverest v0.3.0
build: linux gnu x86_64
git: nix-flake-20261016160810
rev: 19cb351063753028277c86cad9546b5121f1427e
features: +msgraph +smtp +gcal +rustls-ring +imap +dav +wizard +gpeople +gmail
```

Upstream: https://github.com/pimalaya/neverest

## Observed Failure

MailTUI reports:

```text
Sync mail ovh failed: Synchronization command exited with exit status: 3
```

Running `neverest sync -a ovh` directly reveals:

```text
imap refused the move of 17334 in INBOX, so it stays in the store:
IMAP MOVE failed: BAD parse error: command not permitted with UID
```

After several rejected moves, the server closes the connection:

```text
BYE ... Zimbra IMAP4rev1 server closing connection
```

Subsequent operations fail with `IMAP server closed the connection` or
`Broken pipe (os error 32)`. The observed run ended with:

```text
Account ovh partially synchronized: 27 hunks, 25 errors, 42 warnings
```

The connection-closed errors appear to follow the rejected moves. Check whether
any remain after fixing move support.

## Confirmed Protocol Mismatch

Relevant configuration, with credentials omitted:

```toml
[accounts.ovh]
connections = 1
default = false

[accounts.ovh.imap]
server = "imaps://imap.mail.ovh.net:993"

[accounts.ovh.imap.collection]
create = true
delete = false

[accounts.ovh.imap.item]
create = true
delete = true
```

Authentication succeeds and the server lists 25 folders. The diagnostic command
`neverest --log-level trace check -a ovh` showed these capabilities after
authentication:

```text
IMAP4rev1 ACL BINARY CATENATE CHILDREN CONDSTORE ENABLE ESEARCH ESORT
I18NLEVEL=1 ID IDLE LIST-EXTENDED LIST-STATUS LITERAL+ LOGIN-REFERRALS
MULTIAPPEND NAMESPACE QRESYNC QUOTA RIGHTS=ektx SASL-IR SEARCHRES SORT
THREAD=ORDEREDSUBJECT UIDPLUS UNSELECT WITHIN XLIST INPROGRESS
```

- `MOVE` is absent.
- `IMAP4rev2` is absent.
- `UIDPLUS` is present.

Neverest must not assume this connection supports `UID MOVE`. A successful
`neverest check` does not validate moves: it tests connection, authentication,
folder listing and the configured SMTP channel.

## Relevant Upstream Code

At the affected revision:

- [src/imap/client.rs](https://github.com/pimalaya/neverest/blob/19cb351063753028277c86cad9546b5121f1427e/src/imap/client.rs)
  stores capabilities and provides checks including `supports_uid_expunge()`.
- [src/imap/backend.rs](https://github.com/pimalaya/neverest/blob/19cb351063753028277c86cad9546b5121f1427e/src/imap/backend.rs)
  implements `move_messages()`, which unconditionally calls:

```rust
self.r#move(sequence_set, target, ImapMessageMoveOptions { uid: true })?;
```

There is no capability check or fallback in that function. Inspect the underlying
IMAP library and the sync engine's bookkeeping before implementing a fallback.

## Required Fix

### Capability-Aware Moves

Use capabilities from the authenticated session. Recognize native move support
when the server advertises `MOVE` or `IMAP4rev2`, following existing capability
checking conventions. Preserve native `UID MOVE` on supported servers.

For servers without native move support, implement a safe fallback:

1. Copy the source UIDs to the destination with `UID COPY`.
2. Only after a successful copy, mark the source UIDs `\Deleted` using
   `UID STORE ... +FLAGS.SILENT (\Deleted)` or an equivalent UID-based operation.
3. Expunge only those source UIDs using targeted `UID EXPUNGE`.

Requirements:

- Check required capabilities before mutation. OVH advertises `UIDPLUS`, which
  provides targeted `UID EXPUNGE`.
- Never delete source messages whose copy failed.
- Never use unrestricted `EXPUNGE`; it could remove unrelated messages another
  client marked `\Deleted`.
- Refuse unsupported moves clearly before mutation if no safe path exists.
- Preserve permission checks and synchronization bookkeeping.

### Partial Completion and Retries

Copy-and-delete is not atomic. Account for:

- Successful copy followed by failed flag update.
- Successful copy and flag update followed by failed expunge.
- Connection loss with an uncertain command outcome.
- Retrying a pending move after partial completion.

Reuse existing reconciliation, UID mapping and durable operation tracking where
possible. Inspect how `COPYUID` results can be retained or used. Do not deploy a
naive fallback that creates another destination copy on every retry. Include
changes beyond `move_messages()` if needed for correct recovery.

### Closed Connections

Inspect handling of IMAP `BYE`, EOF and broken connections. Ensure later
operations do not blindly reuse a known-dead connection. Reuse an existing
recovery mechanism if available; otherwise report the failure clearly and
preserve pending work.

## Nix Implementation

1. Locate the Neverest flake input, package selection, overlays and overrides.
2. Identify how both the interactive shell and MailTUI obtain the executable.
3. Check for an upstream fix implementing the required behavior.
4. If one exists, review it and pin the verified revision. Otherwise, apply a
   targeted patch through the existing Nix packaging mechanism.
5. Update source hashes, Cargo dependency hashes and lock entries only as needed.
6. Build and activate using the configuration repository's normal workflow.

Do not blindly update to upstream HEAD: configuration, CLI and storage
compatibility may have changed since the pinned revision. Preserve credentials,
the source identifier and the store path.

## Validation

### Focused Automated Checks

Run formatting, linting and relevant tests for Rust changes. Cover:

- `MOVE` advertised: native `UID MOVE`.
- `IMAP4rev2` advertised: native move support recognized.
- No `MOVE`, but `UIDPLUS`: safe fallback.
- Neither safe path available: refusal before mutation.
- Copy failure: no source deletion or expunge.
- Targeted expunge: unrelated `\Deleted` messages remain intact.
- Partial completion and retry: no uncontrolled destination duplication.
- Connection closure: pending work preserved and dead connection handled.

Use a protocol fixture or test server where practical.

### Deployment Checks

Confirm the installed build:

```bash
neverest --version
```

Verify MailTUI uses the corrected build too, including absolute executable paths
and differences in `PATH` between execution environments.

Check connectivity:

```bash
neverest check -a ovh
```

Validate a move using a disposable message and verify the server-side result.
Then run:

```bash
neverest sync -a ovh
```

This command may apply existing pending moves. Verify:

- No `command not permitted with UID` errors.
- Messages reach the intended destination folders.
- Unrelated messages remain intact.
- Retries do not repeatedly copy messages.
- A subsequent synchronization converges successfully.
- MailTUI synchronization succeeds without `exit status: 3`.

## Preserve Pending Work

Do not reset or delete the store, purge pending actions, or mark failed operations
successful to hide the error. Preserve pending moves for the corrected build.

## MailTUI Context

MailTUI runs `[mail].sync_command` and reports its exit status. Its shared runner
in `src/pim_sync.rs` discards stdout and stderr with `Stdio::null()`, hiding the
detailed Neverest error. Improving diagnostics is a separate improvement; the
protocol fix belongs in Neverest.

## Deliverables

Report:

- Verified upstream revision or patch deployed.
- Nix files and dependency pins changed.
- How fallback retry handling works.
- Build and focused test results.
- Installed binary version.
- Whether live OVH validation was performed and its result.

Distinguish completed validation from checks awaiting access to the account.
