import argparse
import json
import pathlib
import re
import subprocess
import sys

import numpy as np

from dsp import RATE, loudness, master, resample, true_peak
from recipes import LEVELS, SYNTH
from sources import SOURCES

HERE = pathlib.Path(__file__).resolve().parent
ROOT = HERE.parents[1]
OUT = ROOT / "apps" / "desktop" / "ui" / "public" / "assets" / "sounds"
RAW = HERE / "sources"
MANIFEST = ROOT / "apps" / "desktop" / "ui" / "src" / "lib" / "audio" / "soundManifest.ts"
LOOPS = {"call.incoming", "call.outgoing"}
SOUND_CAP = 18_000
LOOP_CAP = 60_000
BITRATES = [64, 48, 40, 32, 28, 24]
FORMATS = {
    "webm": lambda kbps: ["-c:a", "libopus", "-b:a", f"{kbps}k", "-vbr", "on", "-application", "audio", "-frame_duration", "20", "-f", "webm"],
    "m4a": lambda kbps: ["-c:a", "aac", "-b:a", f"{max(kbps, 48)}k", "-movflags", "+faststart", "-f", "mp4"],
}


def decode(path):
    raw = subprocess.run(
        ["ffmpeg", "-v", "error", "-i", str(path), "-f", "f32le", "-ac", "1", "-ar", str(RATE), "-"],
        capture_output=True,
        check=True,
    ).stdout
    return np.frombuffer(raw, dtype=np.float32).astype(np.float64)


def loader(name, start=None, end=None, rate=1.0, gain=1.0):
    x = decode(RAW / f"{name}.mp3")
    first = 0 if start is None else int(start * RATE)
    last = len(x) if end is None else int(end * RATE)
    return resample(x[first:last], rate) * gain


def encode(samples, target, kind, kbps):
    pcm = np.clip(samples, -1.0, 1.0).astype(np.float32).tobytes()
    command = [
        "ffmpeg", "-v", "error", "-y", "-f", "f32le", "-ar", str(RATE), "-ac", "1", "-i", "-",
        "-map_metadata", "-1", "-fflags", "+bitexact", "-flags:a", "+bitexact", "-ac", "1",
    ]
    command += FORMATS[kind](kbps) + [str(target)]
    subprocess.run(command, input=pcm, check=True)


def start_rate(seconds):
    if seconds < 0.6:
        return 64
    return 48 if seconds < 1.5 else 40


def encode_within(samples, name):
    cap = LOOP_CAP if name in LOOPS else SOUND_CAP
    rates = [rate for rate in BITRATES if rate <= start_rate(len(samples) / RATE)]
    for kind in FORMATS:
        target = OUT / f"{name}.{kind}"
        for kbps in rates:
            encode(samples, target, kind, kbps)
            if target.stat().st_size <= cap:
                break
        if target.stat().st_size > cap:
            raise SystemExit(f"{name}.{kind} dépasse {cap} octets")


def render(name, local):
    level, synth = SYNTH[name]
    if not local and name in SOURCES:
        return level, SOURCES[name](loader)
    return level, synth()


def build(names, local, report):
    OUT.mkdir(parents=True, exist_ok=True)
    rows = []
    for name in names:
        level, samples = render(name, local)
        mastered = master(samples, LEVELS[level])
        encode_within(mastered, name)
        rows.append({
            "id": name,
            "origin": "local" if local or name not in SOURCES else "elevenlabs",
            "level": level,
            "seconds": round(len(mastered) / RATE, 3),
            "lufs": round(loudness(mastered), 1),
            "peak_db": round(20 * np.log10(true_peak(mastered) + 1e-12), 1),
            "webm": (OUT / f"{name}.webm").stat().st_size,
            "m4a": (OUT / f"{name}.m4a").stat().st_size,
        })
        if report:
            sys.stdout.write(json.dumps(rows[-1]) + "\n")
    return rows


def previous_origins():
    if not MANIFEST.exists():
        return {}
    pattern = re.compile(r'"([a-z0-9_]+\.[a-z0-9_]+)": \{ webm: \d+, m4a: \d+, origin: "([a-z]+)" \}')
    return dict(pattern.findall(MANIFEST.read_text(encoding="utf-8")))


def write_manifest(rows):
    origins = previous_origins()
    origins.update({row["id"]: row["origin"] for row in rows})
    lines = ["export const SOUND_MANIFEST = {"]
    for name in sorted(SYNTH):
        webm = (OUT / f"{name}.webm").stat().st_size
        m4a = (OUT / f"{name}.m4a").stat().st_size
        origin = origins.get(name, "elevenlabs" if name in SOURCES else "local")
        lines.append(f'  "{name}": {{ webm: {webm}, m4a: {m4a}, origin: "{origin}" }},')
    lines += [
        "} as const;",
        "",
        "export type SoundId = keyof typeof SOUND_MANIFEST;",
        "",
        "type EmptyFile = {",
        '  [K in SoundId]: (typeof SOUND_MANIFEST)[K]["webm"] extends 0 ? K : (typeof SOUND_MANIFEST)[K]["m4a"] extends 0 ? K : never;',
        "}[SoundId];",
        "",
        "export const EVERY_FILE_FILLED: [EmptyFile] extends [never] ? true : EmptyFile = true;",
        "",
    ]
    MANIFEST.write_text("\n".join(lines), encoding="utf-8", newline="\n")


def main():
    parser = argparse.ArgumentParser(description="Synthèse et mastering des sons de rcord")
    parser.add_argument("--local", action="store_true", help="ignore les prises ElevenLabs et synthétise tout")
    parser.add_argument("--only", default="", help="identifiants séparés par des virgules")
    parser.add_argument("--report", action="store_true", help="affiche une ligne JSON par son")
    parser.add_argument("--list", action="store_true", help="affiche les identifiants")
    arguments = parser.parse_args()
    names = sorted(SYNTH)
    if arguments.list:
        sys.stdout.write("\n".join(names) + "\n")
        return
    if arguments.only:
        wanted = [name.strip() for name in arguments.only.split(",") if name.strip()]
        unknown = [name for name in wanted if name not in SYNTH]
        if unknown:
            raise SystemExit(f"identifiants inconnus : {', '.join(unknown)}")
        names = wanted
    rows = build(names, arguments.local, arguments.report)
    write_manifest(rows)
    total = sum(row["webm"] for row in rows)
    sys.stdout.write(f"{len(rows)} sons, {total} octets en WebM\n")


if __name__ == "__main__":
    main()
