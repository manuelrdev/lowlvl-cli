#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Offline schema tests. Synthetic inputs never go through the site writer."""
from pathlib import Path
import runpy
import unittest

sync = runpy.run_path(str(Path(__file__).with_name("sync-benchmarks.py")))


class Schema(unittest.TestCase):
    def setUp(self):
        sample = dict(samples=[1]*6, median=1, p95=1)
        self.data = dict(schema=1, build_profile="release", os_family="linux",
                         os_version="1", arch="x64", cpu_model="AMD Ryzen 7 9800X3D",
                         gpu_model="AMD Radeon RX 9070 XT", storage_type="SSD",
                         ram_total_gb=None, cpu_logical_cores=1, lowlvl_version="0.3.4",
                         measured_date_utc="2026-01-01", binary_bytes=1, binary_mb=.000001,
                         download_bytes=None, first_frame_ms=sample, cold_first_frame_ms=1,
                         fresh_process_ms=dict(sample, samples=[1]*7), ram_home_mb=None,
                         ram_monitor_open_mb=None, idle_cpu_pct=None)

    def test_standalone_scripts_match(self):
        here = Path(__file__).parent
        for os in ("linux", "macos"):
            self.assertEqual((here / f"bench-{os}.sh").read_text(), (here / "bench-unix.sh").read_text())

    def test_optional_readings(self):
        self.assertEqual(sync["validate"](self.data), "linux-x64")

    def test_reject_private_data(self):
        for text in ["user", "/Users/user", "lab.local", "00:aa:11:bb:22:cc", "10.1.1.1",
                     "secret@host", "SSID=password", "USB-serial"]:
            for field in ["cpu_model", "gpu_model", "os_version", "hostname", "username"]:
                with self.assertRaises(ValueError):
                    sync["validate"](dict(self.data, **{field: text}))

    def test_reject_bad_stats(self):
        for change in [dict(p95=2), dict(median=0), dict(samples=[float("nan")]), dict(samples=[])]:
            with self.assertRaises(ValueError):
                sync["validate"](dict(self.data, first_frame_ms=dict(self.data["first_frame_ms"], **change)))


if __name__ == "__main__":
    unittest.main()
