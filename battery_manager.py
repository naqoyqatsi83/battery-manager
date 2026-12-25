#!/usr/bin/env python3
"""Battery manager for the Voltcraft CM 2016: listens to the charger, keeps every battery's history, shows it on a web page.
Python's standard library only.

  battery_manager.py [--port 8016] [--host 127.0.0.1] [--device /dev/cm2016] [--db data/batteries.db]
  battery_manager.py --import data/raw-....bin       feed a recording of record_raw.py into the database, then stop
"""
import argparse
import csv
import io
import json
import os
import re
import struct
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

import cm2016
from store import SIZES, TECHS, Store

HERE = os.path.dirname(os.path.abspath(__file__))


class App:
    def __init__(self, store, device=""):
        self.store, self.device = store, device
        # until the charger speaks: what was known when the program stopped. It may be asleep for hours
        self.state, self.at = store.remembered()
        self.plugged = None      # not known yet

    def listen(self, device, stop):
        for p in cm2016.listen(device, stop):
            self.plugged = p is not None
            if p:
                self.at = time.time()
                self.state = cm2016.parse(p)
                self.store.packet(self.at, self.state)

    def live(self):
        fresh = self.state is not None and time.time() - self.at < 6
        plugged = os.path.exists(self.device) if self.plugged is None else self.plugged
        out = {"connected": fresh, "plugged": plugged, "at": self.at, "slots": [], "scan": self.store.last_scan()}
        if self.state:
            # finished with everything, the charger goes to sleep after a minute. Silence in the middle of a program is something else
            out["busy"] = any(s["running"] for s in self.state["slots"])
            out.update({k: self.state[k] for k in ("firmware", "chemistry", "hot")})
            for s in self.state["slots"]:
                cur = self.store.open.get(s["slot"]) if s["in"] else None
                no = cur and cur["battery"]
                guess = self.store.guess.get(s["slot"]) if cur and no is None else None
                if guess in [x["battery"] for x in self.store.open.values()]:
                    guess = None                     # it is in another slot by now
                out["slots"].append({**s, "guess": guess, "session": cur and cur["id"], "battery": no, "refused": self.store.refused.get(s["slot"]),
                                     "warning": self.store.warning(s["slot"], no, self.state["chemistry"]),
                                     "chosen": cur and cur["program"], "capacity": cur and cur["capacity"]})
        return out


