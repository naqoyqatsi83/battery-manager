#!/usr/bin/env python3
"""Save every packet of the Voltcraft CM 2016 as it comes, with the time: 8 bytes (ms since 1970) + 127 bytes. Only listens."""
import os
import select
import struct
import sys
import termios
import time

SIZE = 127
path = sys.argv[1]
buf = b""
fd = None
with open(path, "ab", buffering=0) as out:
    while True:
        try:
            if fd is None:
                fd = os.open("/dev/cm2016", os.O_RDONLY | os.O_NOCTTY | os.O_NONBLOCK)
                a = termios.tcgetattr(fd)
                a[0] = a[1] = a[3] = 0
                a[2] = termios.CS8 | termios.CREAD | termios.CLOCAL
                a[4] = a[5] = termios.B19200
                termios.tcsetattr(fd, termios.TCSANOW, a)
                buf = b""
            if not select.select([fd], [], [], 5)[0]:
                continue
            got = os.read(fd, 4096)
            if not got:
                raise OSError("unplugged")
            buf += got
        except OSError as e:
            print(time.strftime("%H:%M:%S"), e, flush=True)
            if fd is not None:
                os.close(fd)
                fd = None
            time.sleep(3)
            continue
        while (i := buf.find(b"CM2016 ")) >= 0 and len(buf) - i >= SIZE:
            out.write(struct.pack("<Q", int(time.time() * 1000)) + buf[i:i + SIZE])
            buf = buf[i + SIZE:]
        buf = buf[-4096:]
