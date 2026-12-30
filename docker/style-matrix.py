#!/usr/bin/env python3
"""Run whatdid style/layout checks inside a real Linux PTY across modes and widths."""

import fcntl
import os
import pty
import select
import shutil
import struct
import subprocess
import sys
import tempfile
import termios
import time
from pathlib import Path

ARTIFACTS = Path("/artifacts")
WIDTHS = [40, 60, 80, 100, 120]


def set_winsize(fd: int, rows: int, cols: int) -> None:
    fcntl.ioctl(fd, termios.TIOCSWINSZ, struct.pack("HHHH", rows, cols, 0, 0))


def run_pty(cmd: list[str], cols: int, rows: int, keys: list[tuple[float, bytes]] | None = None, env: dict[str, str] | None = None, cwd: Path | None = None, timeout: float = 20.0) -> tuple[int, bytes]:
    master, slave = pty.openpty()
    set_winsize(slave, rows, cols)
    proc_env = os.environ.copy()
    proc_env.setdefault("TERM", "xterm-256color")
    if env:
        proc_env.update(env)
    proc = subprocess.Popen(
        cmd,
        stdin=slave,
        stdout=slave,
        stderr=slave,
        env=proc_env,
        cwd=str(cwd) if cwd else None,
        close_fds=True,
    )
    os.close(slave)
    output = bytearray()
    start = time.monotonic()
    sent = 0
    keys = keys or []
    try:
        while True:
            elapsed = time.monotonic() - start
            while sent < len(keys) and elapsed >= keys[sent][0]:
                try:
                    os.write(master, keys[sent][1])
                except OSError:
                    break
                sent += 1
            if elapsed > timeout:
                proc.kill()
                break
            r, _, _ = select.select([master], [], [], 0.05)
            if r:
                try:
                    chunk = os.read(master, 8192)
                except OSError:
                    break
                if not chunk:
                    break
                output.extend(chunk)
            elif proc.poll() is not None:
                # Drain any remaining bytes.
                while True:
                    r2, _, _ = select.select([master], [], [], 0.05)
                    if not r2:
                        break
                    try:
                        chunk = os.read(master, 8192)
                    except OSError:
                        break
                    if not chunk:
                        break
                    output.extend(chunk)
                break
    finally:
        os.close(master)
    rc = proc.wait(timeout=5)
    return rc, bytes(output)