def handler(app):
    class H(BaseHTTPRequestHandler):
        def send(self, body, kind="application/json", code=200, name=None):
            if not isinstance(body, bytes):
                body = json.dumps(body).encode()
            self.send_response(code)
            self.send_header("Content-Type", kind)
            self.send_header("Content-Length", str(len(body)))
            self.send_header("Cache-Control", "no-store")
            if name:
                self.send_header("Content-Disposition", 'attachment; filename="%s"' % name)
            self.end_headers()
            self.wfile.write(body)

        def do_GET(self):
            path, _, query = self.path.partition("?")
            if path == "/":
                with open(os.path.join(HERE, "web", "index.html"), "rb") as f:
                    return self.send(f.read(), "text/html; charset=utf-8")
            if path == "/api/live":
                return self.send(app.live())
            if path == "/api/batteries":
                return self.send(app.store.batteries())
            if path == "/api/models":
                return self.send({"models": app.store.models(), "next": app.store.next_number(), "sizes": SIZES, "techs": TECHS})
            if path == "/api/sessions":
                m = re.fullmatch(r"battery=(\d+)", query)
                return self.send(app.store.sessions(int(m[1]) if m else None))
            if m := re.fullmatch(r"/api/session/(\d+)(\.csv)?", path):
                s = app.store.session(int(m[1]), None if m[2] else 1500)
                if s and m[2]:
                    out = io.StringIO()
                    w = csv.writer(out)
                    w.writerow(["time", "voltage_V", "current_A", "charged_mAh", "discharged_mAh", "mode"])
                    w.writerows([time.strftime("%Y-%m-%d %H:%M:%S", time.localtime(x["t"])), x["v"], x["a"], x["charged"], x["discharged"], x["mode"]]
                                for x in s["samples"])
                    return self.send(out.getvalue().encode(), "text/csv", name="session-%s.csv" % m[1])
                if s:
                    return self.send(s)
            self.send({"error": "not found"}, code=404)

        def do_POST(self):
            # only JSON: a foreign web page can't send that here without asking first
            if self.headers.get_content_type() != "application/json":
                return self.send({"error": "JSON only"}, code=415)
            try:
                d = json.loads(self.rfile.read(min(int(self.headers.get("Content-Length") or 0), 10000)))
                number = lambda k, top: None if d.get(k) in (None, "") else int(d[k]) if 0 < int(d[k]) <= top else 1 / 0
                text = lambda k: " ".join(str(d.get(k) or "").split())[:80]
                bought = text("bought")
                if not re.fullmatch(r"(\d{4}(-(0[1-9]|1[0-2]))?)?", bought):
                    raise ValueError("bought")
                out = {"ok": True}
                if self.path == "/api/assign":
                    app.store.assign(int(d["session"]), number("battery", 9999))
                elif self.path == "/api/scan":
                    numbers = [int(n) for n in d["batteries"]]
                    if not 0 < len(numbers) <= 6 or not all(0 < n <= 9999 for n in numbers):
                        raise ValueError("batteries")
                    app.store.scan(int(d["id"]), float(d["time"]), numbers)
                elif self.path == "/api/scan/seen":
                    app.store.run("UPDATE scan SET problem=NULL WHERE id=?", int(d["id"]))
                elif self.path == "/api/model":
                    out["id"] = app.store.save_model(number("id", 10 ** 9), text("vendor"), text("name"), d["size"], d["tech"], number("rated", 20000))
                elif self.path == "/api/add":
                    out["numbers"] = app.store.add(int(d["model"]), number("count", 100) or 1, number("first", 9999), bought, text("note"), bool(d.get("fresh")))
                elif self.path == "/api/battery":
                    app.store.save_battery(int(d["no"]), int(d["model"]), bought, text("note"), int(bool(d.get("retired"))), int(bool(d.get("fresh"))))
                    if number("new", 9999) not in (None, int(d["no"])):
                        app.store.renumber(int(d["no"]), int(d["new"]))
                elif self.path in ("/api/delete/battery", "/api/delete/model"):
                    app.store.delete(self.path.rsplit("/", 1)[1], int(d["id"]))
                else:
                    return self.send({"error": "not found"}, code=404)
            except (KeyError, TypeError, ValueError, ZeroDivisionError):
                return self.send({"error": "that doesn't look right"}, code=400)
            self.send(out)

        def log_message(self, *a):
            pass
    return H


def main():
    a = argparse.ArgumentParser()
    a.add_argument("--port", type=int, default=8016)
    a.add_argument("--host", default="127.0.0.1")
    a.add_argument("--device", default="/dev/cm2016")
    a.add_argument("--db", default=os.path.join(HERE, "data", "batteries.db"))
    a.add_argument("--import", dest="raw")
    a = a.parse_args()
    os.makedirs(os.path.dirname(os.path.abspath(a.db)), exist_ok=True)
    app = App(Store(a.db), a.device)
    if a.raw:
        with open(a.raw, "rb") as f:
            n = 0
            while len(r := f.read(8 + cm2016.SIZE)) == 8 + cm2016.SIZE:
                if state := cm2016.parse(r[8:]):
                    app.store.packet(struct.unpack("<Q", r[:8])[0] / 1000, state)
                    n += 1
        return print(n, "packets")
    stop = threading.Event()
    threading.Thread(target=app.listen, args=(a.device, stop), daemon=True).start()
    print("http://%s:%d" % (a.host, a.port), flush=True)
    try:
        ThreadingHTTPServer((a.host, a.port), handler(app)).serve_forever()
    except KeyboardInterrupt:
        stop.set()


if __name__ == "__main__":
    main()
