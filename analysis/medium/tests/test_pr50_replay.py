import gzip
import json
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest

from pr50_replay import replay_timing


ANALYSIS = Path(__file__).resolve().parents[2]
ARCHIVE = ANALYSIS / "medium/6d1f8dcd-1b41-4a65-a5cf-990683f69267"
DEV = ANALYSIS / "dev/hal-strcmp"
RAM_RUN = "27bc36f5-7c9a-461f-bb1e-95b7a54e59ac"


class DevReplayTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        with gzip.open(DEV / "runs.jsonl.gz", "rt") as stream:
            cls.records = [json.loads(line) for line in stream]
        cls.admitted = json.loads((ARCHIVE / "full-settlement.json").read_text())["accepted_run_ids"]

    def test_intact_archive_replays_all_conditions_and_pilots(self):
        result = replay_timing(ARCHIVE, self.admitted, DEV)["dev"]
        self.assertEqual(result["raw_runs"], 22)
        self.assertEqual(sorted(len(group["runs"]) for group in result["comparison"]), [1, 1, 5, 5, 5, 5])

    def test_rejects_plausible_archive_mutations(self):
        def wrong_firmware(run):
            run["firmware_sha256"] = self.records[0]["firmware_sha256"]

        def missing_batch(run):
            run["batches"].pop()
            run["expected_batches"] -= 1

        def foreign_snapshots(run):
            # Another run of the same condition keeps boot and Firmware ELF fixed.
            peer = next(record for record in self.records
                        if record["boot"] == run["boot"] and record["run_id"] != RAM_RUN)
            run["metrics_hex"] = peer["metrics_hex"]

        def wrong_request(run):
            run["request_sha256"] = "00" * 32

        def wrong_golden(run):
            run["golden_sha256"] = "00" * 32
            for batch in run["batches"]:
                batch["output_sha256"] = run["golden_sha256"]

        for mutation, field in (
            (wrong_firmware, "firmware_sha256"),
            (missing_batch, "batch count"),
            (foreign_snapshots, "Metrics run_id"),
            (wrong_request, "request_sha256"),
            (wrong_golden, "golden_sha256"),
        ):
            with self.subTest(mutation=mutation.__name__), tempfile.TemporaryDirectory() as path:
                copy = Path(path)
                shutil.copyfile(DEV / "timing.json", copy / "timing.json")
                with gzip.open(copy / "runs.jsonl.gz", "wt") as stream:
                    for record in self.records:
                        run = json.loads(json.dumps(record))
                        if run["run_id"] == RAM_RUN:
                            mutation(run)
                        print(json.dumps(run), file=stream)
                medium = ANALYSIS / "medium"
                output = copy / "output"
                result = subprocess.run(
                    [sys.executable, str(medium / "pr50_replay.py"), str(ARCHIVE),
                     str(medium / "pr50/network-trace-bytes.json"), str(copy), str(output)],
                    capture_output=True, text=True,
                )
                self.assertNotEqual(result.returncode, 0)
                self.assertRegex(result.stderr, f"{RAM_RUN}.*{field}")
                self.assertFalse(output.exists())
