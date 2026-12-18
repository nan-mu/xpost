import unittest

from map_scale import reference, summarize


def samples(operation="read"):
    for n in (8, 32, 128):
        req, res = reference("map_array", operation, n)
        for repeat in (1, 2, 3):
            yield dict(run_id=f"{operation}-{n}-{repeat}", map_operation=operation, revision="test", release=None, boot_id=1,
                       config={"profile_hash": "fw", "mode": "hal", "workload": "map_array", "work_param": n, "samples_per_run": 5},
                       dut_windows=[dict(boot_id=1, arm_tick=0, freeze_tick=10000, clock_id="dut")], mode="hal", workload="map_array", hal_build={"cargo_feature":"map_array"},
                       sampling="scale", n=n, repeat=repeat, status="complete",
                       batches=[{"sample_index": i, "qualified": True, "return": 0, "status": 0,
                                 "expected_sha256": res, "actual_sha256": res,
                                 "input_sha256": req, "clock_boot": 1, "clock_hz": 1000000,
                                 "tick_bits": 64, "completed_rounds": 3, "begin_tick": 2000 * i, "clock_id": "dut",
                                 "end_tick": 2000 * i + 3 * (100 + repeat + 2 * n)} for i in range(5)])


class MapScaleTest(unittest.TestCase):
    def test_fixed_work_cancels_within_each_size_interval(self):
        series, _ = summarize([*samples(), *samples("write")])
        self.assertEqual([s["us_per_extra_operation"] for s in series["differences"]], [2, 2])
        self.assertEqual(series["points"][0]["sample_sd_us"], 1)

    def test_rejects_incomplete_or_mixed_series(self):
        rows = [*samples(), *samples("write")]
        with self.assertRaisesRegex(ValueError, "Missing"):
            summarize(rows[:-1])
        rows[-1]["config"]["profile_hash"] = "other"
        with self.assertRaisesRegex(ValueError, "Changed build"):
            summarize(rows)

    def test_missing_operation_or_out_of_window_batch(self):
        with self.assertRaisesRegex(ValueError, "Missing operation"):
            summarize(samples())
        rows = [*samples(), *samples("write")]
        rows[0]["dut_windows"][0]["freeze_tick"] = 2000
        with self.assertRaisesRegex(ValueError, "Invalid batch window"):
            summarize(rows)

    def test_read_and_write_cannot_share_or_exchange_evidence(self):
        rows = [*samples(), *samples("write")]
        self.assertEqual([g["operation"] for g in summarize(rows)], ["read", "write"])
        rows[-1]["map_operation"] = "read"
        with self.assertRaisesRegex(ValueError, "Changed input"):
            summarize(rows)
