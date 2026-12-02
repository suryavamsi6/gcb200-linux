import tempfile
import unittest
from pathlib import Path
from unittest import mock

import gcb200


class ParseNvidiaSmiTest(unittest.TestCase):
    def test_valid(self):
        self.assertEqual(gcb200.parse_nvidia_smi("54, 12\n"), (54.0, 12.0))

    def test_not_available(self):
        self.assertIsNone(gcb200.parse_nvidia_smi("[N/A], [N/A]\n"))

    def test_wrong_field_count(self):
        self.assertIsNone(gcb200.parse_nvidia_smi("54\n"))
        self.assertIsNone(gcb200.parse_nvidia_smi("54, 12, 3\n"))

    def test_non_finite(self):
        self.assertIsNone(gcb200.parse_nvidia_smi("nan, 12\n"))

    def test_empty(self):
        self.assertIsNone(gcb200.parse_nvidia_smi(""))

    def test_gpu_stats_falls_back_to_amdgpu(self):
        with mock.patch.object(
            gcb200.subprocess, "check_output", return_value="[N/A], [N/A]\n"
        ), mock.patch.object(gcb200, "amdgpu_temp_c", return_value=48.0):
            self.assertEqual(gcb200.gpu_stats(), (48.0, 0.0))


class ReadHwmonTempTest(unittest.TestCase):
    def test_skips_unparseable_input(self):
        with tempfile.TemporaryDirectory() as d:
            hwmon = Path(d)
            (hwmon / "temp1_input").write_text("[N/A]\n")
            (hwmon / "temp1_label").write_text("Tctl\n")
            (hwmon / "temp2_input").write_text("45000\n")
            self.assertEqual(gcb200._read_hwmon_temp(hwmon), 45.0)

    def test_all_unparseable(self):
        with tempfile.TemporaryDirectory() as d:
            hwmon = Path(d)
            (hwmon / "temp1_input").write_text("garbage\n")
            self.assertIsNone(gcb200._read_hwmon_temp(hwmon))


if __name__ == "__main__":
    unittest.main()
