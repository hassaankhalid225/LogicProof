"""Run a command and print its CPU time (user+sys) and peak RSS from getrusage(RUSAGE_CHILDREN).
usage: python3 -I bench/ingest/rusage.py <label> <command> [args...]   (Unix only)
stdout of the command goes to /dev/null; its exit code is printed."""
import resource, subprocess, sys, time

label, cmd = sys.argv[1], sys.argv[2:]
t0 = time.monotonic()
p = subprocess.run(cmd, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
wall = time.monotonic() - t0
r = resource.getrusage(resource.RUSAGE_CHILDREN)
print(f"{label}\texit={p.returncode}\tcpu={r.ru_utime + r.ru_stime:.1f}s\twall={wall:.1f}s\tpeak_rss={r.ru_maxrss / 1024:.0f}MiB", flush=True)
