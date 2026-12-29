"""macOS wait4 peak bytes, launch latency and metadata comparison costs."""
import argparse
import math
import os
import re
import statistics
import subprocess
import sys
import tempfile
import time

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("binaries", nargs="+")
parser.add_argument("--startup", type=int, default=200)
parser.add_argument("--scans", type=int, default=10)
parser.add_argument("--max-peak-bytes", type=int,
                    help="check the last binary's maximum wait4 RSS for both file cases")
args = parser.parse_args()
if sys.platform != "darwin":
    parser.error("the RSS measurement expects Darwin wait4 units")
true = ["/usr/bin/true"]


def measure(command, changes=None):
    # File summaries are bounded. Use a file so pipe capacity cannot affect wait4.
    with tempfile.TemporaryFile() as output:
        start = time.perf_counter_ns()
        proc = subprocess.Popen(command, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
                                stderr=output if changes is not None else subprocess.DEVNULL)
        _, status, usage = os.wait4(proc.pid, 0)
        wall = (time.perf_counter_ns() - start) / 1e6
        proc.returncode = os.waitstatus_to_exitcode(status)
        if proc.returncode:
            raise RuntimeError((command, proc.returncode))
        inner = 0
        if changes is not None:
            output.seek(0)
            report = output.read().decode()
            if f"+0  ~{changes}  -0" not in report or "Partial scan" in report:
                raise RuntimeError(report)
            match = re.search(r"Wall\s+([\d.]+) (us|ms|s)\b", report)
            inner = float(match[1]) * {"us": .001, "ms": 1, "s": 1000}[match[2]]
        return wall, usage.ru_maxrss, usage.ru_utime * 1000, usage.ru_stime * 1000, inner


def case(label, commands, count, changes=None):
    trials = [[] for _ in commands]
    for run in range(-2, count):
        order = list(range(len(commands)))
        shift = run % len(order)
        for index in order[shift:] + order[:shift]:
            result = measure(commands[index], changes if index else None)
            if run >= 0:
                trials[index].append(result)
    print(label, count, "direct then binaries in argument order")
    for row in trials:
        wall, rss, user, system, inner = zip(*row)
        extra = [w - d[0] for w, d in zip(wall, trials[0])]
        outside = [w - child for w, child in zip(wall, inner)]
        def p95(values):
            return sorted(values)[math.ceil(.95 * len(values)) - 1]

        print("wall / p95 / paired extra / p95 / user / system / child / outside / p95 (ms), peak bytes",
              *(round(x, 3) for x in (statistics.median(wall), p95(wall), statistics.median(extra),
                p95(extra), statistics.median(user), statistics.median(system),
                statistics.median(inner), statistics.median(outside), p95(outside))), max(rss))
    if changes is not None and args.max_peak_bytes is not None:
        peak = max(result[1] for result in trials[-1])
        if peak > args.max_peak_bytes:
            raise SystemExit(f"{label} exceeded RSS budget: {peak} > {args.max_peak_bytes}")


if args.startup:
    for label, flags in (("bare", []), ("default", ["--"]), ("low", ["--low-overhead", "--"])):
        case(label, [true] + [[binary, *flags, *true] for binary in args.binaries], args.startup)

if args.scans:
    with tempfile.TemporaryDirectory() as root:
        for i in range(100_000):
            with open(os.path.join(root, str(i)), "xb"):
                pass
        # A shell builtin loop keeps the child's own peak below the wrapper.
        mutate = ["/bin/sh", "-c",
                  'i=0; while [ "$i" -lt 10000 ]; do echo x >> "$1/$i" || exit 1; i=$((i+1)); done',
                  "sh", root]
        for command, changes in ((true, 0), (mutate, 10_000)):
            case(f"100k/{changes}", [command] + [
                [binary, "--root", root, "--", *command] for binary in args.binaries
            ], args.scans, changes)
