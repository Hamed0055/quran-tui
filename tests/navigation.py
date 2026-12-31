"""Compare terminal traffic and child resource use for 48 individual verse moves."""
import fcntl
import os
import pty
import select
import statistics
import struct
import subprocess
import sys
import tempfile
import termios


def measure(binary, mode):
    master, slave = pty.openpty()
    try:
        fcntl.ioctl(master, termios.TIOCSWINSZ, struct.pack("HHHH", 58, 234, 1872, 1044))
        with tempfile.TemporaryDirectory() as home:
            env = dict(HOME=home, XDG_DATA_HOME=home, TERM="xterm-256color", PATH="")
            with subprocess.Popen([binary, "--tui", "46:12", "--english", "--renderer", mode],
                                  stdin=slave, stdout=slave, stderr=slave, env=env) as child:
                try:
                    def frame(quiet=0.02):
                        data = bytearray()
                        while select.select([master], [], [], quiet if data else 3)[0]:
                            data.extend(os.read(master, 65536))
                        assert data and b"panicked" not in data
                        return data

                    initial = frame(0.15)
                    assert b"12/35" in initial, initial[:400]
                    total = 0
                    verse = 12
                    for _ in range(2):
                        for key in [b"j"] * 12 + [b"k"] * 12:
                            os.write(master, key)
                            verse += 1 if key == b"j" else -1
                            data = frame()
                            assert f"{verse}/35".encode() in data
                            total += len(data)
                    os.write(master, b"q")
                    _, status, usage = os.wait4(child.pid, 0)
                    child.returncode = os.waitstatus_to_exitcode(status)
                    assert child.returncode == 0
                    return total, round(1000 * (usage.ru_utime + usage.ru_stime), 2), usage.ru_maxrss
                finally:
                    if child.returncode is None:
                        child.kill()
    finally:
        os.close(master)
        os.close(slave)


for renderer in ("sixel", "kitty"):
    for path in sys.argv[1:]:
        runs = [measure(path, renderer) for _ in range(3)]
        print(renderer, path, "bytes, CPU ms, peak KiB", *map(statistics.median, zip(*runs)), flush=True)
