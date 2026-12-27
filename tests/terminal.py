"""Linux PTY smoke tests. Run with the path to a full quran executable."""
import fcntl
import os
import pty
import select
import signal
import struct
import subprocess
import sys
import tempfile
import termios


def exercise(binary, mode, marker, home):
    master, slave = pty.openpty()

    def resize(w, h):
        size = struct.pack("HHHH", h, w, w * 9, h * 18)
        fcntl.ioctl(master, termios.TIOCSWINSZ, size)

    def read_frame():
        data = bytearray()
        while select.select([master], [], [], 0.08 if data else 2)[0]:
            data.extend(os.read(master, 65536))
        assert data and b"panicked" not in data, (mode, data[-256:])
        return data

    resize(38, 12)
    env = dict(HOME=home, XDG_DATA_HOME=home, TERM="xterm-256color", PATH="")
    try:
        with subprocess.Popen([binary, "--tui", "2:282", "--renderer", mode],
                              stdin=slave, stdout=slave, stderr=slave, env=env) as proc:
            try:
                data = read_frame()
                assert b"More controls" in data and marker in data
                locked = subprocess.run([binary, "--bookmark", "2:255"],
                                        capture_output=True, env=env, check=False)
                assert locked.returncode == 1 and b"other interactive" in locked.stderr
                os.write(master, b"\t")
                assert b"\x1b[2J" not in read_frame()
                for w, h in [(80, 24), (120, 36), (240, 68), (38, 12)]:
                    resize(w, h)
                    proc.send_signal(signal.SIGWINCH)
                    assert marker in read_frame()
                for key in [b"j", b"k", b"]", b"[", b"a", b"smercy", b"\r"]:
                    os.write(master, key)
                    read_frame()
                os.write(master, b"q")
                assert proc.wait(timeout=3) == 0
                assert termios.tcgetattr(slave)[3] & termios.ICANON
            finally:
                if proc.poll() is None:
                    proc.kill()
    finally:
        os.close(master)
        os.close(slave)


for renderer, signature in [("text", b"QURAN"), ("kitty", b"\x1b_Ga=T"),
                            ("sixel", b"\x1bP0;1;0q")]:
    with tempfile.TemporaryDirectory() as directory:
        exercise(sys.argv[1], renderer, signature, directory)
        print(renderer, "passed")


def maximize_during_startup(binary, home):
    # Hold the first frame in the PTY output queue so SIGWINCH arrives
    # before the reader can finish its first flush.
    master, slave = pty.openpty()
    try:
        def size(w, h):
            fcntl.ioctl(master, termios.TIOCSWINSZ, struct.pack("HHHH", h, w, w*9, h*18))

        size(80, 24)
        with subprocess.Popen([binary, "--tui", "2:255", "--renderer", "sixel"],
                              stdin=slave, stdout=slave, stderr=slave,
                              env=dict(HOME=home, XDG_DATA_HOME=home, PATH="")) as proc:
            try:
                assert select.select([master], [], [], 3)[0]
                size(284, 58)
                proc.send_signal(signal.SIGWINCH)
                data = bytearray()
                while select.select([master], [], [], 0.4)[0]:
                    data.extend(os.read(master, 65536))
                assert b"\x1b[58;" in data, "Footer did not reach maximized bottom row"
                os.write(master, b"q")
                assert proc.wait(timeout=3) == 0
            finally:
                if proc.poll() is None:
                    proc.kill()
    finally:
        os.close(master)
        os.close(slave)


with tempfile.TemporaryDirectory() as directory:
    maximize_during_startup(sys.argv[1], directory)
    print("startup resize passed")
