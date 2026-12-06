from __future__ import annotations

import io
import random
import struct
import time
import unittest
import zlib
from unittest import mock

from PIL import Image

from nex_rcord.core.png_engine import (
    CAPTCHA_HEIGHT,
    CAPTCHA_WIDTH,
    CARD_HEIGHT,
    CARD_WIDTH,
    CHART_HEIGHT,
    CHART_WIDTH,
    CardData,
    ChartData,
    PngError,
    RgbaImage,
    decode,
    draw_card,
    encode_rgb,
    hex_color,
    image_png,
    initials_of,
    inspect,
    load_avatar,
    load_image,
    render_captcha,
    render_card,
    render_chart,
)
from nex_rcord.core.png_engine import fonts
from nex_rcord.core.png_engine.cards import BACKGROUND_TOP, TEXT_LEFT
from nex_rcord.core.png_engine.codec import SIGNATURE

SAMPLE = CardData(
    title="Élodie Garçon",
    subtitle="Modératrice · « Café des modos »",
    lines=("Niveau 12 · 4 850 XP", "Été, forêt, œuvre, ÀÉÎÕÜ çà"),
    initials=initials_of("Élodie Garçon"),
    progress=0.62,
    progress_label="62 %",
)
RED = bytes((200, 30, 30))


def photo(width: int, height: int, kind: str) -> bytes:
    picture = Image.new("RGB", (width, height), (10, 120, 220))
    picture.paste((220, 40, 40), (0, 0, width // 2, height))
    buffer = io.BytesIO()
    picture.save(buffer, format=kind)
    return buffer.getvalue()


def ink(picture: Image.Image, box: tuple[int, int, int, int], near: tuple[int, int, int], spread: int = 40) -> int:
    region = picture.convert("RGB").crop(box)
    pixels = region.tobytes()
    return sum(1 for index in range(0, len(pixels), 3) if all(abs(pixels[index + channel] - near[channel]) <= spread for channel in range(3)))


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
        header = struct.pack(">IIBBBBB", 2048, 2048, 8, 2, 0, 0, 0)
        chunk = struct.pack(">I", len(header)) + b"IHDR" + header + struct.pack(">I", zlib.crc32(b"IHDR" + header))
        end = struct.pack(">I", 0) + b"IEND" + struct.pack(">I", zlib.crc32(b"IEND"))
        with self.assertRaises(PngError):
            decode(SIGNATURE + chunk + end)
        huge = struct.pack(">IIBBBBB", 30_000, 30_000, 8, 2, 0, 0, 0)
        bomb = SIGNATURE + struct.pack(">I", len(huge)) + b"IHDR" + huge + struct.pack(">I", zlib.crc32(b"IHDR" + huge)) + end
        self.assertIsNone(load_image(bomb, 96, 96))
        self.assertIsNone(load_image(photo(64, 64, "PNG"), 96, 96, max_bytes=10))
        self.assertIsNone(load_image(b"", 96, 96))
        self.assertIsNone(load_image(photo(64, 64, "PNG"), 0, 96))


class Fonts(unittest.TestCase):
    def test_the_bundled_font_is_a_real_typeface_shipped_with_its_licence(self) -> None:
        for path in (fonts.REGULAR, fonts.BOLD, fonts.FONT_DIR / "DejaVu-LICENSE.txt"):
            self.assertTrue(path.is_file(), str(path))
        self.assertGreater(fonts.REGULAR.stat().st_size, 500_000)
        self.assertIn("Bitstream Vera", (fonts.FONT_DIR / "DejaVu-LICENSE.txt").read_text(encoding="utf-8", errors="replace"))
        self.assertEqual(fonts.Face(24).fonts[0].getname()[0], "DejaVu Sans")

    def test_french_cyrillic_and_greek_are_drawn_by_the_bundled_font(self) -> None:
        letters = "àâäçéèêëîïôöùûüÿœæÀÂÄÇÉÈÊËÎÏÔÖÙÛÜŸŒÆ«»’…–—€°ЖанаΩλπ№ßñøłđ"
        self.assertEqual([letter for letter in letters if fonts.font_index(letter, 24, False) != 0], [])
        face = fonts.Face(24)
        self.assertEqual(face.width("a" + chr(0x202F) + "b"), face.width("a b"))
        self.assertEqual(face.width("a" + chr(0x200D) + chr(0xFE0F) + "b"), face.width("ab"))
        self.assertGreater(fonts.Face(24, True).width("Nex"), face.width("Nex"))

    def test_without_system_fonts_an_unknown_glyph_becomes_a_box_instead_of_breaking_the_line(self) -> None:
        caches = (fonts.chain, fonts.blank, fonts.font_index)
        for cache in caches:
            cache.cache_clear()
        try:
            with mock.patch.object(fonts, "fallback_paths", return_value=()):
                face = fonts.Face(24)
                self.assertEqual(len(face.fonts), 1)
                for foreign in (chr(0xE123), chr(0x65E5), chr(0x1FA99)):
                    self.assertEqual(fonts.font_index(foreign, 24, False), -1)
                    self.assertFalse(fonts.supported(foreign))
                    runs = face.runs("a" + foreign + "b")
                    self.assertEqual("".join(part for _, part in runs), "a" + fonts.MISSING + "b")
                data = render_card(CardData(title="日本語のユーザー 😀", subtitle="Жанна", lines=("مرحبا",)))
                self.assertEqual((inspect(data).width, inspect(data).height), (CARD_WIDTH, CARD_HEIGHT))
        finally:
            for cache in caches:
                cache.cache_clear()
        self.assertEqual(fonts.clean("a\x00b\x1bc\n\td"), "abc  d")

    def test_long_text_shrinks_then_ends_with_an_ellipsis_inside_its_width(self) -> None:
        face, kept = fonts.fit("Nex", 400, 60, 30, True)
        self.assertEqual((face.size, kept), (60, "Nex"))
        face, kept = fonts.fit("Un pseudonyme vraiment beaucoup trop long pour la carte", 600, 60, 30, True)
        self.assertLess(face.size, 60)
        self.assertLessEqual(face.width(kept), 600)
        face, kept = fonts.fit("Un pseudonyme vraiment beaucoup trop long pour la carte " * 3, 300, 60, 30, True)
        self.assertEqual(face.size, 30)
        self.assertTrue(kept.endswith(fonts.ELLIPSIS))
        self.assertLessEqual(face.width(kept), 300)

    def test_wrapping_keeps_every_word_until_the_last_allowed_line(self) -> None:
        face = fonts.Face(24)
        text = "Bienvenue Жанна ! Installez-vous, lisez les règles puis présentez-vous, on a hâte de vous lire."
        wrapped = fonts.wrap(text, face, 420, 4)
        self.assertEqual(" ".join(wrapped), text)
        self.assertTrue(all(face.width(line) <= 420 for line in wrapped))
        cut = fonts.wrap(text, face, 420, 2)
        self.assertEqual(len(cut), 2)
        self.assertTrue(cut[-1].endswith(fonts.ELLIPSIS))
        self.assertTrue(all(face.width(line) <= 420 for line in cut))
        glued = fonts.wrap("x" * 400, face, 300, 3)
        self.assertTrue(all(face.width(line) <= 300 for line in glued))
        self.assertEqual(fonts.wrap("   ", face, 300, 3), [])

    def test_initials_and_colours(self) -> None:
        self.assertEqual(initials_of("élodie garçon"), "ÉG")
        self.assertEqual(initials_of("nex"), "NE")
        self.assertEqual(initials_of("___"), "?")
        self.assertEqual(hex_color("#5865f2"), (88, 101, 242))
        with self.assertRaises(ValueError):
            hex_color("rouge")


class Cards(unittest.TestCase):
    def test_a_rank_card_is_a_valid_png_of_the_expected_size(self) -> None:
        data = render_card(SAMPLE)
        self.assertEqual(data[:8], SIGNATURE)
        info = inspect(data)
        self.assertEqual((info.width, info.height, info.color_type), (CARD_WIDTH, CARD_HEIGHT, 2))
        self.assertEqual((decode(data).width, decode(data).height), (CARD_WIDTH, CARD_HEIGHT))
        self.assertEqual(data, render_card(SAMPLE))

    def test_text_is_antialiased_and_stays_inside_the_card(self) -> None:
        picture = draw_card(SAMPLE)
        white = ink(picture, (TEXT_LEFT, 30, CARD_WIDTH - 50, 90), (245, 246, 250), 12)
        self.assertGreater(white, 800)
        shades = {picture.getpixel((x, 60)) for x in range(TEXT_LEFT, TEXT_LEFT + 330)}
        self.assertGreater(len(shades), 6)
        long = CardData(title="Ce pseudonyme est beaucoup trop long pour tenir sur une seule ligne de la carte", subtitle="x" * 300, lines=("mot " * 200, "y" * 500), progress=1.4, progress_label="z" * 200)
        wide = draw_card(long)
        self.assertEqual(ink(wide, (CARD_WIDTH - 44, 30, CARD_WIDTH - 22, CARD_HEIGHT - 30), (245, 246, 250), 12), 0)
        self.assertGreater(ink(wide, (TEXT_LEFT, 30, CARD_WIDTH - 50, 90), (245, 246, 250), 12), 800)
        empty = draw_card(CardData(title=""))
        self.assertEqual(empty.size, (CARD_WIDTH, CARD_HEIGHT))

    def test_other_scripts_and_emojis_never_break_a_card(self) -> None:
        for title in ("Жанна Петрова", "日本語のユーザー", "😀🎉 Fête", "مرحبا بالعالم", "a" + chr(0xE123) + "b", "\x00\x07\x1b"):
            data = render_card(CardData(title=title, subtitle=title, lines=(title, title)))
            self.assertEqual((inspect(data).width, inspect(data).height), (CARD_WIDTH, CARD_HEIGHT), title)
        cyrillic = draw_card(CardData(title="Жанна Петрова"))
        self.assertGreater(ink(cyrillic, (TEXT_LEFT, 30, CARD_WIDTH - 50, 90), (245, 246, 250), 12), 500)

    def test_the_avatar_is_drawn_in_a_circle_and_every_common_format_is_read(self) -> None:
        avatar = load_avatar(encode_rgb(32, 32, RED * 1024), 172)
        self.assertIsInstance(avatar, RgbaImage)
        picture = draw_card(CardData(title="Avatar", avatar=avatar))
        self.assertEqual(picture.getpixel((140, 140)), (200, 30, 30))
        self.assertNotEqual(picture.getpixel((140 - 80, 140 - 80)), (200, 30, 30))
        for kind in ("PNG", "JPEG", "WEBP", "GIF"):
            loaded = load_avatar(photo(300, 120, kind), 96)
            assert loaded is not None, kind
            self.assertEqual((loaded.width, loaded.height, len(loaded.pixels)), (96, 96, 96 * 96 * 4))
        self.assertIsNone(load_avatar(b"pas une image", 96))
        self.assertIsNone(load_avatar(b"<svg xmlns='http://www.w3.org/2000/svg'/>", 96))

    def test_a_background_is_cropped_to_fill_the_card_never_stretched(self) -> None:
        tall = Image.new("RGB", (200, 400), (10, 120, 220))
        tall.paste((220, 40, 40), (0, 150, 200, 250))
        buffer = io.BytesIO()
        tall.save(buffer, format="PNG")
        backdrop = load_image(buffer.getvalue(), CARD_WIDTH, CARD_HEIGHT)
        assert backdrop is not None
        self.assertEqual((backdrop.width, backdrop.height), (CARD_WIDTH, CARD_HEIGHT))
        middle = backdrop.pixels[(CARD_HEIGHT // 2 * CARD_WIDTH + CARD_WIDTH // 2) * 4 :][:3]
        self.assertEqual(tuple(middle), (220, 40, 40))
        corner = backdrop.pixels[:3]
        self.assertEqual(tuple(corner), (220, 40, 40))
        picture = draw_card(CardData(title="Fond", background=backdrop))
        self.assertNotEqual(picture.getpixel((880, 10)), draw_card(CardData(title="Fond")).getpixel((880, 10)))
        stored = image_png(RgbaImage(2, 1, bytes((255, 0, 0, 255, 0, 0, 0, 0))))
        flat = decode(stored)
        self.assertEqual(flat.pixels[0:4], bytes((255, 0, 0, 255)))
        self.assertEqual(flat.pixels[4:7], bytes(BACKGROUND_TOP))

    def test_a_card_renders_fast_enough_for_a_small_board(self) -> None:
        render_card(SAMPLE)
        started = time.perf_counter()
        data = render_card(SAMPLE)
        self.assertLess(time.perf_counter() - started, 1.0)
        self.assertGreater(len(data), 1000)


class ChartsAndCaptchas(unittest.TestCase):
    def test_a_chart_draws_its_curve_its_average_and_its_time_axis(self) -> None:
        points = tuple(1_500 + (index * 37) % 400 for index in range(48))
        data = ChartData("NEX", "48 derniers cours", points, "15,20", "+4,2 %", True, "min 15,00", "max 18,96", "moyenne sur 8 points", lambda value: f"{value / 100:.2f}", ("il y a 24 h", "il y a 12 h", "maintenant"))
        png = render_chart(data)
        self.assertEqual((inspect(png).width, inspect(png).height), (CHART_WIDTH, CHART_HEIGHT))
        picture = Image.open(io.BytesIO(png))
        self.assertGreater(ink(picture, (150, 132, 860, 344), (46, 204, 113)), 400)
        self.assertGreater(ink(picture, (150, 132, 860, 344), (247, 196, 72)), 100)
        self.assertGreater(ink(picture, (150, 346, 860, 372), (178, 184, 206)), 60)
        bare = Image.open(io.BytesIO(render_chart(ChartData("NEX", "", points, "15,20", "+4,2 %", True, "min", "max", "moyenne", str))))
        self.assertEqual(ink(bare, (150, 352, 860, 372), (178, 184, 206)), 0)
        falling = Image.open(io.BytesIO(render_chart(ChartData("NEX", "", tuple(reversed(points)), "15,00", "-4,2 %", False, "min", "max", "moyenne", str))))
        self.assertGreater(ink(falling, (150, 132, 860, 344), (240, 82, 82)), 400)
        for few in ((), (1_500,), (1_500, 1_500)):
            flat = render_chart(ChartData("DOGE", "", few, "0,15", "0,00 %", True, "min", "max", "moyenne", str))
            self.assertEqual((inspect(flat).width, inspect(flat).height), (CHART_WIDTH, CHART_HEIGHT))

    def test_a_captcha_is_reproducible_from_its_seed_and_differs_by_code(self) -> None:
        first = render_captcha("K7WQ4M", random.Random(5))
        self.assertEqual((inspect(first).width, inspect(first).height), (CAPTCHA_WIDTH, CAPTCHA_HEIGHT))
        self.assertEqual(first, render_captcha("K7WQ4M", random.Random(5)))
        self.assertNotEqual(first, render_captcha("K7WQ4M", random.Random(6)))
        self.assertNotEqual(first, render_captcha("A2B3C4", random.Random(5)))
        picture = Image.open(io.BytesIO(first))
        dark = sum(ink(picture, (0, 0, CAPTCHA_WIDTH, CAPTCHA_HEIGHT), color, 30) for color in ((32, 46, 120), (120, 28, 64), (22, 96, 70), (96, 52, 12), (70, 30, 120)))
        self.assertGreater(dark, 2_500)


if __name__ == "__main__":
    unittest.main()
