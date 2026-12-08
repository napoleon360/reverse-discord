import argparse
import hashlib
import json
import pathlib
import shutil
import subprocess
import sys

import numpy as np

from catalog import LOOPS, PACKS, SOUNDS, cap_ms, source_files, target_lufs
from dsp import LOUDNESS_TOLERANCE, RATE, faded, highpass, loudness, lowpass, master, resample, trim, true_peak

HERE = pathlib.Path(__file__).resolve().parent
ROOT = HERE.parents[1]
OUT = ROOT / "apps" / "desktop" / "ui" / "public" / "assets" / "sounds"
RAW = HERE / "sources"
MANIFEST = ROOT / "apps" / "desktop" / "ui" / "src" / "lib" / "audio" / "soundManifest.ts"
CREDITS = OUT / "CREDITS.md"
CODEC_MARGIN_S = 0.025
SOUND_BYTES = 18_000
LOOP_BYTES = 60_000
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


def source_path(pack, name):
    return RAW / pack / f"{pathlib.PurePosixPath(name).name}.ogg"


def render(recipe):
    parts = []
    for layer in recipe.layers:
        sound = resample(decode(source_path(layer.pack, layer.name)), layer.rate) * layer.gain
        parts.append((int(round(layer.at * RATE)), sound))
    length = max(start + len(sound) for start, sound in parts)
    mix = np.zeros(length)
    for start, sound in parts:
        mix[start:start + len(sound)] += sound
    mix = highpass(mix, recipe.highpass)
    if recipe.lowpass < RATE * 0.45:
        mix = lowpass(mix, recipe.lowpass)
    return trim(mix, recipe.trim_db)


def encode(samples, target, kind, kbps):
    pcm = np.clip(samples, -1.0, 1.0).astype(np.float32).tobytes()
    command = [
        "ffmpeg", "-v", "error", "-y", "-f", "f32le", "-ar", str(RATE), "-ac", "1", "-i", "-",
        "-map_metadata", "-1", "-fflags", "+bitexact", "-flags:a", "+bitexact", "-ac", "1",
    ]
    command += FORMATS[kind](kbps) + [str(target)]
    subprocess.run(command, input=pcm, check=True)


def encode_within(samples, name):
    budget = LOOP_BYTES if name in LOOPS else SOUND_BYTES
    for kind in FORMATS:
        target = OUT / f"{name}.{kind}"
        for kbps in BITRATES:
            encode(samples, target, kind, kbps)
            if target.stat().st_size <= budget:
                break
        if target.stat().st_size > budget:
            raise SystemExit(f"{name}.{kind} dépasse {budget} octets")


def decoded_ms(path):
    return int(np.ceil(len(decode(path)) / RATE * 1000))


def build_one(name):
    recipe = SOUNDS[name]
    cap = cap_ms(name)
    rendered = render(recipe)
    budget = cap / 1000 - CODEC_MARGIN_S
    if len(rendered) / RATE > budget:
        raise SystemExit(f"{name} dure {len(rendered) / RATE * 1000:.0f} ms avant coupe, plafond utile {budget * 1000:.0f} ms")
    mastered = master(faded(rendered), target_lufs(name))
    reached = loudness(mastered)
    if abs(reached - target_lufs(name)) > LOUDNESS_TOLERANCE:
        raise SystemExit(f"{name} atteint {reached:.1f} LUFS au lieu de {target_lufs(name)}")
    encode_within(mastered, name)
    played = {kind: decoded_ms(OUT / f"{name}.{kind}") for kind in FORMATS}
    longest = max(played.values())
    if longest > cap:
        raise SystemExit(f"{name} dure {longest} ms décodé, plafond {cap} ms")
    first = recipe.layers[0]
    return {
        "id": name,
        "ms": longest,
        "cap": cap,
        "source": f"{first.pack}/{pathlib.PurePosixPath(first.name).name}",
        "lufs": round(loudness(mastered), 1),
        "target": target_lufs(name),
        "peak_db": round(20 * np.log10(true_peak(mastered) + 1e-12), 1),
        "webm": (OUT / f"{name}.webm").stat().st_size,
        "m4a": (OUT / f"{name}.m4a").stat().st_size,
    }


def write_manifest(rows):
    by_id = {row["id"]: row for row in rows}
    lines = ["export const SOUND_MANIFEST = {"]
    for name in sorted(SOUNDS):
        row = by_id[name]
        lines.append(
            f'  "{name}": {{ webm: {row["webm"]}, m4a: {row["m4a"]}, ms: {row["ms"]}, cap: {row["cap"]}, source: "{row["source"]}" }},'
        )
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


