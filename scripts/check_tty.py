"""Unix PTY smoke test. Run with access to the controlling terminal."""
import fcntl
import os
import pty
import select
import struct
import sys
import termios
import time


def read_for(fd, seconds):
    deadline = time.monotonic() + seconds
    data = bytearray()
    while (left := deadline - time.monotonic()) > 0 and select.select([fd], [], [], left)[0]:
        try:
            chunk = os.read(fd, 65536)
        except OSError:
            break
        if not chunk:
            break
        data.extend(chunk)
        assert len(data) < 1_000_000, "unbounded redraw loop"
    return data


def check(args, steps, status, expected):
    pid, fd = pty.fork()
    if not pid:
        os.environ.update(NO_COLOR="1", TERM="xterm", CI="true")
        os.execv(sys.argv[1], ["whatdid", *args])
    try:
        fcntl.ioctl(fd, termios.TIOCSWINSZ, struct.pack("HHHH", 25, 80, 0, 0))
        output = read_for(fd, .4)
        for key, delay in steps:
            if key:
                os.write(fd, key)
            chunk = read_for(fd, delay)
            if not key:
                assert not chunk, "paused display continued to refresh"
            output.extend(chunk)
        assert all(marker in output for marker in expected)
        if "--live" not in args:
            assert b"\x1b" not in output
        else:
            assert output.index(b"\x1b[?1049l") < output.index(b"continued")
    finally:
        os.close(fd)
        code = os.waitstatus_to_exitcode(os.waitpid(pid, 0)[1])
    assert code == status, code


check(["sh", "-c", 'printf ready; read x; echo "$x"; exit 7'],
      [("交互测试\n".encode(), .5)], 7, [b"ready", "交互测试".encode()])
check(["sleep", "5"], [(b"\x03", .6)], 130, [])
check(["--live", "sh", "-c", "sleep 2.5; echo continued"],
      [(b"2", .25), (b"p", .25), (b"", .25), (b"p", .25), (b"q", 2)],
      0, [b"\x1b[?1049h", b"\x1b[?1049l", b"continued"])
