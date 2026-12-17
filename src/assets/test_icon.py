"""Targeted ICO/generator checks and one-to-one Rust decoder tests.

Covers the four connection-state variants (green/yellow/red/gray), the static
exe copy (gray), and the standalone rustc tests of src/app_icon.rs.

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
SIZES = (16, 24, 32, 48, 64, 128, 256)
# Variant -> expected pure dot fill colour in BGRA file order
# (from src/assets/generate_icon.py DOTS).
VARIANTS = {
    "green": (89, 199, 52, 255),
    "yellow": (73, 194, 255, 255),  # Original icon-a amber, unchanged.
    "red": (82, 82, 255, 255),
    "gray": (185, 170, 160, 255),
}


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


def bgra_pixel(data, width, offset, x, y):
    """x,y are top-down pixel coordinates; DIB rows are bottom-up."""
    at = offset + 40 + ((width - 1 - y) * width + x) * 4
    return tuple(data[at:at + 4])


class IconAssetTests(unittest.TestCase):
    def variant_files(self):
        return {name: ASSETS / f"zalo-toast-{name}.ico" for name in VARIANTS}

    def test_every_variant_directory_has_required_sizes_and_complete_payloads(self):
        for name, path in self.variant_files().items():
            with self.subTest(variant=name):
                data = path.read_bytes()
                self.assertEqual(struct.unpack_from("<HHH", data), (0, 1, 7))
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

    def test_static_exe_ico_is_the_gray_variant(self):
        self.assertEqual((ASSETS / "zalo-toast.ico").read_bytes(),
                         (ASSETS / "zalo-toast-gray.ico").read_bytes())

    def test_dib_headers_lengths_and_and_masks(self):
        for name, path in self.variant_files().items():
            data = path.read_bytes()
            for width, height, _, _, _, _, length, offset in entries(data):
                with self.subTest(variant=name, size=width):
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

    def test_each_size_has_transparency_antialiasing_and_variant_dot_color(self):
        for name, path in self.variant_files().items():
            data = path.read_bytes()
            fill = VARIANTS[name]
            for width, height, _, _, _, _, _, offset in entries(data):
                with self.subTest(variant=name, size=width):
                    pixels = [tuple(data[at:at + 4]) for at in
                              range(offset + 40, offset + 40 + width * height * 4, 4)]
                    self.assertIn((0, 0, 0, 0), pixels)
                    self.assertIn((255, 255, 255, 255), pixels)
                    if width >= 24:
                        self.assertIn(fill, pixels)
                    self.assertTrue(any(0 < pixel[3] < 255 for pixel in pixels))
                    self.assertTrue(any(pixel[0] > pixel[2] and pixel[3] == 255
                                        for pixel in pixels))  # Violet tile.

    def test_variants_differ_only_inside_the_dot(self):
        reference = (ASSETS / "zalo-toast-yellow.ico").read_bytes()
        ref_entries = entries(reference)
        for name, path in self.variant_files().items():
            if name == "yellow":
                continue
            data = path.read_bytes()
            for (width, _, _, _, _, _, _, offset), (_, _, _, _, _, _, _, ref_off) in zip(
                    entries(data), ref_entries):
                with self.subTest(variant=name, size=width):
                    changed = 0
                    for y in range(width):
                        for x in range(width):
                            px = (x + 0.5) / width
                            py = (y + 0.5) / width
                            near_dot = ((px - 0.79) ** 2 + (py - 0.20) ** 2) ** 0.5 <= 0.13 + 1.5 / width
                            a = bgra_pixel(data, width, offset, x, y)
                            b = bgra_pixel(reference, width, ref_off, x, y)
                            if not near_dot:
                                self.assertEqual(a, b, f"changed pixel outside dot at {x},{y}")
                            elif a != b:
                                changed += 1
                    self.assertGreater(changed, 0, "dot colour did not change")

    def test_generator_is_reproducible_and_writes_beside_script(self):
        with scratch_directory("toast-icon-generator-") as directory:
            root = Path(directory)
            script_dir = root / "assets"
            script_dir.mkdir()
            script = script_dir / "generate_icon.py"
            shutil.copyfile(ASSETS / "generate_icon.py", script)
            outputs = ["zalo-toast.ico"] + [f"zalo-toast-{name}.ico" for name in VARIANTS]
            expected = {name: (ASSETS / name).read_bytes() for name in outputs}
            for _ in range(2):
                completed = subprocess.run([sys.executable, "-B", str(script)],
                                           cwd=root, capture_output=True,
                                           text=True, timeout=120)
                self.assertEqual(completed.returncode, 0, completed.stderr)
                for name in outputs:
                    output = script.with_name(name)
                    self.assertEqual(output.read_bytes(), expected[name], name)
                    self.assertIn(str(output), completed.stdout)
                    self.assertFalse((root / name).exists())
                    output.unlink()


class RustIconTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        directory = scratch_directory("toast-icon-rust-")
        cls.addClassCleanup(directory.cleanup)
        cls.binary = Path(directory.name) / "app_icon_tests"
        completed = subprocess.run(
            ["rustc", "--edition=2021", "--test", str(SOURCE), "-o", str(cls.binary)],
            capture_output=True, text=True, timeout=60,
        )
        if completed.returncode:
            raise AssertionError("rustc test compilation failed:\n" +
                                 completed.stdout + completed.stderr)

    def run_rust_case(self, name):
        completed = subprocess.run(
            [str(self.binary), "--exact", "tests::" + name, "--nocapture"],
            capture_output=True, text=True, timeout=15,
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

    def test_each_connection_variant_parses_all_sizes_and_has_its_dot_color(self):
        self.run_rust_case("each_connection_variant_parses_all_sizes_and_has_its_dot_color")

    def test_static_ico_is_the_gray_variant(self):
        self.run_rust_case("static_ico_is_the_gray_variant")


if __name__ == "__main__":
    unittest.main()
