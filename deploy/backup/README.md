# LogicProof backup and restore (operator procedure)

PRD FR-084: after a restore to a new host, all snapshots, records and the audit log are present
and audit-chain verification passes. NFR-042: recovery point objective (RPO) of at most 24 hours
by default, which means one successful backup per day. These tools are in the bundle under
`/opt/logicproof/current/backup/` and in the source tree under `deploy/backup/`.

| File | Purpose |
|---|---|
| `lp-backup.sh` | Takes a consistent backup while the server runs, verifies it, then writes the archive |
| `lp-restore.sh` | Checks an archive and restores it onto this host (service stopped) |
| `backup-check.py` | Shared checks (Python 3 standard library only) |
| `logicproof-backup.service`, `logicproof-backup.timer` | Daily backup at about 02:17 |

Requirements: `python3` (RHEL 9: `dnf install python3`; Debian and Ubuntu ship it), GNU `tar`,
`sha256sum`. Both scripts make no network connection.

## What a backup holds

One archive `logicproof-backup-<UTC time>-seq<n>.tar.gz` (mode 0600) and its `.sha256` file.
`<n>` is the audit-log sequence number of the newest entry in the backup.

- `data/`: `state.json` and `state.seal` (users, projects, analyses, decisions),
  `audit.log` and `audit.checkpoint`, `objects/` (content-addressed analysis results, signed
  change records, approval statements, release registers, logic files and packs). Not
  `spool/`: it only holds running jobs. With `store.cas_dir` set (an object store outside
  the data folder, ADR-0051) `lp-backup.sh` reads `objects/` from there; the archive holds
  them under `data/objects/` either way, and `lp-restore.sh` puts them back into the
  `store.cas_dir` of the host it restores on (the objects there are moved aside first).
- `etc/`: `server.json` and `keys/server.key` + `server.pub`. **The archive contains the
  private signing key.** Treat it like the key: encrypt it (for example with your backup
  system or `gpg --encrypt`) and keep copies off the host.
- **Not included:** files that `server.json` only points to outside `/etc/logicproof/keys`,
  such as the single sign-on client secret and CA files (`sso` section, ADR-0041) or a TLS
  proxy's certificates. Keep them with your identity-provider registration; after a restore
  on a new host, put them back at the paths `server.json` names. The start check runs
  without the `sso` section, so it never contacts the identity provider.
- `MANIFEST.json` (schema `logicproof.backup/1`): the SHA-256 of every file, the audit head
  (sequence number and entry hash), the state hash and the object counts.
- `checks/`: the output of the verification steps below, for your records.

## Why the backup is consistent without stopping the server

The server appends an audit entry, then writes the new state and a signed **seal** that names
the state's SHA-256 and the newest audit entry. `lp-backup.sh` copies the checkpoint, the
seal, the state and then the log, and checks that the seal names the **last** copied log entry
and the copied state. If someone acted during the copy (a sign-in is enough), the check fails
and the copy is taken again (`--retries`, default 10). Objects never change once written, so
they are copied last. The result is a data folder that `lp-server` accepts under every
start-up rule, without `lp-server reseal`.

## Verification of every backup

A backup is written only when all of these pass (otherwise exit code 1 and the reason):

1. the snapshot is consistent (above);
2. every object file matches its SHA-256 name, and every object the state names is present;
3. `logicproof audit verify` with the backed-up public key: hash chain, signed checkpoint,
   and `--expect-head` of the sealed head;
4. **start check:** `lp-server` is started on a scratch copy (loopback, a free port chosen by
   the kernel, no checkpoint copy folder, no analysis) and must accept it: seal signature,
   state equal to the sealed state at the log head, checkpoint. It is then stopped and the
   copy deleted.

The last line names the head, for your change log:
`lp-backup: OK <archive> (<size>); head seq <n> entry_hash <hash>; sha256 <hash>`.
Keep that line outside the host (it plays the role of the journal head described in
`deploy/README.md`, "Logs").

## Daily backups (RPO <= 24 h)

As root:

```sh
install -d -o logicproof -g logicproof -m 0700 /var/backups/logicproof   # ideally another disk
install -m 0644 /opt/logicproof/current/backup/logicproof-backup.service \
    /opt/logicproof/current/backup/logicproof-backup.timer /etc/systemd/system/
systemctl daemon-reload
systemctl enable --now logicproof-backup.timer
systemctl start logicproof-backup.service       # first backup now
journalctl -u logicproof-backup -n 20
```

The service keeps the newest 14 archives (`--keep 14`; edit with `systemctl edit
logicproof-backup.service`). Copy each new archive off the host with your backup system; the
destination folder on the same host does not protect against losing the host. The RPO holds
only if the daily run succeeds: alert on a failed `logicproof-backup.service` (for example
`systemctl --failed`, or your monitoring of the journal).

By hand (as the service user, server running): 

```sh
sudo -u logicproof /opt/logicproof/current/backup/lp-backup.sh --dest /var/backups/logicproof
```

## Restore (same host or a new host)

1. Install the **same LogicProof version** as the backup (`install.sh`; `MANIFEST.json`
   names the version in `tool`). A newer version may need its upgrade steps afterwards
   (`deploy/README.md`, "Upgrade").
2. Stop the service: `sudo systemctl stop logicproof`.
3. Restore:

   ```sh
   sudo /opt/logicproof/current/backup/lp-restore.sh --archive /path/logicproof-backup-....tar.gz
   ```

   It checks the archive's SHA-256 and `MANIFEST.json`, refuses archives with links or `..`
   paths, runs checks 1 to 4 on the backup, moves the current data folder and keys aside
   (`*.before-restore-<time>`; nothing is deleted), puts the backup in place with the right
   owners and modes, and runs `logicproof audit verify` again on the restored folder. The
   host's `server.json` is kept; the backed-up one is saved as `server.json.from-backup` so
   you can compare paths and settings.
4. If `audit_checkpoint_copy` is configured and holds a newer checkpoint than the backup,
   the script says so: the restore cut the audit log, and `lp-server` refuses to start.
   Record the restore in your change management, move that checkpoint file aside (keep it),
   then continue.
5. Start the service: `sudo systemctl start logicproof`, and check `journalctl -u
   logicproof` for `listening on` and the sandbox status.
6. Record in your change management: the archive name, the head line, and that entries after
   the backup time are lost (they are not in the restored audit log).

Test a restore at least once before relying on the backups (the repository's
`deploy/backup/backup-restore-test.sh` does this on a test install).

## Limits

- The backup is as trustworthy as the host at backup time: someone with the signing key can
  produce a consistent forged data folder (RR-2, `docs/security/M8_SECURITY_REVIEW.md`). Keep
  the head lines and archives where the host cannot rewrite them.
- Restoring an older backup over a newer data folder removes later audit entries from the
  live log. They stay in the folder moved aside and in later archives.
- These scripts back up and restore the **file store** only. With `store.kind: postgres` they
  stop with a message; back up the database, the object store folder and the signing key as
  described in `docs/user-guide/postgresql-store.md` (Backup). An S3 object store is not
  supported in this version (`docs/legal/OPEN_QUESTIONS.md` L-47).
- `deploy/backup/backup-restore-test.sh` runs with the objects in `store.cas_dir`
  (default) and, with `LP_BACKUP_TEST_LAYOUT=plain`, in the data folder.
