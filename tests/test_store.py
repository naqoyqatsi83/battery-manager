import os
import struct
import sys
import unittest

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
import cm2016
from battery_manager import App
from store import Store


def packet(slots, counter=0):
    """slots: {name: (program, mode, minutes, V, A, charged, discharged)}"""
    p = b"CM2016 " + bytes([1, 3, 0, 0, 2, 3, 2, 2]) + struct.pack(">H", counter)
    for n in cm2016.SLOTS:
        if n in slots:
            pr, mo, mi, v, a, c, d = slots[n]
            p += bytes([1, cm2016.PROGRAMS.index(pr), cm2016.MODES.index(mo), 2]) + struct.pack("<HHhii", mi, round(v * 1000), round(a * 1000), round(c * 100), round(d * 100))
        else:
            p += bytes([0, 0, 0, 32]) + bytes(14)
    return p + b"\x12\x34"


class Charger:
    def __init__(self):
        self.s, self.t = Store(":memory:"), 1000.0

    def say(self, seconds=1, **slots):
        for _ in range(seconds):
            self.s.packet(self.t, cm2016.parse(packet({k.strip("_"): v for k, v in slots.items()})))
            self.t += 1


class Packets(unittest.TestCase):
    def test_real_packet(self):
        s = cm2016.parse(packet({"1": ("Charge", "Charging", 1, 1.293, 0.514, 8.58, 0)}))["slots"][0]
        self.assertEqual((s["in"], s["program"], s["v"], s["a"], s["charged"]), (True, "Charge", 1.293, 0.514, 8.58))

    def test_stream_with_noise_and_a_damaged_packet(self):
        good, bad = packet({}), bytearray(packet({}))
        bad[36] = 200
        stream = b"xx" + good[50:] + good + bytes(bad) + good
        cut, out = cm2016.Splitter(), []
        for i in range(0, len(stream), 7):
            out += cut.feed(stream[i:i + 7])
        self.assertEqual(out, [good, good])


