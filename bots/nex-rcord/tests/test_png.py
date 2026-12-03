from __future__ import annotations

import os
import random
import struct
import tempfile
import time
import unittest
import zlib
from pathlib import Path

from nex_rcord.core.png_engine import (
    CARD_HEIGHT,
    CARD_WIDTH,
    Canvas,
    CardData,
    Gradient,
    PngError,
    RgbaImage,
    active,
    decode,
    draw_card,
    encode,
    encode_rgb,
    initials_of,
    inspect,
    load_avatar,
    pillow_available,
    render_card,
)
from nex_rcord.core.png_engine import font
from nex_rcord.core.png_engine.codec import SIGNATURE

SAMPLE = CardData(
    title="Élodie Garçon",
    subtitle="Modératrice · « Café des modos »",
    lines=("Niveau 12 · 4 850 XP", "Été, forêt, œuvre, ÀÉÎÕÜ çà"),
    initials=initials_of("Élodie Garçon"),
    progress=0.62,
    progress_label="62 %",
)


def raw_idat(data: bytes) -> bytes:
    position = 8
    payload = b""
    while position < len(data):
        length = struct.unpack(">I", data[position : position + 4])[0]
        kind = data[position + 4 : position + 8]
        if kind == b"IDAT":
            payload += data[position + 8 : position + 8 + length]
        position += 12 + length
    return zlib.decompress(payload)


class Encoding(unittest.TestCase):
    def test_round_trip_of_a_small_image(self) -> None:
        rgb = bytes(range(256)) * 3
        data = encode_rgb(16, 16, rgb)
        self.assertTrue(data.startswith(SIGNATURE))
        info = inspect(data)
        self.assertEqual((info.width, info.height, info.bit_depth, info.color_type), (16, 16, 8, 2))
        self.assertEqual(info.chunks, ("IHDR", "IDAT", "IEND"))
        image = decode(data)
        self.assertEqual(image.pixels[0:4], bytes((rgb[0], rgb[1], rgb[2], 255)))

    def test_corruption_is_detected(self) -> None:
        data = bytearray(encode_rgb(4, 4, bytes(48)))
        data[20] ^= 0xFF
        with self.assertRaises(PngError):
            inspect(bytes(data))
        with self.assertRaises(PngError):
            inspect(b"GIF89a")

    def test_oversized_images_are_refused(self) -> None:
        with self.assertRaises(PngError):
            Canvas(5000, 10)
        header = struct.pack(">IIBBBBB", 2048, 2048, 8, 2, 0, 0, 0)
        chunk = struct.pack(">I", len(header)) + b"IHDR" + header + struct.pack(">I", zlib.crc32(b"IHDR" + header))
        end = struct.pack(">I", 0) + b"IEND" + struct.pack(">I", zlib.crc32(b"IEND"))
        with self.assertRaises(PngError):
            decode(SIGNATURE + chunk + end)