def main() -> int:
    ARTIFACTS.mkdir(parents=True, exist_ok=True)
    print("==> Building whatdid inside container...")
    build = subprocess.run(
        ["cargo", "build", "--locked", "-p", "whatdid-cli"],
        check=False,
    )
    if build.returncode != 0:
        return build.returncode

    target_dir = Path(os.environ.get("CARGO_TARGET_DIR", "target"))
    whatdid = str(target_dir / "debug" / "whatdid")
    results: list[tuple[str, bool, str]] = []

    def record(name: str, ok: bool, detail: str = "") -> None:
        results.append((name, ok, detail))
        status = "PASS" if ok else "FAIL"
        print(f"  [{status}] {name}" + (f" ({detail})" if detail else ""))

    with tempfile.TemporaryDirectory(prefix="whatdid-style-") as tmp:
        work = Path(tmp)
        (work / "demo.txt").write_text("hello\n")

        # 1. Terminal summary across widths and style flags.
        workload = ["sh", "-c", "sleep 0.25 & sleep 0.25 & echo added > new.txt; echo changed >> demo.txt; wait"]
        for cols in WIDTHS:
            for label, extra, env in [
                ("unicode-color", ["--all"], {}),
                ("ascii", ["--all", "--ascii"], {}),
                ("no-color", ["--all"], {"NO_COLOR": "1"}),
            ]:
                rc, out = run_pty(
                    [whatdid, *extra, "--root", str(work), "--", *workload],
                    cols=cols,
                    rows=24,
                    env=env,
                    cwd=work,
                )
                (ARTIFACTS / f"summary-{label}-{cols}.txt").write_bytes(out)
                record(f"summary/{label}@{cols}", rc == 0, f"exit={rc}, bytes={len(out)}")

        # 2. Live interactive TUI switching tabs (1, 2, 3, Space, q) across widths.
        live_workload = [
            "sh",
            "-c",
            "for i in 1 2 3 4; do echo step-$i > live-$i.txt; echo noisy-stderr >&2; sleep 0.5 & sleep 0.4; done; wait",
        ]
        for cols, rows in [(40, 16), (80, 24), (100, 28)]:
            rc, out = run_pty(
                [whatdid, "--live", "--all", "--root", str(work), "--", *live_workload],
                cols=cols,
                rows=rows,
                keys=[
                    (0.6, b"2"),
                    (1.1, b"3"),
                    (1.6, b"1"),
                    (2.0, b" "),
                    (2.2, b" "),
                    (2.4, b"q"),
                ],
                cwd=work,
                timeout=15.0,
            )
            has_leak = b"noisy-stderr" in out
            (ARTIFACTS / f"live-{cols}x{rows}.ansi").write_bytes(out)
            record(
                f"live@{cols}x{rows}",
                rc == 0 and not has_leak,
                f"exit={rc}, bytes={len(out)}, stderr_leak={has_leak}",
            )

        # 3. Structured & visual exports: json, ai, markdown, html.
        html_path = ARTIFACTS / "report.html"
        if html_path.exists():
            html_path.unlink()
        for name, args, out_file in [
            ("json", ["--json", "--all", "--root", str(work), "--", "sh", "-c", "echo ok"], "report.json"),
            ("ai", ["--ai", "--all", "--root", str(work), "--", "sh", "-c", "echo ok"], "report.ai.json"),
            ("markdown", ["--markdown", "--all", "--root", str(work), "--", "sh", "-c", "echo ok"], "report.md"),
            ("html", ["--all", "--html", str(html_path), "--root", str(work), "--", "sh", "-c", "echo ok"], None),
        ]:
            proc = subprocess.run([whatdid, *args], capture_output=True, cwd=str(work), check=False)
            if out_file:
                (ARTIFACTS / out_file).write_bytes(proc.stdout)
            ok = proc.returncode == 0 and (html_path.exists() if name == "html" else len(proc.stdout) > 0)
            record(f"export/{name}", ok, f"exit={proc.returncode}")

        # 4. Benchmark output (terminal & markdown).
        for name, extra, out_file in [
            ("bench/term", ["--bench", "--runs", "3", "--warmup", "1", "--", "sh", "-c", "sleep 0.02"], "bench.txt"),
            ("bench/markdown", ["--bench", "--runs", "3", "--warmup", "1", "--markdown", "--", "sh", "-c", "sleep 0.02"], "bench.md"),
        ]:
            proc = subprocess.run([whatdid, *extra], capture_output=True, cwd=str(work), check=False)
            (ARTIFACTS / out_file).write_bytes(proc.stdout + proc.stderr)
            record(name, proc.returncode == 0, f"exit={proc.returncode}")

        # 5. Session summaries (readonly on /workspace).
        for name, extra, out_file in [
            ("session/term", ["--session"], "session.txt"),
            ("session/ai", ["--session", "--ai"], "session.ai.json"),
            ("session/json", ["--session", "--json"], "session.json"),
        ]:
            proc = subprocess.run([whatdid, *extra], capture_output=True, check=False)
            (ARTIFACTS / out_file).write_bytes(proc.stdout)
            record(name, proc.returncode == 0, f"exit={proc.returncode}")

    passed = sum(1 for _, ok, _ in results if ok)
    failed = len(results) - passed
    print(f"\n==> Summary: {passed} passed, {failed} failed. Artifacts saved to /artifacts (host: target/docker-styles/)")
    return 0 if failed == 0 else 1


if __name__ == "__main__":
    sys.exit(main())
