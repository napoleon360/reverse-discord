import argparse
import csv
import io
import sys
import urllib.request
from pathlib import Path

SOURCE_REPOSITORY = "https://github.com/lichess-org/chess-openings"
SOURCE_COMMIT = "48a8c0e733facfdc9a3723fe882e51ec28014074"
SOURCE_LICENSE = "CC0-1.0"
SOURCE_FILES = ("a.tsv", "b.tsv", "c.tsv", "d.tsv", "e.tsv")
SHORT_LINE_PLIES = 3
OUTPUT = Path(__file__).resolve().parents[2] / "data" / "games" / "chess_eco_fr.tsv"

FAMILIES = {
    "Alekhine Defense": "Défense Alekhine",
    "Amar Opening": "Ouverture Amar",
    "Amazon Attack": "Attaque Amazone",
    "Anderssen's Opening": "Ouverture Anderssen",
    "Australian Defense": "Défense australienne",
    "Barnes Defense": "Défense Barnes",
    "Barnes Opening": "Ouverture Barnes",
    "Basque Opening": "Ouverture basque",
    "Benko Gambit": "Gambit Benko",
    "Benko Gambit Accepted": "Gambit Benko accepté",
    "Benoni Defense": "Défense Benoni",
    "Bird Opening": "Ouverture Bird",
    "Bishop's Opening": "Ouverture du fou",
    "Blackmar-Diemer Gambit": "Gambit Blackmar-Diemer",
    "Bogo-Indian Defense": "Défense Bogo-indienne",
    "Bongcloud Attack": "Attaque Bongcloud",
    "Borg Defense": "Défense Borg",
    "Canard Opening": "Ouverture Canard",
    "Caro-Kann Defense": "Défense Caro-Kann",
    "Carr Defense": "Défense Carr",
    "Catalan Opening": "Ouverture catalane",
    "Center Game": "Partie du centre",
    "Center Game Accepted": "Partie du centre acceptée",
    "Clemenz Opening": "Ouverture Clemenz",
    "Duras Gambit": "Gambit Duras",
    "Dutch Defense": "Défense hollandaise",
    "East Indian Defense": "Défense indienne de l'Est",
    "English Defense": "Défense anglaise",
    "English Opening": "Ouverture anglaise",
    "English Orangutan": "Orang-outan anglais",
    "Englund Gambit": "Gambit Englund",
    "Englund Gambit Declined": "Gambit Englund refusé",
    "Four Knights Game": "Partie des quatre cavaliers",
    "French Defense": "Défense française",
    "Global Opening": "Ouverture Global",
    "Goldsmith Defense": "Défense Goldsmith",
    "Grob Opening": "Ouverture Grob",
    "Grünfeld Defense": "Défense Grünfeld",
    "Hippopotamus Defense": "Défense hippopotame",
    "Horwitz Defense": "Défense Horwitz",
    "Hungarian Opening": "Ouverture hongroise",
    "Indian Defense": "Défense indienne",
    "Italian Game": "Partie italienne",
    "King's Gambit": "Gambit du roi",
    "King's Gambit Accepted": "Gambit du roi accepté",
    "King's Gambit Declined": "Gambit du roi refusé",
    "King's Indian Attack": "Attaque est-indienne",
    "King's Indian Defense": "Défense est-indienne",
    "King's Knight Opening": "Ouverture du cavalier roi",
    "King's Pawn Game": "Partie du pion roi",
    "King's Pawn Opening": "Ouverture du pion roi",
    "Kádas Opening": "Ouverture Kádas",
    "Lasker Simul Special": "Spéciale simultanée Lasker",
    "Lemming Defense": "Défense Lemming",
    "Mieses Opening": "Ouverture Mieses",
    "Mikenas Defense": "Défense Mikenas",
    "Modern Defense": "Défense moderne",
    "Neo-Grünfeld Defense": "Défense néo-Grünfeld",
    "Nimzo-Indian Defense": "Défense nimzo-indienne",
    "Nimzo-Larsen Attack": "Attaque Nimzo-Larsen",
    "Nimzowitsch Defense": "Défense Nimzowitsch",
    "Old Indian Defense": "Ancienne défense indienne",
    "Owen Defense": "Défense Owen",
    "Paleface Attack": "Attaque Paleface",
    "Petrov's Defense": "Défense Petrov",
    "Philidor Defense": "Défense Philidor",
    "Pirc Defense": "Défense Pirc",
    "Polish Defense": "Défense polonaise",
    "Polish Opening": "Ouverture polonaise",
    "Portuguese Opening": "Ouverture portugaise",
    "Pseudo Queen's Indian Defense": "Pseudo-défense ouest-indienne",
    "Queen's Gambit": "Gambit dame",
    "Queen's Gambit Accepted": "Gambit dame accepté",
    "Queen's Gambit Declined": "Gambit dame refusé",
    "Queen's Indian Defense": "Défense ouest-indienne",
    "Queen's Pawn Game": "Partie du pion dame",
    "Rapport-Jobava System": "Système Rapport-Jobava",
    "Rat Defense": "Défense du rat",
    "Ruy Lopez": "Partie espagnole",
    "Réti Opening": "Ouverture Réti",
    "Saragossa Opening": "Ouverture Saragosse",
    "Scandinavian Defense": "Défense scandinave",
    "Scotch Game": "Partie écossaise",
    "Semi-Slav Defense": "Défense semi-slave",
    "Semi-Slav Defense Accepted": "Défense semi-slave acceptée",
    "Sicilian Defense": "Défense sicilienne",
    "Slav Defense": "Défense slave",
    "Sodium Attack": "Attaque Sodium",
    "St. George Defense": "Défense Saint-Georges",
    "Tarrasch Defense": "Défense Tarrasch",
    "Three Knights Opening": "Partie des trois cavaliers",
    "Trompowsky Attack": "Attaque Trompowsky",
    "Valencia Opening": "Ouverture Valence",
    "Van Geet Opening": "Ouverture Van Geet",
    "Van't Kruijs Opening": "Ouverture Van't Kruijs",
    "Vienna Game": "Partie viennoise",
    "Ware Defense": "Défense Ware",
    "Ware Opening": "Ouverture Ware",
    "Zukertort Opening": "Ouverture Zukertort",
}

