"""The program with a pretend charger and an empty database in memory, to try the page: python3 tests/demo.py [port]
Slots 1 to 3 charge, slot 4 is empty."""
import os
import sys
import threading
import time

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
import cm2016
from battery_manager import App, ThreadingHTTPServer, handler
from store import Store
from test_store import packet

app = App(Store(":memory:"))


def feed():
    start = time.time()
    while True:
        s = time.time() - start
        app.at, app.plugged = time.time(), True
        app.state = cm2016.parse(packet({n: ("Charge", "Charging", int(s // 60), v + s / 1e4, 0.5, 20 + s * 0.14, 0)
                                         for n, v in (("1", 1.31), ("2", 1.35), ("3", 1.29))}))
        app.store.packet(app.at, app.state)
        time.sleep(1)


threading.Thread(target=feed, daemon=True).start()
ThreadingHTTPServer(("127.0.0.1", int(sys.argv[1]) if len(sys.argv) > 1 else 8017), handler(app)).serve_forever()