class Sessions(unittest.TestCase):
    def test_in_and_out(self):
        c = Charger()
        c.say(5)
        c.say(30, _1=("Charge", "Charging", 0, 1.27, 0.5, 0, 0))
        c.say(30, _1=("Charge", "Charging", 20, 1.4, 0.5, 170, 0))
        c.say(5, _1=("Ready", "Ready", 21, 1.42, 0, 175, 0))
        c.say(3)
        [s] = c.s.sessions()
        self.assertEqual((s["program"], s["charged"], s["ended"], s["capacity"]), ("Charge", 175, 1069.0, None))
        c.say(3, _1=("Charge", "Charging", 0, 1.2, 0.5, 0, 0))
        self.assertEqual(len(c.s.sessions()), 2)

    def test_capacity_is_the_last_full_discharge(self):
        c = Charger()
        for d in (1500, 1650):
            c.say(20, _2=("Alive", "Charging", 100, 1.4, 0.5, 1900, 0))
            c.say(20, _2=("Alive", "Discharging", 200, 1.1, 0.5, 1900, d))
        self.assertEqual(c.s.sessions()[0]["capacity"], 1500)
        c.say(20, _2=("Alive", "Charging", 300, 1.4, 0.5, 10, 0))
        self.assertEqual(c.s.sessions()[0]["capacity"], 1650)

    def test_plain_discharge_and_pulling_it_out_measure_nothing(self):
        c = Charger()
        c.say(20, _1=("Discharge", "Discharging", 10, 1.1, 0.5, 0, 400), _2=("Cycle", "Discharging", 10, 1.1, 0.5, 900, 400),
              _3=("Check", "Discharging", 10, 1.1, 0.5, 0, 400))
        c.say(5, _1=("Ready", "Ready", 11, 1.0, 0, 0, 420), _3=("Check", "Charging", 11, 1.1, 0.5, 1, 420))
        self.assertEqual([s["capacity"] for s in c.s.sessions()], [None] * 3)

    def test_same_battery_after_a_pause_and_another_one(self):
        c = Charger()
        c.say(5, _1=("Charge", "Charging", 30, 1.4, 0.5, 200, 0))
        c.t += 300
        c.say(5, _1=("Charge", "Charging", 35, 1.4, 0.5, 240, 0))
        self.assertEqual(len(c.s.sessions()), 1)
        c.t += 300
        c.say(5, _1=("Charge", "Charging", 2, 1.3, 0.5, 10, 0))
        self.assertEqual(len(c.s.sessions()), 2)

    @staticmethod
    def not_running(slot, *values):
        p = bytearray(packet({slot: values}))
        p[17 + 18 * cm2016.SLOTS.index(slot)] = 0
        return cm2016.parse(bytes(p))

    def test_full_battery_is_still_in(self):
        """As seen on 2026-12-24: when it is full, the first byte goes to 0, and the values stay."""
        c = Charger()
        c.s.packet(c.t, self.not_running("1", "Charge", "Charging", 0, 1.163, 0.5, 0, 0))
        c.t += 30
        c.say(5, _1=("Charge", "Charging", 56, 1.466, 0.512, 1418.69, 0))
        for _ in range(60):
            c.s.packet(c.t, self.not_running("1", "Charge", "Ready", 56, 1.443, 0, 1427.23, 0))
            c.t += 1
        [s] = c.s.sessions()
        self.assertEqual((s["mode"], s["ended"], s["charged"], s["started"]), ("Ready", None, 1427.23, 1000.0))
        c.say(2)
        self.assertIsNotNone(c.s.sessions()[0]["ended"])

    def test_trickle_is_not_another_battery(self):
        c = Charger()
        c.say(5, _1=("Charge", "Charging", 56, 1.466, 0.512, 1418.69, 0))
        c.s.packet(c.t, self.not_running("1", "Charge", "Ready", 56, 1.443, 0, 1427.23, 0))
        c.t += 7200
        c.say(60, _1=("Trickle", "Charging", 56, 1.40, 0.05, 1427.23, 0))
        [s] = c.s.sessions()
        self.assertEqual((s["program"], s["mode"], s["charged"], s["ended"]), ("Charge", "Ready", 1427.23, None))

    def test_next_battery_in_the_slot_of_a_full_one(self):
        c = Charger()
        c.s.packet(c.t, self.not_running("1", "Charge", "Ready", 56, 1.443, 0, 1427.23, 0))
        c.t += 1
        c.say(3, _1=("Charge", "Charging", 0, 1.2, 0.5, 0, 0))
        self.assertEqual([s["mode"] for s in c.s.sessions()], ["Charging", "Ready"])

    def test_refused_battery(self):
        c = Charger()
        c.say(5, _1=("Charge", "Charging", 0, 1.5, 0.5, 0, 0))
        c.s.packet(c.t, self.not_running("1", "Error", "Error", 0, 1.5, 0, 0, 0))
        [s] = c.s.sessions()
        self.assertEqual((s["error"], c.s.refused), (1, {"1": s["id"]}))
        c.say(1)
        self.assertEqual((c.s.refused, c.s.sessions()[0]["ended"] is None), ({}, False))


class Restart(unittest.TestCase):
    def test_the_charger_sleeps_while_the_program_starts_again(self):
        c = Charger()
        c.say(5, _3=("Cycle", "Charging", 694, 1.55, 1.0, 2448, 2159), _1=("Charge", "Charging", 3, 1.4, 0.5, 20, 0))
        c.say(5, _3=("Cycle", "Ready", 694, 1.525, 0, 2448, 2159))
        app = App(c.s)
        d = app.live()
        self.assertEqual((d["connected"], d["busy"], d["at"], [s["slot"] for s in d["slots"] if s["in"]]), (False, False, 1009.0, ["3"]))
        self.assertEqual((d["slots"][2]["mode"], d["slots"][2]["v"], d["slots"][2]["charged"]), ("Ready", 1.525, 2448))

    def test_silence_in_the_middle_of_a_charge(self):
        c = Charger()
        c.say(5, _1=("Charge", "Charging", 3, 1.4, 0.5, 20, 0))
        self.assertTrue(App(c.s).live()["busy"])

    def test_empty_database(self):
        self.assertEqual(App(Store(":memory:")).live()["slots"], [])