PARTS = {
    "Accelerated Dragon": "dragon accéléré",
    "Accelerated London System": "système de Londres accéléré",
    "Accelerated Panov Attack": "attaque Panov accélérée",
    "Accelerated Variation": "variante accélérée",
    "Advance Line": "ligne d'avance",
    "Advance Variation": "variante d'avance",
    "Amsterdam Variation": "variante d'Amsterdam",
    "Anglo-Dutch Defense": "défense anglo-hollandaise",
    "Anglo-Indian Defense": "défense anglo-indienne",
    "Anglo-Lithuanian Variation": "variante anglo-lituanienne",
    "Anglo-Scandinavian Defense": "défense anglo-scandinave",
    "Anglo-Slav Variation": "variante anglo-slave",
    "Anti-Benoni Variation": "variante anti-Benoni",
    "Anti-Nimzo-Indian": "anti-nimzo-indienne",
    "Arctic Defense": "défense arctique",
    "Argentine Counterattack": "contre-attaque argentine",
    "Amazon Attack": "attaque Amazone",
    "Austrian Attack": "attaque autrichienne",
    "Bd3 Line": "ligne Fd3",
    "Beginner's Trap": "piège du débutant",
    "Berlin Defense": "défense berlinoise",
    "Berlin Variation": "variante berlinoise",
    "Birmingham Gambit": "gambit de Birmingham",
    "Black Mustang Defense": "défense Mustang noir",
    "Breyer": "Breyer",
    "Brick Variation": "variante de la brique",
    "Budapest Gambit": "gambit de Budapest",
    "Budapest Gambit Accepted": "gambit de Budapest accepté",
    "Caro-Kann Defensive System": "système défensif Caro-Kann",
    "Classical": "classique",
    "Classical Defense": "défense classique",
    "Classical Line": "ligne classique",
    "Classical Main Line": "ligne principale classique",
    "Classical System": "système classique",
    "Classical Variation": "variante classique",
    "Closed": "variante fermée",
    "Closed System": "système fermé",
    "Closed Variation": "variante fermée",
    "Crab Variation": "variante du crabe",
    "Czech Variation": "variante tchèque",
    "Debrecen Defense": "défense de Debrecen",
    "Declined Variation": "variante refusée",
    "Deferred Fianchetto": "fianchetto différé",
    "Delayed Exchange": "échange différé",
    "Delayed Exchange Variation": "variante d'échange différé",
    "Delayed Fianchetto": "fianchetto retardé",
    "Double Fianchetto": "double fianchetto",
    "Double Grob": "double Grob",
    "Double Spanish": "double espagnole",
    "Dragon Variation": "variante du dragon",
    "Dutch Defense": "défense hollandaise",
    "Dutch Variation": "variante hollandaise",
    "Düsseldorf Gambit": "gambit de Düsseldorf",
    "Early Deviations": "déviations précoces",
    "English Attack": "attaque anglaise",
    "English Variation": "variante anglaise",
    "Exchange Line": "ligne d'échange",
    "Exchange Variation": "variante d'échange",
    "Fianchetto Attack": "attaque en fianchetto",
    "Fianchetto Line": "ligne du fianchetto",
    "Fianchetto Variation": "variante du fianchetto",
    "Finnish Variation": "variante finlandaise",
    "Flank Variation": "variante de flanc",
    "Fluid Attack": "attaque fluide",
    "Four Knights Variation": "variante des quatre cavaliers",
    "Four Pawns Attack": "attaque des quatre pions",
    "French Variation": "variante française",
    "Full Line": "ligne complète",
    "Full Symmetry": "symétrie complète",
    "Full Symmetry Line": "ligne de symétrie complète",
    "Fully Accepted Variation": "variante entièrement acceptée",
    "Graz Attack": "attaque de Graz",
    "Great Snake Variation": "variante du grand serpent",
    "Hedgehog System": "système hérisson",
    "Horsefly Defense": "défense du taon",
    "Hungarian Attack": "attaque hongroise",
    "Hungarian Variation": "variante hongroise",
    "Improved Steinitz Defense": "défense Steinitz améliorée",
    "Indian Defense": "défense indienne",
    "Indian Variation": "variante indienne",
    "King David's Opening": "ouverture du roi David",
    "King's English Variation": "variante anglaise du roi",
    "King's Head Opening": "ouverture de la tête du roi",
    "King's Indian Attack": "attaque est-indienne",
    "King's Knight Variation": "variante du cavalier roi",
    "King's Knight's Gambit": "gambit du cavalier roi",
    "King's Pawn Line": "ligne du pion roi",
    "Kingside Fianchetto": "fianchetto côté roi",
    "Knight Attack": "attaque du cavalier",
    "Knight Defense": "défense du cavalier",
    "Knight Variation": "variante du cavalier",
    "Knights Variation": "variante des cavaliers",
    "Leningrad Variation": "variante de Leningrad",
    "Main Line": "ligne principale",
    "Makogonov Exchange Variation": "variante d'échange Makogonov",
    "Maróczy Bind": "étau Maróczy",
    "Meadow Hay Trap": "piège Meadow Hay",
    "Modern Attack": "attaque moderne",
    "Modern Bc4 Variation": "variante moderne avec Fc4",
    "Modern Defense": "défense moderne",
    "Modern Line": "ligne moderne",
    "Modern Main Line": "ligne principale moderne",
    "Modern Steinitz Defense": "défense Steinitz moderne",
    "Modern Variation": "variante moderne",
    "Modern Variations": "variantes modernes",
    "Moscow Variation": "variante de Moscou",
    "Napoleon Attack": "attaque Napoléon",
    "Neo-Catalan Declined": "néo-catalane refusée",
    "Neo-Modern Variation": "variante néo-moderne",
    "Neo-Orthodox Variation": "variante néo-orthodoxe",
    "Normal Defense": "défense normale",
    "Normal Line": "ligne normale",
    "Normal Variation": "variante normale",
    "Old Benoni": "ancienne Benoni",
    "Old Indian Attack": "attaque ancienne indienne",
    "Old Sicilian": "ancienne sicilienne",
    "Open": "variante ouverte",
    "Open Defense": "défense ouverte",
    "Open System": "système ouvert",
    "Open Variation": "variante ouverte",
    "Original Defense": "défense originale",
    "Orthodox Defense": "défense orthodoxe",
    "Orthodox Variation": "variante orthodoxe",
    "Outflank Variation": "variante de débordement",
    "Panno Main Line": "ligne principale Panno",
    "Pawn Push Variation": "variante de la poussée de pion",
    "Pawn Storm Variation": "variante de l'assaut de pions",
    "Poisoned Pawn Variation": "variante du pion empoisonné",
    "Polish Defense": "défense polonaise",
    "Polish Gambit": "gambit polonais",
    "Polish Variation": "variante polonaise",
    "Positional Defense": "défense positionnelle",
    "Positional Variation": "variante positionnelle",
    "Prague Variation": "variante de Prague",
    "Pseudo-Spanish Variation": "variante pseudo-espagnole",
    "Pterodactyl Variation": "variante ptérodactyle",
    "Queen's Gambit Invitation": "invitation au gambit dame",
    "Queen's Knight": "cavalier dame",
    "Queen's Knight Variation": "variante du cavalier dame",
    "Queenside Fianchetto Variation": "variante du fianchetto côté dame",
    "Quiet System": "système tranquille",
    "Quiet Variation": "variante tranquille",
    "Rare Defenses": "défenses rares",
    "Reversed Alekhine": "Alekhine inversée",
    "Reversed Closed Sicilian": "sicilienne fermée inversée",
    "Reversed French": "française inversée",
    "Reversed Mexican Defense": "défense mexicaine inversée",
    "Reversed Nimzowitsch": "Nimzowitsch inversée",
    "Reversed Rat": "rat inversé",
    "Reversed Sicilian": "sicilienne inversée",
    "Rio Gambit Accepted": "gambit de Rio accepté",
    "Russian Variation": "variante russe",
    "Santasiere's Folly": "folie de Santasiere",
    "Semi-Meran Variation": "variante semi-Meran",
    "Semi-Tarrasch Defense": "défense semi-Tarrasch",
    "Sicilian": "sicilienne",
    "Sicilian Invitation": "invitation sicilienne",
    "Sicilian Variation": "variante sicilienne",
    "Slav Invitation": "invitation slave",
    "Spanish Variation": "variante espagnole",
    "St. George Defense": "défense Saint-Georges",
    "St. Petersburg Variation": "variante de Saint-Pétersbourg",
    "Standard Development": "développement standard",
    "Steinitz Deferred": "Steinitz différée",
    "Symmetric Variation": "variante symétrique",
    "Symmetrical Line": "ligne symétrique",
    "Symmetrical Variation": "variante symétrique",
    "Tartakower-Indian": "indienne Tartakower",
    "The Potato": "la patate",
    "The Whale": "la baleine",
    "Three Knights": "trois cavaliers",
    "Three Knights System": "système des trois cavaliers",
    "Three Knights Variation": "variante des trois cavaliers",
    "Tortoise Opening": "ouverture de la tortue",
    "Traditional Line": "ligne traditionnelle",
    "Traditional System": "système traditionnel",
    "Traditional Variation": "variante traditionnelle",
    "Tübingen Gambit": "gambit de Tübingen",
    "Two Knights": "deux cavaliers",
    "Two Knights Attack": "attaque des deux cavaliers",
    "Two Knights Defense": "défense des deux cavaliers",
    "Two Knights Variation": "variante des deux cavaliers",
    "Ultra-Delayed Exchange Variation": "variante d'échange très différé",
    "Venice Attack": "attaque de Venise",
    "Vienna Gambit": "gambit viennois",
    "Vienna Variation": "variante viennoise",
    "Warsaw Variation": "variante de Varsovie",
    "Wayward Queen Attack": "attaque de la dame vagabonde",
    "West Indian Defense": "défense indienne de l'Ouest",
    "Wing Gambit": "gambit de l'aile",
    "Yugoslav": "yougoslave",
    "Yugoslav Attack": "attaque yougoslave",
    "Yugoslav Variation": "variante yougoslave",
    "Zagreb Variation": "variante de Zagreb",
    "Zurich Gambit": "gambit de Zurich",
    "Zurich Variation": "variante de Zurich",
}

