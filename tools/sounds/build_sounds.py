import argparse
import hashlib
import json
import pathlib
import re
import shutil
import subprocess
import sys

import numpy as np

from catalog import (
    JINGLES,
    LOOPS,
    PACKS,
    SOUNDS,
    Custom,
    Synth,
    cap_ms,
    custom_files,
    retained_files,
    source_files,
    target_lufs,
)
from dsp import (
    CENTROID_MAX_HZ,
    CUSTOM_FADE_S,
    CUSTOM_PEAK_DB,
    EDGE_FLOOR_DB,
    HIGH_BAND_HZ,
    HIGH_SHARE_MAX,
    INSTRUMENTS,
    JINGLE_MAX_S,
    LOUDNESS_TOLERANCE,
    RATE,
    SYNTH_PEAK_DB,
    centroid,
    decibels,
    edge_levels,
    fade_in,
    fade_out,
    faded,
    gentle_trim,
    high_share,
    highpass,
    loudness,
    lowpass,
    master,
    resample,
    static_gain,
    trim,
    true_peak,
)

HERE = pathlib.Path(__file__).resolve().parent
ROOT = HERE.parents[1]
OUT = ROOT / "apps" / "desktop" / "ui" / "public" / "assets" / "sounds"
RAW = HERE / "sources"
CUSTOM = HERE / "custom"
MANIFEST = ROOT / "apps" / "desktop" / "ui" / "src" / "lib" / "audio" / "soundManifest.ts"
ENGINE = ROOT / "apps" / "desktop" / "ui" / "src" / "lib" / "audio" / "soundEngine.ts"
VERSION_LINE = re.compile(r'export const SOUND_ASSET_VERSION = "[0-9a-f]{8}";')
CREDITS = OUT / "CREDITS.md"
CODEC_MARGIN_S = 0.025
SOUND_BYTES = 18_000
CUSTOM_BYTES = 32_000
LOOP_BYTES = 96_000
BITRATES = [64, 48, 40, 32, 28, 24]
CUSTOM_OPUS_KBPS = 96
CUSTOM_AAC_KBPS = 128
FORMATS = {
    "webm": lambda kbps: ["-c:a", "libopus", "-b:a", f"{kbps}k", "-vbr", "on", "-application", "audio", "-frame_duration", "20", "-f", "webm"],
    "m4a": lambda kbps: ["-c:a", "aac", "-b:a", f"{max(kbps, 48)}k", "-movflags", "+faststart", "-f", "mp4"],
}
CODECS = {"webm": "opus", "m4a": "aac"}


def decode(path, count=1, resampler=()):
    raw = subprocess.run(
        ["ffmpeg", "-v", "error", "-i", str(path), *resampler, "-f", "f32le", "-ac", str(count), "-ar", str(RATE), "-"],
        capture_output=True,
        check=True,
    ).stdout
    samples = np.frombuffer(raw, dtype=np.float32).astype(np.float64)
    return samples if count == 1 else samples.reshape(-1, count)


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


def count_of(name):
    return 2 if isinstance(SOUNDS[name], Custom) else 1


def budget_of(name):
    if name in LOOPS:
        return LOOP_BYTES
    return CUSTOM_BYTES if isinstance(SOUNDS[name], Custom) else SOUND_BYTES


def encode(samples, target, kind, kbps, count):
    pcm = np.clip(samples, -1.0, 1.0).astype(np.float32).tobytes()
    command = [
        "ffmpeg", "-v", "error", "-y", "-f", "f32le", "-ar", str(RATE), "-ac", str(count), "-i", "-",
        "-map_metadata", "-1", "-fflags", "+bitexact", "-flags:a", "+bitexact", "-ac", str(count),
    ]
    command += FORMATS[kind](kbps) + [str(target)]
    subprocess.run(command, input=pcm, check=True)


def encode_within(samples, name):
    budget = budget_of(name)
    count = count_of(name)
    for kind in FORMATS:
        target = OUT / f"{name}.{kind}"
        if count == 2:
            encode(samples, target, kind, CUSTOM_OPUS_KBPS if kind == "webm" else CUSTOM_AAC_KBPS, count)
        else:
            for kbps in BITRATES:
                encode(samples, target, kind, kbps, count)
                if target.stat().st_size <= budget:
                    break
        if target.stat().st_size > budget:
            raise SystemExit(f"{name}.{kind} dépasse {budget} octets")