class Drawing(unittest.TestCase):
    def test_shapes_paint_where_expected(self) -> None:
        canvas = Canvas(60, 40, (0, 0, 0))
        canvas.rect(0, 0, 10, 10, (255, 0, 0))
        canvas.circle(40, 20, 8, (0, 255, 0))
        canvas.rounded_rect(2, 25, 30, 12, 6, Gradient((0, 0, 255), (255, 255, 255), (2, 25, 30, 12)))
        canvas.progress(2, 2, 50, 4, 0.5, (40, 40, 40), (250, 200, 0))
        self.assertEqual(canvas.pixel(5, 8), (255, 0, 0))
        self.assertEqual(canvas.pixel(40, 20), (0, 255, 0))
        self.assertEqual(canvas.pixel(0, 39), (0, 0, 0))
        edge = canvas.pixel(32, 20)
        self.assertTrue(0 < edge[1] < 255)

    def test_curves_and_noise_for_captchas(self) -> None:
        canvas = Canvas(80, 30, (255, 255, 255))
        canvas.curve([(0, 15), (40, -10), (80, 15)], 2, (0, 0, 0))
        painted = canvas.noise(0, 0, 80, 30, 0.1, [(200, 0, 0), (0, 0, 200)], random.Random(7))
        self.assertEqual(painted, 240)
        self.assertNotEqual(canvas.pixel(40, 3), (255, 255, 255))

    def test_text_is_antialiased_and_accents_are_drawn(self) -> None:
        canvas = Canvas(120, 40, (0, 0, 0))
        canvas.text(2, 4, "Éçà", (255, 255, 255), scale=3)
        values = {canvas.pixel(x, y)[0] for x in range(120) for y in range(40)}
        self.assertIn(255, values)
        self.assertTrue(any(0 < value < 255 for value in values))
        plain = font.bitmap("E")
        accented = font.bitmap("É")
        self.assertNotEqual(plain, accented)
        self.assertEqual(font.bitmap("Ü", bold=True)[0:2], font.bitmap("Ü", bold=True)[0:2])

    def test_french_alphabet_is_fully_supported(self) -> None:
        letters = "àâäçéèêëîïôöùûüÿœæÀÂÄÇÉÈÊËÎÏÔÖÙÛÜŸŒÆ«»’…–—€°"
        unsupported = [letter for letter in letters if not font.supported(letter)]
        self.assertEqual(unsupported, [])
        self.assertEqual(font.measure("a" + chr(0x202F) + "b", 2), font.measure("a b", 2))
        self.assertFalse(font.supported(chr(0x4E2D)))

    def test_long_text_is_fitted_with_an_ellipsis(self) -> None:
        fitted = font.fit("Un pseudonyme vraiment beaucoup trop long pour la carte", 3, 200)
        self.assertTrue(fitted.endswith(chr(0x2026)))
        self.assertLessEqual(font.measure(fitted, 3), 200)

    def test_initials(self) -> None:
        self.assertEqual(initials_of("élodie garçon"), "ÉG")
        self.assertEqual(initials_of("nex"), "NE")
        self.assertEqual(initials_of("___"), "?")


class Cards(unittest.TestCase):
    def test_sample_card_is_written_and_valid(self) -> None:
        with tempfile.TemporaryDirectory() as folder:
            target = Path(folder) / "carte-exemple.png"
            target.write_bytes(render_card(SAMPLE, "pure"))
            data = target.read_bytes()
            self.assertEqual(data[:8], SIGNATURE)
            info = inspect(data)
            self.assertEqual((info.width, info.height), (CARD_WIDTH, CARD_HEIGHT))
            raw = raw_idat(data)
            self.assertEqual(len(raw), (CARD_WIDTH * 3 + 1) * CARD_HEIGHT)
            self.assertEqual(len({raw[index] for index in range(0, len(raw), CARD_WIDTH * 3 + 1)}), 1)

    def test_card_renders_under_one_second(self) -> None:
        started = time.perf_counter()
        canvas = draw_card(SAMPLE)
        data = encode(canvas, "pure")
        elapsed = time.perf_counter() - started
        self.assertLess(elapsed, 1.0)
        self.assertGreater(len(data), 1000)

    def test_avatar_is_drawn_in_a_circle(self) -> None:
        avatar = load_avatar(encode_rgb(32, 32, bytes((200, 30, 30)) * 1024), 96, "pure")
        self.assertIsInstance(avatar, RgbaImage)
        canvas = draw_card(CardData(title="Avatar", avatar=avatar))
        colors = {canvas.pixel(x, y) for x in range(40, 200) for y in range(60, 220)}
        self.assertIn((200, 30, 30), colors)
        self.assertIsNone(load_avatar(b"pas une image", 96, "pure"))

    @unittest.skipUnless(pillow_available(), "Pillow is not installed")
    def test_pillow_backend_gives_the_same_pixels(self) -> None:
        pure = decode(render_card(SAMPLE, "pure"))
        pillow = decode(render_card(SAMPLE, "pillow"))
        self.assertEqual((pillow.width, pillow.height), (CARD_WIDTH, CARD_HEIGHT))
        self.assertEqual(pure.pixels, pillow.pixels)

    def test_backend_can_be_forced_to_pure(self) -> None:
        previous = os.environ.get("NEX_PNG_BACKEND")
        os.environ["NEX_PNG_BACKEND"] = "pure"
        try:
            self.assertEqual(active("auto"), "pure")
        finally:
            if previous is None:
                os.environ.pop("NEX_PNG_BACKEND", None)
            else:
                os.environ["NEX_PNG_BACKEND"] = previous


if __name__ == "__main__":
    unittest.main()