SUFFIXES = (
    (" Gambit Accepted", "gambit {} accepté"),
    (" Gambit Declined", "gambit {} refusé"),
    (" Countergambit", "contre-gambit {}"),
    (" Counterattack", "contre-attaque {}"),
    (" Variations", "variantes {}"),
    (" Variation", "variante {}"),
    (" Attack", "attaque {}"),
    (" Defense", "défense {}"),
    (" Gambit", "gambit {}"),
    (" System", "système {}"),
    (" Line", "ligne {}"),
    (" Opening", "ouverture {}"),
    (" Invitation", "invitation {}"),
)

PROPER_ALONE = {"Hammerschlag", "Harmonist", "Mikenas-Carls", "Mujannah"}

FRENCH_PIECES = {"K": "R", "Q": "D", "R": "T", "B": "F", "N": "C"}


class Untranslated(Exception):
    pass


def french_move(token):
    return "".join(FRENCH_PIECES.get(letter, letter) for letter in token)


def proper(stem):
    if stem.endswith("'s"):
        stem = stem[:-2]
    if not stem or not stem[0].isupper():
        raise Untranslated(stem)
    return stem


def part_fr(part):
    if part in PARTS:
        return PARTS[part]
    if part in PROPER_ALONE:
        return part
    if part.startswith("with "):
        return "avec " + french_move(part[5:])
    if part[:1].isdigit() and ". " in part:
        number, _, move = part.partition(". ")
        return f"{number}.{french_move(move)}"
    for suffix, pattern in SUFFIXES:
        if part.endswith(suffix):
            return pattern.format(proper(part[: -len(suffix)]))
    raise Untranslated(part)


