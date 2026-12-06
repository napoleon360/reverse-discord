from __future__ import annotations

Color = tuple[int, int, int]


def hex_color(value: str) -> Color:
    cleaned = value.strip().lstrip("#")
    if len(cleaned) == 3:
        cleaned = "".join(char * 2 for char in cleaned)
    if len(cleaned) != 6 or any(char not in "0123456789abcdefABCDEF" for char in cleaned):
        raise ValueError(f"not a hex color: {value!r}")
    return int(cleaned[0:2], 16), int(cleaned[2:4], 16), int(cleaned[4:6], 16)


def mix(first: Color, second: Color, amount: float) -> Color:
    clamped = min(1.0, max(0.0, amount))
    return (
        round(first[0] + (second[0] - first[0]) * clamped),
        round(first[1] + (second[1] - first[1]) * clamped),
        round(first[2] + (second[2] - first[2]) * clamped),
    )
