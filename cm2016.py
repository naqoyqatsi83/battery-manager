"""The Voltcraft CM 2016's packets: once a second, 127 bytes, 19200 baud 8N1. It only talks, it takes no commands.

Layout (first documented at https://sarnau.info/charge-master-2016-serial-protocol/): "CM2016 ", 10 bytes about the
charger, 6 slots of 18 bytes, 2 bytes checksum of an unknown kind. The checksum can't be verified, so parse() refuses
packets whose values make no sense.
"""
import os
import select
import struct
import termios
import time

SIZE = 127
MAGIC = b"CM2016 "
SLOTS = ["1", "2", "3", "4", "A", "B"]           # A and B are for 9 V blocks
PROGRAMS = ["Idle", "Charge", "Discharge", "Check", "Cycle", "Alive", "Setting up", "Trickle", "Waiting", "Error", "Ready"]
CHOSEN = {"Charge", "Discharge", "Check", "Cycle", "Alive"}      # what a person can pick; the rest are states
MODES = ["Idle", "Charging", "Discharging", "Ready", "Ready", "Waiting", "Error"]


def parse(p):
    """One packet as a dict, or None if it is not a sane one."""
    if len(p) != SIZE or not p.startswith(MAGIC) or p[9] > 1:
        return None
    slots = []
    for n, name in enumerate(SLOTS):
        d = p[17 + 18 * n:35 + 18 * n]
        minutes, mv, ma = struct.unpack("<HHh", d[4:10])
        charged, discharged = struct.unpack("<ii", d[10:18])
        if d[0] > 1 or d[1] >= len(PROGRAMS) or d[2] >= len(MODES) or mv > 15000 or abs(ma) > 3000 \
                or not 0 <= charged < 5_000_000 or not 0 <= discharged < 5_000_000:
            return None
        # the first byte only says that a program is running: it is 0 when the battery is full, refused, or only just put in
        slots.append({"slot": name, "in": bool(d[0]) or d[1] != 0, "running": bool(d[0]), "program": PROGRAMS[d[1]],
                      # the charger tops up a full battery from time to time; its numbers stay those of the finished program
                      "mode": "Ready" if PROGRAMS[d[1]] == "Trickle" else MODES[d[2]], "minutes": minutes,
                      "v": mv / 1000, "a": abs(ma) / 1000, "charged": charged / 100, "discharged": discharged / 100})
    return {"firmware": "%d.%d" % (p[7], p[8]), "chemistry": "NiZn" if p[9] else "NiMH", "hot": bool(p[10]), "slots": slots}


class Splitter:
    """Cuts the byte stream into packets."""
    def __init__(self):
        self.buf = b""

    def feed(self, data):
        self.buf += data
        while True:
            i = self.buf.find(MAGIC)
            if i < 0:
                self.buf = self.buf[-len(MAGIC):]
                return
            if len(self.buf) - i < SIZE:
                self.buf = self.buf[i:]
                return
            p = self.buf[i:i + SIZE]
            if parse(p):
                self.buf = self.buf[i + SIZE:]
                yield p
            else:
                self.buf = self.buf[i + 1:]              # damaged: look for the next start


def listen(path, stop):
    """Packets from the charger for ever; None while it is unplugged. Never writes to the port."""
    while not stop.is_set():
        fd = None
        try:
            fd = os.open(path, os.O_RDONLY | os.O_NOCTTY | os.O_NONBLOCK)
            a = termios.tcgetattr(fd)
            a[0] = a[1] = a[3] = 0
            a[2] = termios.CS8 | termios.CREAD | termios.CLOCAL
            a[4] = a[5] = termios.B19200
            termios.tcsetattr(fd, termios.TCSANOW, a)
            cut = Splitter()
            while not stop.is_set():
                if not select.select([fd], [], [], 1)[0]:
                    continue
                data = os.read(fd, 4096)
                if not data:
                    raise OSError("unplugged")
                yield from cut.feed(data)
        except OSError:
            yield None
            stop.wait(3)
        finally:
            if fd is not None:
                os.close(fd)