def name_fr(name):
    family, colon, rest = name.partition(": ")
    if not colon and ", " in family:
        family, rest = family.split(", ", 1)
    if family not in FAMILIES:
        raise Untranslated(family)
    parts = [part_fr(part) for part in rest.split(", ") if part]
    return ", ".join([FAMILIES[family], *parts])


def plies(pgn):
    return [token for token in pgn.split() if not token[0].isdigit()]


def read_rows(source):
    rows = []
    for file_name in SOURCE_FILES:
        if source is None:
            url = f"https://raw.githubusercontent.com/lichess-org/chess-openings/{SOURCE_COMMIT}/{file_name}"
            with urllib.request.urlopen(url, timeout=30) as response:
                text = response.read().decode("utf-8")
        else:
            text = (Path(source) / file_name).read_text(encoding="utf-8")
        reader = csv.reader(io.StringIO(text), delimiter="\t")
        header = next(reader)
        if header != ["eco", "name", "pgn"]:
            raise ValueError(f"{file_name}: unexpected header {header}")
        for eco, name, pgn in reader:
            rows.append((eco, name, plies(pgn)))
    return rows


def select(rows):
    shortest = {}
    for eco, name, moves in rows:
        depth = name.count(",") + (1 if ":" in name else 0)
        key = (len(moves), depth, name)
        if eco not in shortest or key < shortest[eco][0]:
            shortest[eco] = (key, name, moves)
    chosen = {(eco, name, tuple(moves)) for eco, (_, name, moves) in shortest.items()}
    chosen |= {(eco, name, tuple(moves)) for eco, name, moves in rows if len(moves) <= SHORT_LINE_PLIES}
    return sorted(chosen, key=lambda row: (row[0], len(row[2]), row[1], row[2]))