def decoded_ms(path, count):
    return int(np.ceil(len(decode(path, count)) / RATE * 1000))


def probe(path):
    raw = subprocess.run(
        ["ffprobe", "-v", "error", "-show_entries", "stream=codec_name,sample_rate,channels:format=duration", "-of", "json", str(path)],
        capture_output=True,
        check=True,
    ).stdout
    data = json.loads(raw)
    stream = data["streams"][0]
    return stream["codec_name"], int(stream["sample_rate"]), int(stream["channels"]), float(data["format"]["duration"])


def check_probe(name, cap, count):
    for kind, codec in CODECS.items():
        found, rate, channels, seconds = probe(OUT / f"{name}.{kind}")
        if (found, rate, channels) != (codec, RATE, count):
            raise SystemExit(f"{name}.{kind} : ffprobe lit {found} {rate} Hz {channels} canaux, attendu {codec} {RATE} Hz {count}")
        if not 0.02 < seconds <= cap / 1000:
            raise SystemExit(f"{name}.{kind} : ffprobe lit {seconds * 1000:.0f} ms, plafond {cap} ms")


def build_custom(name, recipe):
    path = CUSTOM / recipe.file
    raw = decode(path, 2, ("-af", "aresample=resampler=soxr:precision=28"))
    gain = static_gain(raw, target_lufs(name), CUSTOM_PEAK_DB)
    kept = gentle_trim(raw * gain)
    return fade_out(fade_in(kept, CUSTOM_FADE_S), CUSTOM_FADE_S)


def build_synth(name, recipe):
    rendered = INSTRUMENTS[recipe.instrument](*recipe.args, **dict(recipe.options))
    if name in JINGLES and len(rendered) / RATE > JINGLE_MAX_S:
        raise SystemExit(f"{name} : jingle de {len(rendered) / RATE * 1000:.0f} ms, 1 000 ms au plus")
    return rendered * static_gain(rendered, target_lufs(name), SYNTH_PEAK_DB)


def check_synth(name, samples):
    failures = []
    spread = centroid(samples)
    share = high_share(samples)
    head, tail = edge_levels(samples)
    peak = decibels(true_peak(samples))
    if spread > CENTROID_MAX_HZ:
        failures.append(f"centroïde {spread:.0f} Hz > {CENTROID_MAX_HZ:.0f} Hz")
    if share >= HIGH_SHARE_MAX:
        failures.append(f"{share * 100:.2f} % de l'énergie au-dessus de {HIGH_BAND_HZ:.0f} Hz")
    if peak > SYNTH_PEAK_DB:
        failures.append(f"crête vraie {peak:.2f} dBTP > {SYNTH_PEAK_DB} dBTP")
    if max(head, tail) >= EDGE_FLOOR_DB:
        failures.append(f"bords à {head:.1f} et {tail:.1f} dBFS, plancher {EDGE_FLOOR_DB} dBFS")
    if failures:
        raise SystemExit(f"{name} : " + " ; ".join(failures))


def mastered(name):
    recipe = SOUNDS[name]
    if isinstance(recipe, Custom):
        samples = build_custom(name, recipe)
        if true_peak(samples) > 10 ** (CUSTOM_PEAK_DB / 20):
            raise SystemExit(f"{name} : crête vraie {decibels(true_peak(samples)):.2f} dBTP > {CUSTOM_PEAK_DB} dBTP")
        return samples
    if isinstance(recipe, Synth):
        samples = build_synth(name, recipe)
        check_synth(name, samples)
        return samples
    return master(faded(render(recipe)), target_lufs(name))


def origin(name):
    recipe = SOUNDS[name]
    if isinstance(recipe, Custom):
        return f"custom/{recipe.file}"
    if isinstance(recipe, Synth):
        return f"synth/{recipe.instrument}"
    first = recipe.layers[0]
    return f"{first.pack}/{pathlib.PurePosixPath(first.name).name}"