def write_credits(rows):
    lines = [
        "# Sons de rcord",
        "",
        "Tous les sons de ce dossier sont dérivés d’enregistrements de Kenney (www.kenney.nl), publiés sous licence",
        "Creative Commons Zero 1.0 (CC0, domaine public) : https://creativecommons.org/publicdomain/zero/1.0/.",
        "Aucun son ne provient d’un générateur ni d’une banque à licence restrictive. La mention de Kenney n’est pas",
        "exigée par la licence ; rcord la fait quand même.",
        "",
        "Chaque son est recoupé, filtré, normalisé (-18 LUFS pour l’interface, la voix et les notifications, -16 LUFS",
        "pour les mini-jeux, crête à -1,5 dBTP) puis encodé en WebM Opus et en M4A AAC par `tools/sounds/build_sounds.py`.",
        "",
        "## Archives d’origine",
        "",
        "| Pack | Page (licence CC0) | Archive | SHA-256 |",
        "| --- | --- | --- | --- |",
    ]
    used = source_files()
    for key in sorted(used):
        pack = PACKS[key]
        lines.append(f"| {pack.title} | {pack.page} | {pack.archive} | `{pack.sha256}` |")
    lines += ["", "## Correspondance", "", "| Son | Fichiers source | Durée | Plafond |", "| --- | --- | --- | --- |"]
    by_id = {row["id"]: row for row in rows}
    for name in sorted(SOUNDS):
        files = ", ".join(f"{layer.pack}/{pathlib.PurePosixPath(layer.name).name}.ogg" for layer in SOUNDS[name].layers)
        lines.append(f"| `{name}` | {files} | {by_id[name]['ms']} ms | {by_id[name]['cap']} ms |")
    CREDITS.write_text("\n".join(lines) + "\n", encoding="utf-8", newline="\n")


def vendor(extracted):
    root = pathlib.Path(extracted)
    if RAW.exists():
        shutil.rmtree(RAW)
    for key, names in source_files().items():
        pack = PACKS[key]
        target = RAW / key
        target.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(root / pack.license, target / "LICENSE.txt")
        for name in names:
            shutil.copyfile(root / pack.folder / f"{name}.ogg", target / f"{pathlib.PurePosixPath(name).name}.ogg")


def check_archive(path, expected):
    digest = hashlib.sha256(pathlib.Path(path).read_bytes()).hexdigest()
    if digest != expected:
        raise SystemExit(f"{path} : empreinte {digest}, attendue {expected}")


def main():
    parser = argparse.ArgumentParser(description="Construction des sons CC0 de rcord")
    parser.add_argument("--vendor", default="", help="dossier où les archives Kenney sont extraites")
    parser.add_argument("--archives", default="", help="dossier des archives Kenney à vérifier par SHA-256")
    parser.add_argument("--only", default="", help="identifiants séparés par des virgules")
    parser.add_argument("--report", action="store_true", help="affiche une ligne JSON par son")
    parser.add_argument("--list", action="store_true", help="affiche les identifiants")
    arguments = parser.parse_args()
    if arguments.list:
        sys.stdout.write("\n".join(sorted(SOUNDS)) + "\n")
        return
    if arguments.archives:
        for pack in (PACKS[key] for key in source_files()):
            check_archive(pathlib.Path(arguments.archives) / pathlib.PurePosixPath(pack.archive).name, pack.sha256)
    if arguments.vendor:
        vendor(arguments.vendor)
    names = sorted(SOUNDS)
    if arguments.only:
        wanted = [name.strip() for name in arguments.only.split(",") if name.strip()]
        unknown = [name for name in wanted if name not in SOUNDS]
        if unknown:
            raise SystemExit(f"identifiants inconnus : {', '.join(unknown)}")
        names = wanted
    OUT.mkdir(parents=True, exist_ok=True)
    rows = []
    for name in names:
        rows.append(build_one(name))
        if arguments.report:
            sys.stdout.write(json.dumps(rows[-1]) + "\n")
    if len(rows) == len(SOUNDS):
        write_manifest(rows)
        write_credits(rows)
    sys.stdout.write(f"{len(rows)} sons, {sum(row['webm'] for row in rows)} octets en WebM\n")


if __name__ == "__main__":
    main()