def main():
    parser = argparse.ArgumentParser(description="Builds data/games/chess_eco_fr.tsv from the lichess chess-openings tables.")
    parser.add_argument("--source", help="directory holding a.tsv to e.tsv of the pinned commit; downloaded when absent")
    parser.add_argument("--output", default=str(OUTPUT))
    arguments = parser.parse_args()
    rows = select(read_rows(arguments.source))
    codes = {eco for eco, _, _ in rows}
    expected = {f"{letter}{number:02d}" for letter in "ABCDE" for number in range(100)}
    if codes != expected:
        raise ValueError(f"missing codes: {sorted(expected - codes)}")
    missing = set()
    lines = []
    for eco, name, moves in rows:
        try:
            french = name_fr(name)
        except Untranslated as error:
            missing.add(str(error))
            continue
        lines.append("\t".join((eco, french, name, " ".join(moves))))
    if missing:
        raise SystemExit("untranslated: " + " | ".join(sorted(missing)))
    with open(arguments.output, "w", encoding="utf-8", newline="\n") as handle:
        handle.write("\n".join(lines) + "\n")
    print(f"{len(lines)} lines from {SOURCE_REPOSITORY} at {SOURCE_COMMIT} ({SOURCE_LICENSE}) written to {arguments.output}")


if __name__ == "__main__":
    sys.exit(main())