def build_one(name):
    cap = cap_ms(name)
    samples = mastered(name)
    budget = cap / 1000 - CODEC_MARGIN_S
    if len(samples) / RATE > budget:
        raise SystemExit(f"{name} dure {len(samples) / RATE * 1000:.0f} ms, plafond utile {budget * 1000:.0f} ms")
    reached = loudness(samples)
    if abs(reached - target_lufs(name)) > LOUDNESS_TOLERANCE:
        raise SystemExit(f"{name} atteint {reached:.1f} LUFS au lieu de {target_lufs(name)}")
    encode_within(samples, name)
    count = count_of(name)
    played = {kind: decoded_ms(OUT / f"{name}.{kind}", count) for kind in FORMATS}
    longest = max(played.values())
    if longest > cap:
        raise SystemExit(f"{name} dure {longest} ms décodé, plafond {cap} ms")
    check_probe(name, cap, count)
    head, tail = edge_levels(samples)
    return {
        "id": name,
        "ms": longest,
        "cap": cap,
        "source": origin(name),
        "channels": count,
        "lufs": round(reached, 2),
        "target": target_lufs(name),
        "peak_db": round(decibels(true_peak(samples)), 2),
        "centroid_hz": round(centroid(samples)),
        "above_3k": round(high_share(samples) * 100, 2),
        "edges_db": [round(head, 1), round(tail, 1)],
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


def describe(name):
    recipe = SOUNDS[name]
    if isinstance(recipe, Custom):
        return f"custom/{recipe.file}"
    if isinstance(recipe, Synth):
        return f"synth/{recipe.describe()}"
    return ", ".join(f"{layer.pack}/{pathlib.PurePosixPath(layer.name).name}.ogg" for layer in recipe.layers)


def write_credits(rows):
    lines = [
        "# Sons de rcord",
        "",
        "Les sons de ce dossier ont trois origines.",
        "",
        "- Enregistrements de Kenney (www.kenney.nl), publiés sous licence Creative Commons Zero 1.0 (CC0, domaine",
        "  public) : https://creativecommons.org/publicdomain/zero/1.0/. Ils servent aux cartes, jetons, dés et pages",
        "  des mini-jeux. La mention de Kenney n’est pas exigée par la licence ; rcord la fait quand même.",
        "- Fichiers propres à rcord, rangés dans `tools/sounds/custom/` : vocal, partage d’écran, visionnage d’un",
        "  partage et sonnerie d’appel. Ils ne viennent pas de Kenney et ne relèvent pas de sa licence CC0.",
        "- Synthèse de `tools/sounds/dsp.py` (bulle sinusoïdale, maillet feutré, toc boisé, tonalité d’appel, pièce",
        "  d’échecs en bois, accord de marimba) pour le chat, les notifications, l’interface, les alertes, les pièces",
        "  d’échecs et les jingles des mini-jeux.",
        "",
        "Traitement par `tools/sounds/build_sounds.py`, puis encodage en WebM Opus et en M4A AAC, contrôlés par ffprobe.",
        "",
        "- Fichiers propres : décodés en stéréo à 48 kHz, seul le silence sous -70 dBFS est retiré aux extrémités, gain",
        "  statique vers -18 LUFS (crête vraie sous -1 dBTP), fondus de 5 ms ; aucun filtre, aucun limiteur, aucune coupe",
        "  de la queue. Opus 96 kbit/s et AAC 128 kbit/s.",
        "- Synthèse : sinus amortis, passe-bas de Butterworth d’ordre 4 à 2 000 Hz (et 1 400 Hz pour les erreurs),",
        "  fondamentales sous 1 400 Hz, -19 LUFS (-17 LUFS pour les jingles des jeux), crête vraie sous -1,5 dBTP ;",
        "  centroïde spectral sous 1 350 Hz, moins de 5 % de l’énergie au-dessus de 3 000 Hz et bords sous -45 dBFS,",
        "  refusés à la construction sinon.",
        "- Pièces d’échecs : synthèse modale d’une pièce en bois lestée posée sur un échiquier en bois, sans enregistrement.",
        "  Contact bois sur bois de 2 à 5 ms (impulsion unique filtrée entre 800 et 2 100 Hz), trois modes amortis (plateau",
        "  de 190 à 240 Hz, cavité de 460 à 620 Hz, bois dur de 1 050 à 1 350 Hz) éteints en 30 à 65 ms, passe-bas à",
        "  2 400 Hz ; accord de marimba doux après la promotion. Chaque impact sonne au niveau d’un coup : -19 LUFS pour",
        "  le coup et la prise, -20 pour le roque, -21 pour le coup anticipé et -23 pour la promotion, la sonie d’un son",
        "  court étant sa moyenne sur toute sa durée.",
        "- Enregistrements Kenney : recoupés, filtrés, -16 LUFS, crête vraie sous -1,5 dBTP.",
        "",
        "La sonie est mesurée selon BS.1770 (pondération K) sur la fenêtre momentanée de 400 ms la plus forte, ou sur",
        "toute la durée d’un son plus court.",
        "",
        "## Archives d’origine des enregistrements Kenney",
        "",
        "| Pack | Page (licence CC0) | Archive | SHA-256 |",
        "| --- | --- | --- | --- |",
    ]
    for key in sorted(source_files()):
        pack = PACKS[key]
        lines.append(f"| {pack.title} | {pack.page} | {pack.archive} | `{pack.sha256}` |")
    lines += ["", "## Fichiers propres", "", "| Fichier | SHA-256 |", "| --- | --- |"]
    for file in custom_files():
        digest = hashlib.sha256((CUSTOM / file).read_bytes()).hexdigest()
        lines.append(f"| `custom/{file}` | `{digest}` |")
    lines += ["", "## Correspondance", "", "| Son | Origine | Durée | Plafond |", "| --- | --- | --- | --- |"]
    by_id = {row["id"]: row for row in rows}
    for name in sorted(SOUNDS):
        lines.append(f"| `{name}` | {describe(name)} | {by_id[name]['ms']} ms | {by_id[name]['cap']} ms |")
    CREDITS.write_text("\n".join(lines) + "\n", encoding="utf-8", newline="\n")


def asset_version():
    digest = hashlib.sha256()
    for name in sorted(SOUNDS):
        for kind in FORMATS:
            path = OUT / f"{name}.{kind}"
            if not path.is_file():
                raise SystemExit(f"{path.name} manquant : empreinte des sons impossible")
            digest.update(path.name.encode("utf-8") + b"\0")
            digest.update(path.read_bytes())
    return digest.hexdigest()[:8]


def write_version(version):
    text = ENGINE.read_bytes().decode("utf-8")
    updated, count = VERSION_LINE.subn(f'export const SOUND_ASSET_VERSION = "{version}";', text)
    if count != 1:
        raise SystemExit(f"{ENGINE.name} doit déclarer SOUND_ASSET_VERSION une seule fois, trouvé {count}")
    ENGINE.write_bytes(updated.encode("utf-8"))


def vendor(extracted):
    root = pathlib.Path(extracted)
    if RAW.exists():
        shutil.rmtree(RAW)
    for key, names in retained_files().items():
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


def check_sources():
    wanted = {key: set(names) for key, names in retained_files().items()}
    for folder in sorted(path for path in RAW.iterdir() if path.is_dir()):
        if folder.name not in wanted:
            raise SystemExit(f"sources/{folder.name} n’est utilisé par aucun son")
        present = {path.stem for path in folder.glob("*.ogg")}
        if present != wanted[folder.name]:
            raise SystemExit(f"sources/{folder.name} : en trop {sorted(present - wanted[folder.name])}, manquants {sorted(wanted[folder.name] - present)}")
    for file in custom_files():
        if not (CUSTOM / file).is_file():
            raise SystemExit(f"custom/{file} manquant")


def main():
    parser = argparse.ArgumentParser(description="Construction des sons de rcord")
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
    check_sources()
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
        expected = {f"{name}.{kind}" for name in SOUNDS for kind in FORMATS} | {"CREDITS.md"}
        for stale in sorted(path for path in OUT.iterdir() if path.name not in expected):
            stale.unlink()
        write_manifest(rows)
        write_credits(rows)
    version = asset_version()
    write_version(version)
    kinds = {"custom": 0, "synth": 0, "kenney": 0}
    for row in rows:
        kinds[row["source"].split("/")[0] if row["source"].split("/")[0] in kinds else "kenney"] += 1
    sys.stdout.write(
        f"{len(rows)} sons ({kinds['custom']} propres, {kinds['synth']} synthétisés, {kinds['kenney']} Kenney), "
        f"{sum(row['webm'] for row in rows)} octets en WebM, contrôles spectraux, sonie, durée et ffprobe réussis, "
        f"version des fichiers {version}\n"
    )


if __name__ == "__main__":
    main()
