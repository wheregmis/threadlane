#!/usr/bin/env python3
"""Verify the exact source/provisioner/worker relay identity contract."""
import importlib.util
from pathlib import Path
import tempfile
import unittest

SOURCE = Path(__file__).resolve().parent.parent
SPEC = importlib.util.spec_from_file_location("provision", SOURCE / "scripts" / "provision-verifier-linux.py")
PROVISION = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(PROVISION)
BUILD = "a" * 40


class ReleaseIdentity(unittest.TestCase):
    def test_current_exact_source_and_worker(self):
        PROVISION.check_release_identity(SOURCE, BUILD, {"build": BUILD, "relay": PROVISION.RELAY})

    def test_old_future_invalid_and_different_build_fail(self):
        for relay in (45, 51, 52, PROVISION.RELAY + 1, str(PROVISION.RELAY), float(PROVISION.RELAY), None):
            with self.subTest(relay=relay), self.assertRaises(ValueError):
                PROVISION.check_release_identity(SOURCE, BUILD, {"build": BUILD, "relay": relay})
        for stamp in ([], {}, {"build": "b" * 40, "relay": PROVISION.RELAY}):
            with self.subTest(stamp=stamp), self.assertRaises(ValueError):
                PROVISION.check_release_identity(SOURCE, BUILD, stamp)

    def test_default_station_profile_is_reader_only_and_candidate_is_opt_in(self):
        reader = {"version": PROVISION.READER, "launcher": "/home/t/threadlane-git-launcher"}
        default = PROVISION.station_profile("office", BUILD, "/home/t/blood", "c" * 64, "d" * 64, reader)
        self.assertNotIn("candidate", default)
        candidate = {"version": "threadlane-publication-candidate-linux-v1",
                     "launcher": "/home/t/threadlane-candidate-launcher"}
        opted = PROVISION.station_profile("office", BUILD, "/home/t/blood", "c" * 64,
                                          "d" * 64, reader, candidate)
        self.assertEqual(opted["candidate"], candidate)
        self.assertEqual(opted["reader"], reader)

    def test_source_pin_drift_and_duplicate_fail_even_when_worker_matches(self):
        with tempfile.TemporaryDirectory() as directory:
            source = Path(directory)
            (source / "blood").mkdir()
            relay = source / "blood" / "relay.blood"
            for text in (
                "const RELAY_VERSION: u64 = 51\n",
                f"const RELAY_VERSION: u64 = {PROVISION.RELAY + 1}\n",
                f"const RELAY_VERSION: u64 = {PROVISION.RELAY}\n" * 2,
                "// missing declaration\n",
            ):
                relay.write_text(text)
                with self.subTest(source=text), self.assertRaises(ValueError):
                    PROVISION.check_release_identity(source, BUILD, {"build": BUILD, "relay": PROVISION.RELAY})


if __name__ == "__main__":
    unittest.main()
