"""Compare Robin-only pack directories using Linux peak RSS and HD cache counters."""
import os
import statistics
import subprocess
import sys
import tempfile
from pathlib import Path

if len(sys.argv) != 3:
    raise SystemExit("usage: memory.py OLD/pack NEW/pack")
roots = [Path(arg).resolve() for arg in sys.argv[1:]]
for root in roots:
    if not any((root / "Characters").glob("*.rhc")):
        raise SystemExit(f"No character packs in {root}")

with tempfile.TemporaryDirectory() as out:
    cmd = [
        "./target/release/rhshots", out, "EmbTut_FoC_EC@RobinHood", "--script",
        "--remade", "--time", "0.04-6/150", "--order-run", "RobinHood:900,900@1",
        "--order", "RobinHood:1190,480@2.9", "--size", "960x600", "--zoom", "2",
    ]
    stats = [[], []]
    for i in [0, 1, 1, 0, 0, 1, 1, 0, 0, 1]:
        env = dict(os.environ, RH_PEOPLE_DIR=str(roots[i]), RH_SHOTS_MEMORY="1",
                   SDL_VIDEODRIVER="offscreen")
        with tempfile.TemporaryFile(mode="w+") as log:
            with subprocess.Popen(cmd, env=env, stdout=log) as process:
                _, status, usage = os.wait4(process.pid, 0)
                process.returncode = os.waitstatus_to_exitcode(status)
                if process.returncode:
                    raise SystemExit(process.returncode)
            log.seek(0)
            rows = [list(map(int, line.split()[1:])) for line in log if line.startswith("hd-cache ")]
        if len(rows) != 150 or not max(r[1] for r in rows):
            raise SystemExit("Expected 150 draws with populated HD cache")
        stats[i].append((max(r[1] for r in rows), max(r[2] for r in rows)/2**20,
                         usage.ru_maxrss/1024))

for root, samples in zip(roots, stats):
    count, cache, rss = map(statistics.median, zip(*samples))
    print(f"{root} median peaks {count} entries, {cache:.2f} MiB texture data, {rss:.2f} MiB RSS")