class Batteries(unittest.TestCase):
    def setUp(self):
        self.c = Charger()
        self.s = self.c.s
        self.m = self.s.save_model(None, "Acme", "Ready", "AA", "NiMH LSD", 2000)

    def test_add_and_assign(self):
        self.assertEqual(self.s.add(self.m, 3, bought="2026"), [1, 2, 3])
        self.assertEqual(self.s.add(self.m, 1), [4])
        self.c.say(5, _1=("Charge", "Charging", 0, 1.3, 0.5, 0, 0), _2=("Charge", "Charging", 0, 1.3, 0.5, 0, 0))
        one, two = self.s.open["1"]["id"], self.s.open["2"]["id"]
        self.s.assign(one, 2)
        self.assertEqual([(b["no"], b["sessions"]) for b in self.s.batteries()], [(1, 0), (2, 1), (3, 0), (4, 0)])
        self.s.assign(two, 2)
        self.assertEqual((self.s.open["1"]["battery"], self.s.open["2"]["battery"]), (None, 2))
        self.assertRaises(ValueError, self.s.assign, one, 99)

    def charging(self, *slots):
        self.c.say(3, **{"_" + n: ("Charge", "Charging", 0, 1.3, 0.5, 0, 0) for n in slots})

    def where(self):
        return {slot: cur["battery"] for slot, cur in self.s.open.items()}

    def test_scan_fills_the_slots_in_order(self):
        self.s.add(self.m, 5)
        self.charging("1", "3", "4")
        self.s.scan(11, self.c.t, [5, 2, 3])
        self.assertEqual(self.where(), {"1": 5, "3": 2, "4": 3})
        self.assertIsNone(self.s.last_scan())
        self.s.assign(self.s.open["1"]["id"], 1)
        self.s.scan(11, self.c.t, [5, 2, 3])          # the phone sends it again: nothing happens
        self.assertEqual(self.where()["1"], 1)

    def test_scan_with_a_9_volt_block(self):
        self.s.add(self.m, 2)
        self.s.add(self.s.save_model(None, "Acme", "Block", "9V", "NiMH", 200), 1)
        self.charging("2", "3", "A")
        self.s.scan(11, self.c.t, [3, 2, 1])          # wherever the block is in the picture
        self.assertEqual(self.where(), {"2": 2, "3": 1, "A": 3})
        self.charging("2", "3", "4")
        self.s.scan(12, self.c.t, [3, 2, 1])
        self.assertEqual(self.s.last_scan()["problem"], "the charger had 0 9 V blocks, the scan 1")

    def test_corrected_scan_swaps(self):
        self.s.add(self.m, 3)
        self.charging("1", "3", "4")
        self.s.scan(11, self.c.t, [2, 3, 1])
        self.s.scan(12, self.c.t, [1, 3, 2])
        self.assertEqual(self.where(), {"1": 1, "3": 3, "4": 2})

    def test_scan_that_does_not_fit_changes_nothing(self):
        self.s.add(self.m, 3)
        self.charging("1", "2")
        self.s.scan(11, self.c.t, [1, 2, 3])
        self.assertEqual((self.where(), self.s.last_scan()["problem"]), ({"1": None, "2": None}, "the charger had 2 batteries, the scan 3"))
        self.s.scan(12, self.c.t, [1, 77])
        self.assertEqual((self.where()["1"], self.s.last_scan()["problem"]), (None, "77 is not in the list yet"))

    def test_scan_before_the_charger_noticed(self):
        self.s.add(self.m, 2)
        self.charging("1")
        self.s.scan(11, self.c.t, [1, 2])
        self.c.t += 30
        self.charging("1", "2")
        self.assertEqual((self.where(), self.s.last_scan()), ({"1": 1, "2": 2}, None))

    def test_scan_collected_after_the_batteries_are_gone(self):
        self.s.add(self.m, 2)
        self.charging("1")
        at = self.c.t - 1
        self.c.t += 60
        self.charging()
        self.charging("1")
        self.s.scan(11, at, [2])
        self.assertEqual([x["battery"] for x in self.s.sessions()], [None, 2])

    def again(self, wait, volts, before=("Charge", "Ready", 81, 1.5, 0, 692, 0)):
        """4604 on 2026-12-24: full, out, and back in to start CYCLE."""
        self.s.add(self.m, 2)
        self.c.say(3, _3=("Charge", "Charging", 80, 1.517, 0.5, 690, 0))
        self.s.assign(self.s.open["3"]["id"], 2)
        self.c.say(3, _3=before)
        self.c.say(wait)
        self.c.say(3, _3=("Cycle", "Charging", 0, volts, 1.0, 0, 0))
        return self.s.guess.get("3"), self.s.open["3"]["battery"]

    def test_full_battery_put_back(self):
        self.assertEqual(self.again(18, 1.495), (2, None))          # a question, not an answer

    def test_not_the_same_after_a_long_time(self):
        self.assertEqual(self.again(80, 1.495), (None, None))

    def test_an_empty_one_came_instead(self):
        self.assertEqual(self.again(18, 1.2), (None, None))

    def test_taken_out_early_is_no_hint(self):
        self.assertEqual(self.again(18, 1.495, ("Charge", "Charging", 81, 1.5, 0.5, 692, 0)), (None, None))

    def test_the_question_ends_with_the_battery(self):
        self.again(18, 1.495)
        self.c.say(3)
        self.assertEqual(self.s.guess, {})

    def test_new_or_used(self):
        self.s.add(self.m, 1)
        self.s.add(self.m, 1, fresh=True)
        self.assertEqual([b["fresh"] for b in self.s.batteries()], [0, 1])
        self.s.save_battery(1, self.m, "", "", 0, 1)
        self.assertEqual([b["fresh"] for b in self.s.batteries()], [1, 1])

    def test_numbers_are_not_taken_twice(self):
        self.s.add(self.m, 1, first=5)
        self.assertRaises(ValueError, self.s.add, self.m, 3, 4)
        self.assertEqual([b["no"] for b in self.s.batteries()], [5])

    def test_same_type_is_one_type(self):
        self.assertEqual(self.s.save_model(None, "Acme", "Ready", "AA", "NiMH LSD", 2000), self.m)
        other = self.s.save_model(None, "Acme", "Ready", "AAA", "NiMH LSD", 800)
        self.assertRaises(ValueError, self.s.save_model, other, "Acme", "Ready", "AA", "NiMH LSD", 2000)
        self.assertRaises(ValueError, self.s.save_model, None, "Acme", "", "AA", "Alkaline", 2000)

    def test_only_mistakes_can_be_deleted(self):
        self.s.add(self.m, 2)
        self.assertRaises(ValueError, self.s.delete, "model", self.m)
        self.c.say(5, _1=("Charge", "Charging", 0, 1.3, 0.5, 0, 0))
        self.s.assign(self.s.open["1"]["id"], 1)
        self.assertRaises(ValueError, self.s.delete, "battery", 1)
        self.s.delete("battery", 2)
        self.assertEqual([b["no"] for b in self.s.batteries()], [1])

    def test_new_number_keeps_the_history(self):
        self.s.add(self.m, 2, first=4601)
        self.c.say(5, _1=("Charge", "Charging", 0, 1.3, 0.5, 0, 0))
        self.s.assign(self.s.open["1"]["id"], 4601)
        self.assertRaises(ValueError, self.s.renumber, 4601, 4602)
        self.s.renumber(4601, 1)
        self.assertEqual(([(b["no"], b["sessions"]) for b in self.s.batteries()], self.s.open["1"]["battery"]), ([(1, 1), (4602, 0)], 1))

    def test_warnings(self):
        no = {t: self.s.add(self.s.save_model(None, "Acme", t, "AA", t, 2000), 1)[0] for t in ("NiMH", "NiZn", "Li-ion")}
        w = lambda slot, tech, chemistry: (self.s.warning(slot, no[tech], chemistry) or [None])[0]
        self.assertEqual([w("1", "NiMH", "NiMH"), w("1", "NiZn", "NiZn"), w("1", "Li-ion", "NiMH"), w("1", "NiMH", "NiZn"),
                          w("1", "NiZn", "NiMH"), w("A", "NiMH", "NiMH")], [None, None, True, True, False, False])
        self.assertIsNone(self.s.warning("1", None, "NiMH"))


if __name__ == "__main__":
    unittest.main()
