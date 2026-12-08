"""Targeted ICO/generator checks and seven one-to-one Rust decoder tests.

Run through dh_test_run.py. All generated files and the standalone rustc test
binary live under TMPDIR; Cargo and the existing target directory are untouched.
"""
import os
from pathlib import Path
import shutil
import struct
import subprocess
import sys
import tempfile
import unittest

ASSETS = Path(__file__).resolve().parent
SOURCE = ASSETS.parent / "app_icon.rs"
SIZES = (16, 32, 48, 256)


def scratch_directory(prefix):
    # Require the job's scratch root instead of silently falling back to /tmp.
    root = Path(os.environ["TMPDIR"])
    if not root.is_dir():
        raise RuntimeError("TMPDIR must name an existing scratch directory")
    return tempfile.TemporaryDirectory(prefix=prefix, dir=root)


def entries(data):
    count = struct.unpack_from("<H", data, 4)[0]
    result = []
    for index in range(count):
        width, height, colors, reserved, planes, bits, length, offset = (
            struct.unpack_from("<BBBBHHII", data, 6 + 16 * index)
        )
        result.append((width or 256, height or 256, colors, reserved,
                       planes, bits, length, offset))
    return result


class IconAssetTests(unittest.TestCase):
    def test_directory_has_required_sizes_and_complete_nonoverlapping_payloads(self):
        data = (ASSETS / "zalo-toast.ico").read_bytes()
        self.assertEqual(struct.unpack_from("<HHH", data), (0, 1, 4))
        images = entries(data)
        self.assertEqual(tuple(image[0] for image in images), SIZES)
        end = 6 + 16 * len(images)
        for width, height, colors, reserved, planes, bits, length, offset in images:
            self.assertEqual((width, colors, reserved, planes, bits),
                             (height, 0, 0, 1, 32))
            self.assertEqual(offset, end, "payload gap/overlap")
            self.assertLessEqual(offset + length, len(data))
            end = offset + length
        self.assertEqual(end, len(data), "unreferenced trailing bytes")

    def test_dib_headers_lengths_and_and_masks(self):
        data = (ASSETS / "zalo-toast.ico").read_bytes()
        for width, height, _, _, _, _, length, offset in entries(data):
            header = struct.unpack_from("<IiiHHIIiiII", data, offset)
            xor_length = width * height * 4
            stride = ((width + 31) // 32) * 4
            self.assertEqual(header, (40, width, height * 2, 1, 32, 0,
                                      xor_length, 0, 0, 0, 0))
            self.assertEqual(length, 40 + xor_length + stride * height)
            mask_start = offset + 40 + xor_length
            for y in range(height):
                for x in range(width):
                    alpha = data[offset + 40 + (y * width + x) * 4 + 3]
                    masked = bool(data[mask_start + y * stride + x // 8]
                                  & (0x80 >> (x % 8)))
                    self.assertEqual(masked, alpha == 0)
                for x in range(width, stride * 8):
                    self.assertFalse(data[mask_start + y * stride + x // 8]
                                     & (0x80 >> (x % 8)))

    def test_each_size_has_transparency_antialiasing_and_original_palette(self):
        data = (ASSETS / "zalo-toast.ico").read_bytes()
        for width, height, _, _, _, _, _, offset in entries(data):
            pixels = [tuple(data[at:at + 4]) for at in
                      range(offset + 40, offset + 40 + width * height * 4, 4)]
            self.assertIn((0, 0, 0, 0), pixels)
            self.assertIn((255, 255, 255, 255), pixels)
            self.assertIn((73, 194, 255, 255), pixels)  # Amber in BGRA.
            self.assertTrue(any(0 < pixel[3] < 255 for pixel in pixels))
            self.assertTrue(any(pixel[0] > pixel[2] and pixel[3] == 255
                                for pixel in pixels))  # Violet tile.

    def test_generator_is_reproducible_and_writes_beside_script(self):
        with scratch_directory("toast-icon-generator-") as directory:
            root = Path(directory)
            script_dir = root / "assets"
            script_dir.mkdir()
            script = script_dir / "generate_icon.py"
            shutil.copyfile(ASSETS / "generate_icon.py", script)
            expected = (ASSETS / "zalo-toast.ico").read_bytes()
            for _ in range(2):
                completed = subprocess.run([sys.executable, "-B", str(script)],
                                           cwd=root, capture_output=True,
                                           text=True, timeout=45)
                self.assertEqual(completed.returncode, 0, completed.stderr)
                output = script.with_name("zalo-toast.ico")
                self.assertEqual(output.read_bytes(), expected)
                self.assertIn(str(output), completed.stdout)
                self.assertFalse((root / "zalo-toast.ico").exists())
                output.unlink()


class RustIconTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        directory = scratch_directory("toast-icon-rust-")
        cls.addClassCleanup(directory.cleanup)
        cls.binary = Path(directory.name) / "app_icon_tests"
        completed = subprocess.run(
            ["rustc", "--edition=2021", "--test", str(SOURCE), "-o", str(cls.binary)],
            capture_output=True, text=True, timeout=45,
        )
        if completed.returncode:
            raise AssertionError("rustc test compilation failed:\n" +
                                 completed.stdout + completed.stderr)

    def run_rust_case(self, name):
        completed = subprocess.run(
            [str(self.binary), "--exact", "tests::" + name, "--nocapture"],
            capture_output=True, text=True, timeout=10,
        )
        evidence = completed.stdout + completed.stderr
        self.assertEqual(completed.returncode, 0, evidence)
        self.assertIn("running 1 test", evidence)
        self.assertIn("1 passed; 0 failed", evidence)

    def test_embedded_directory_has_all_required_sizes(self):
        self.run_rust_case("embedded_directory_has_all_required_sizes")

    def test_selects_exact_larger_and_largest_images(self):
        self.run_rust_case("selects_exact_larger_and_largest_images")

    def test_rejects_short_or_invalid_headers(self):
        self.run_rust_case("rejects_short_or_invalid_headers")

    def test_rejects_truncated_payload_and_directory_overlap(self):
        self.run_rust_case("rejects_truncated_payload_and_directory_overlap")

    def test_rejects_mutually_overlapping_payloads_with_valid_dib_metadata(self):
        self.run_rust_case("rejects_mutually_overlapping_payloads_with_valid_dib_metadata")

    def test_rejects_compressed_or_mismatched_dib(self):
        self.run_rust_case("rejects_compressed_or_mismatched_dib")

    def test_rgba_is_top_down_with_transparency_and_original_colors(self):
        self.run_rust_case("rgba_is_top_down_with_transparency_and_original_colors")


if __name__ == "__main__":
    unittest.main()
