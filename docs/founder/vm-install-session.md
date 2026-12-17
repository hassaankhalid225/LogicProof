# VM install session: one-page checklist (ADR-0030 condition 1)

**What it is for:** show that the offline bundle installs on a real, clean Linux VM with the
distribution's own kernel, by following the operator guide, in under 30 minutes from copying
the archive to the first verified change record. Containers already pass
(`deploy/CLEAN_VM_RUNBOOK.md` §4); the VM adds the stock kernel, which decides how many
Landlock sandbox layers are available.

**Who:** the founder or anyone who can create VMs (IT colleague, hosting account). No
LogicProof knowledge needed; Linux command-line basics are enough.

**Time (ESTIMATE):** 1 h per distribution: 15 min to create the VM, 15–20 min for the timed
run, 10 min for reboot, uninstall and collecting files. Do at least one distribution; three
(Debian 12, Ubuntu 24.04, RHEL 9 or Rocky/Alma 9) is the goal.

**The steps are in [`deploy/CLEAN_VM_RUNBOOK.md`](../../deploy/CLEAN_VM_RUNBOOK.md).** This page
does not repeat them; it tells you which section to follow and what to send back.

## Checklist

### Before the day (lead engineer, 15 min)
- [ ] Lead builds the files on the development machine (runbook §1 "Build them"):
      `just bundle-build-image` (once), `just bundle-el9`, `just clean-vm-kit`.
      A TEST key is fine for this session (no customer receives this bundle).
- [ ] Lead sends you four files: the bundle `.tar.gz`, its `.sha256`, the public key renamed
      `release.pub`, `logicproof-clean-vm-kit.tar.gz`, **and the 64-hex-digit key id** by a
      second channel (chat or phone), so you can compare it in step 3.

### VM (you, 15 min)
- [ ] Create one fresh VM per distribution as in runbook §1 "What you need" (x86-64, 2 vCPU,
      4 GB RAM, 10 GB disk, stock kernel, default boot options).
- [ ] Check no build tools: `command -v gcc cc cargo node pnpm` prints nothing.
- [ ] `python3` present (needed only by the check script). If you must install it, write
      that down.

### Timed run (you, 15–20 min)
- [ ] Open a text file for notes. Write down every command you had to guess or change.
- [ ] Runbook §2 **step 0** (before the clock): copy the output into your notes.
- [ ] Start the stopwatch. Runbook §2 **steps 1–8**, writing the clock time after each step
      into the timing sheet (copy the table from the runbook).
- [ ] Stop the clock at the `record-verify` PASS line of step 8.
- [ ] If the server refuses to start with "the analyzer sandbox is required ... but not
      available": **stop, do not switch to best-effort**; note the message and the step 0
      values (runbook §3).

### After the clock (you, 10 min)
- [ ] Runbook step 9 (reboot, service comes back with the sandbox line).
- [ ] Optional: keep the VM running for the [screen-reader test](screen-reader-test.md)
      before step 10; it already has test accounts, a project and an analysis (SYNTHETIC).
- [ ] Runbook step 10 (uninstall, then purge).

## What to send back (per distribution)

Put these in one folder named after the distribution, zip it, and send it to the lead:

| File | How to get it |
|---|---|
| `timing.md` | the filled timing sheet (all end times; total minutes) |
| `step0.txt` | the step 0 output (os-release, kernel, glibc, systemd version, LSM list, cgroup type) |
| `report.txt` | from `/var/tmp/lp-vm-check.*/` (keep the whole folder if you can) |
| `journal.txt` | `sudo journalctl -u logicproof --no-pager > journal.txt` (before step 10) |
| `install.txt` | the terminal output of steps 3–6 (copy and paste is fine) |
| `sandbox.txt` | `/opt/logicproof/current/bin/lp-analyzer sandbox-status > sandbox.txt 2>&1; echo "exit $?" >> sandbox.txt` (before step 10; exit 0 = all layers enforced, 3 = not; `deploy/README.md` "Sandbox status") |
| `notes.md` | every README line you had to guess, every package you installed, anything unclear |

The `sandbox-status` call is not in the runbook but is in the operator guide; it gives the
lead the kernel's sandbox layers in one place.

Nothing in these files is secret: the run uses the TEST key and SYNTHETIC data. Do not send
`/etc/logicproof/keys/`.

## Pass, fail, and what it closes

- **Pass / fail rules:** runbook §3 exactly (under 30 min, no FAIL row, allowed WARN rows only,
  reboot and uninstall behave).
- **Your decision:** if `sandbox-status` is WARN (fewer Landlock layers on the stock kernel),
  the founder decides whether to accept it for the pilot. Write "accept" or "do not accept"
  per distribution in `notes.md`. ADR-0030 condition 3 lists the residuals already accepted.
- **Closes:** ADR-0030 condition 1 for each distribution that passes. The lead records the
  result in the runbook §4 table, STATUS and ADR-0030.
