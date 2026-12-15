use super::super::board::Position;
use super::game::find_san;
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

const SOURCE: &str = include_str!("../../../../../../../data/games/chess_eco_fr.tsv");

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Opening {
    pub eco: &'static str,
    pub name: &'static str,
    pub source: &'static str,
    pub moves: Vec<&'static str>,
}

pub struct EcoBook {
    openings: Vec<Opening>,
    named: HashMap<String, usize>,
    tree: HashSet<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BookWalk {
    pub book_plies: usize,
    pub opening: Option<(usize, &'static Opening)>,
}

fn parse() -> EcoBook {
    let mut openings = Vec::new();
    let mut named = HashMap::new();
    let mut tree = HashSet::new();
    for line in SOURCE.lines().filter(|line| !line.trim().is_empty()) {
        let fields: Vec<&'static str> = line.split('\t').collect();
        let [eco, name, source, moves] = fields[..] else {
            continue;
        };
        let moves: Vec<&'static str> = moves.split_whitespace().collect();
        let mut position = Position::start();
        let mut keys = Vec::with_capacity(moves.len());
        let mut legal = true;
        for san in &moves {
            match find_san(&position, san) {
                Some(mv) => {
                    position = position.after(mv);
                    keys.push(position.repetition_key());
                }
                None => {
                    legal = false;
                    break;
                }
            }
        }
        if !legal || keys.is_empty() {
            continue;
        }
        let index = openings.len();
        if let Some(last) = keys.last() {
            named.entry(last.clone()).or_insert(index);
        }
        tree.extend(keys);
        openings.push(Opening {
            eco,
            name,
            source,
            moves,
        });
    }
    EcoBook {
        openings,
        named,
        tree,
    }
}

pub fn book() -> &'static EcoBook {
    static BOOK: OnceLock<EcoBook> = OnceLock::new();
    BOOK.get_or_init(parse)
}

impl EcoBook {
    pub fn len(&self) -> usize {
        self.openings.len()
    }

    pub fn is_empty(&self) -> bool {
        self.openings.is_empty()
    }

    pub fn openings(&self) -> &[Opening] {
        &self.openings
    }

    pub fn named(&self, position: &Position) -> Option<&Opening> {
        self.named
            .get(&position.repetition_key())
            .map(|index| &self.openings[*index])
    }

    pub fn contains(&self, position: &Position) -> bool {
        self.tree.contains(&position.repetition_key())
    }

    pub fn walk(&'static self, positions: &[Position]) -> BookWalk {
        let mut walk = BookWalk {
            book_plies: 0,
            opening: None,
        };
        for (ply, position) in positions.iter().enumerate().skip(1) {
            if !self.contains(position) {
                break;
            }
            walk.book_plies = ply;
            if let Some(opening) = self.named(position) {
                walk.opening = Some((ply, opening));
            }
        }
        walk
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    fn walk_of(sans: &[&str]) -> BookWalk {
        let mut positions = vec![Position::start()];
        for san in sans {
            let current = positions.last().expect("position");
            let mv = find_san(current, san).expect("legal");
            positions.push(current.after(mv));
        }
        book().walk(&positions)
    }

    fn opening_of(sans: &[&str]) -> (&'static str, &'static str) {
        let (_, opening) = walk_of(sans).opening.expect("named");
        (opening.eco, opening.name)
    }

    #[test]
    fn every_embedded_line_replays_and_all_five_hundred_codes_are_present() {
        let source_lines = SOURCE.lines().filter(|line| !line.is_empty()).count();
        assert_eq!(book().len(), source_lines, "every line replays legally");
        assert!(book().len() >= 400);
        let codes: BTreeSet<&str> = book()
            .openings()
            .iter()
            .map(|opening| opening.eco)
            .collect();
        assert_eq!(codes.len(), 500);
        assert!(codes.contains("A00") && codes.contains("E99"));
        for opening in book().openings() {
            assert!(!opening.name.is_empty() && !opening.source.is_empty());
            assert!(opening.name.chars().next().is_some_and(char::is_uppercase));
        }
    }

    #[test]
    fn french_names_follow_one_spelling_and_french_usage() {
        for opening in book().openings() {
            let name = opening.name;
            for odd in [
                "indienne de l'Est",
                "indienne de l'Ouest",
                "Est-indienne",
                "Ouest-indienne",
                "est indienne",
                "ouest indienne",
                "Bogo-indienne",
                "Ouverture du fou",
                "Ouverture du cavalier roi",
                "Ouverture du pion roi",
                "Ouverture portugaise",
            ] {
                assert!(!name.contains(odd), "{} {name}", opening.eco);
            }
            if opening.source.starts_with("King's Indian") {
                assert!(name.contains("est-indienne"), "{} {name}", opening.eco);
            }
            if opening.source.starts_with("Queen's Indian") {
                assert!(name.contains("ouest-indienne"), "{} {name}", opening.eco);
            }
        }
        assert_eq!(opening_of(&["e4", "e5", "Bc4"]), ("C23", "Partie du fou"));
        assert_eq!(
            opening_of(&["e4", "e5", "Nf3"]),
            ("C40", "Partie du cavalier roi")
        );
    }

    #[test]
    fn well_known_openings_get_their_code_and_french_name() {
        assert_eq!(
            opening_of(&["e4", "e5", "Nf3", "Nc6", "Bc4"]),
            ("C50", "Partie italienne")
        );
        assert_eq!(
            opening_of(&["e4", "c5", "Nf3", "d6", "d4", "cxd4", "Nxd4", "Nf6", "Nc3", "a6"]),
            ("B90", "Défense sicilienne, variante Najdorf")
        );
        assert_eq!(opening_of(&["b4"]).1, "Ouverture polonaise");
        assert_eq!(opening_of(&["g4"]).1, "Ouverture Grob");
        assert_eq!(opening_of(&["e4", "b6"]).1, "Défense Owen");
        assert_eq!(
            opening_of(&["d4", "d5", "Bf4"]).1,
            "Partie du pion dame, système de Londres accéléré"
        );
    }

    #[test]
    fn a_transposition_finds_the_opening_and_leaving_the_tree_ends_the_book() {
        let direct = opening_of(&["d4", "Nf6", "c4", "e6", "Nc3", "Bb4"]);
        let transposed = opening_of(&["c4", "e6", "Nc3", "Nf6", "d4", "Bb4"]);
        assert_eq!(direct, ("E20", "Défense nimzo-indienne"));
        assert_eq!(transposed, direct);
        let walk = walk_of(&["e4", "e5", "Nf3", "Nc6", "Bc4", "a5", "a3"]);
        assert_eq!(walk.book_plies, 5);
        assert_eq!(walk.opening.map(|(ply, _)| ply), Some(5));
        let none = walk_of(&["a3", "h5", "h3"]);
        assert!(none.book_plies <= 2);
    }
}
