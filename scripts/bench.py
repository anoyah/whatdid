"""macOS release comparison. Pass the original and candidate executable paths."""
import concurrent.futures
import errno
import os
import pty
import statistics
import subprocess as sp
import sys
import tempfile
import threading
import time

null = sp.DEVNULL
bins = sys.argv[1:]
assert len(bins) == 2
print("bytes", *map(os.path.getsize, bins))


def run(cmd, live):
    frames = []
    if live:
        master, slave = pty.openpty()

        def drain():
            try:
                while data := os.read(master, 65536):
                    frames.append(data.count(b"\x1b[H"))
            except OSError as error:
                if error.errno != errno.EIO:
                    raise

        thread = threading.Thread(target=drain)
        thread.start()
    start = time.perf_counter_ns()
    proc = sp.Popen(cmd, stdin=null, stdout=null, stderr=slave if live else null)
    if cmd[-1] == "60":
        time.sleep(30)
        rss = sp.check_output(["/bin/ps", "-o", "rss=", "-p", str(proc.pid)])
        print(f"RSS KiB {cmd} {int(rss)}")
    _, status, usage = os.wait4(proc.pid, 0)
    elapsed = (time.perf_counter_ns() - start) / 1e6
    proc.returncode = os.waitstatus_to_exitcode(status)
    assert proc.returncode == 0, cmd
    if live:
        os.close(slave)
        thread.join()
        os.close(master)
        assert sum(frames) > 1
        print(f"home markers {cmd} {sum(frames)}")
    return elapsed, (usage.ru_utime + usage.ru_stime) * 1000, usage.ru_maxrss / 2**20


def case(label, cmd, count=3, opts=()):
    rows = [[], [], []]
    if count == 1:
        # Only idle sleep trials overlap. Keep CPU and scan trials sequential.
        with concurrent.futures.ThreadPoolExecutor(3) as pool:
            jobs = [pool.submit(run, cmd, False)]
            for binary in bins:
                jobs.append(pool.submit(run, [binary, *opts, "--", *cmd], "--live" in opts))
            rows = [[job.result()] for job in jobs]
    for i in range(-1, count) if count > 1 else ():
        for j in range(3) if i % 2 == 0 else reversed(range(3)):
            prefix = [bins[j-1], *opts, "--"] if j else []
            result = run(prefix + cmd, "--live" in opts and j)
            if i >= 0:
                rows[j].append(result)
    print(label, count)
    for row in rows:
        delta = sorted(a[0]-b[0] for a, b in zip(row, rows[0]))
        print(*(round(statistics.median(x), 3) for x in zip(*row)),
              round(statistics.median(delta), 3), round(delta[(count*95-1)//100], 3))


true = ["/usr/bin/true"]
if os.getenv("LONG_ONLY"):
    case("long", ["/bin/sleep", "60"], 1)
    case("live", ["/bin/sleep", "60"], 1, ["--live"])
    sys.exit()
case("noop", true, 100)
case("short", ["/bin/sleep", "0.05"], 10)
case("cpu", [sys.executable, "-c", "sum(i*i for i in range(8000000))"])
case("memory", [sys.executable, "-c", "import time; a=bytearray(128<<20); time.sleep(.3)"])
case("fanout", ["/bin/sh", "-c", "sleep .3 & " * 40 + "wait"], opts=["--processes"])
with tempfile.TemporaryDirectory() as root:
    opts = ["--root", root]
    for i in range(100000):
        open(os.path.join(root, str(i)), "xb").close()
        if i in (9999, 99999):
            case(str(i+1), true, opts=opts)
    case("changes", [sys.executable, "-c",
         "import sys; [open(sys.argv[1]+'/'+str(i),'ab').write(b'x') for i in range(10000)]",
         root], opts=opts)
