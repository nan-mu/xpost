"""Check that Firewall delivery requires a submitted legal token."""

import unittest

from network_sample_statistics import derive


class FirewallReplayTest(unittest.TestCase):
    def test_foreign_token_cannot_count_as_legal_delivery(self):
        hit = "192.0.2.1"
        row = {
            "run_id": "00000000-0000-0000-0000-000000000000",
            "experiment": "firewall",
            "send_elapsed_ns": 1_000_000_000,
            "sends": [(10, 0, 0, True, "legal"), (11, 0, 0, True, "illegal")],
            "condition": {"medium_identity": {"input": {"firewall_hit": hit}, "volume": "all"}},
            "observation": {
                "before_blacklist": {hit: 0},
                "after_blacklist": {hit: 1},
                "firewall_tokens": [2, 2],
            },
        }
        self.assertEqual(derive(row)["matched_legal"], 1)
        row["observation"]["firewall_tokens"] = [3]
        with self.assertRaisesRegex(ValueError, "does not match submitted legal probes"):
            derive(row)
        # Paired diagnostics use the Medium token sequence.
        row["condition"] = {"blacklist": [hit]}
        row["observation"]["firewall_tokens"] = [10]
        self.assertEqual(derive(row)["matched_legal"], 1)
