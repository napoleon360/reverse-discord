use super::super::board::{square_name, Color, Kind, Piece, Square};
use super::model::Eval;
use super::tactics::Finding;
use rcord_proto::chess_review::MoveClass;

pub const ADVANTAGE: f64 = 60.0;
pub const DISADVANTAGE: f64 = 40.0;
pub const DECISIVE: f64 = 70.0;
pub const EDGE: f64 = 55.0;

pub fn french_san(san: &str) -> String {
    san.chars()
        .map(|letter| match letter {
            'K' => 'R',
            'Q' => 'D',
            'R' => 'T',
            'B' => 'F',
            'N' => 'C',
            other => other,
        })
        .collect()
}

pub fn numbered_line(move_number: u32, mover: Color, sans: &[String]) -> String {
    let mut text = String::new();
    let mut number = move_number;
    let mut color = mover;
    for (index, san) in sans.iter().enumerate() {
        if index > 0 {
            text.push(' ');
        }
        match color {
            Color::White => text.push_str(&format!("{number}.")),
            Color::Black if index == 0 => text.push_str(&format!("{number}...")),
            Color::Black => {}
        }
        text.push_str(&french_san(san));
        if color == Color::Black {
            number += 1;
        }
        color = color.other();
    }
    text
}

pub fn eval_text(eval: Eval) -> String {
    match eval {
        Eval::Cp(cp) => {
            let pawns = f64::from(cp) / 100.0;
            let shown = format!("{:.1}", pawns.abs()).replace('.', ",");
            if shown == "0,0" {
                shown
            } else if cp > 0 {
                format!("+{shown}")
            } else {
                format!("-{shown}")
            }
        }
        Eval::Mate(moves) if moves > 0 => format!("mat en {moves} pour les Blancs"),
        Eval::Mate(moves) => format!("mat en {} pour les Noirs", moves.unsigned_abs()),
        Eval::Mated(_) => "mat".into(),
    }
}

const fn noun(kind: Kind) -> (&'static str, bool) {
    match kind {
        Kind::Pawn => ("pion", false),
        Kind::Knight => ("Cavalier", false),
        Kind::Bishop => ("Fou", false),
        Kind::Rook => ("Tour", true),
        Kind::Queen => ("Dame", true),
        Kind::King => ("Roi", false),
    }
}

pub fn the(piece: Piece, square: Square) -> String {
    let (name, feminine) = noun(piece.kind);
    let article = if feminine { "la" } else { "le" };
    format!("{article} {name} en {}", square_name(square))
}

pub fn of_the(piece: Piece, square: Square) -> String {
    let (name, feminine) = noun(piece.kind);
    let article = if feminine { "de la" } else { "du" };
    format!("{article} {name} en {}", square_name(square))
}

fn joined(parts: &[String]) -> String {
    match parts {
        [] => String::new(),
        [single] => single.clone(),
        [head @ .., last] => format!("{} et {last}", head.join(", ")),
    }
}

fn moves_word(count: u32) -> String {
    if count <= 1 {
        "en un coup".into()
    } else {
        format!("en {count} coups")
    }
}

pub fn tactic_sentence(found: &[Finding]) -> Option<String> {
    let rank = |finding: &Finding| match finding {
        Finding::Checkmate => 0,
        Finding::Fork { .. } => 1,
        Finding::Discovered { .. } => 2,
        Finding::Skewer { .. } => 3,
        Finding::Pin { .. } => 4,
        Finding::Promotion { .. } => 5,
        Finding::MaterialGain { .. } => 6,
        Finding::Castling { .. } => 7,
        Finding::Hanging { .. } | Finding::Sacrifice { .. } => 8,
    };
    let finding = found
        .iter()
        .filter(|finding| rank(finding) < 8)
        .min_by_key(|finding| rank(finding))?;
    Some(match finding {
        Finding::Checkmate => "Échec et mat.".into(),
        Finding::Fork { at, piece, targets } => {
            let names: Vec<String> = targets
                .iter()
                .map(|(square, target)| the(*target, *square))
                .collect();
            format!("Fourchette {} sur {}.", of_the(*piece, *at), joined(&names))
        }
        Finding::Discovered { by, target } => format!(
            "Attaque à la découverte {} sur {}.",
            of_the(by.1, by.0),
            the(target.1, target.0)
        ),
        Finding::Skewer { front, back, .. } => format!(
            "Enfilade : {} doit s'écarter et {} tombe.",
            the(front.1, front.0),
            the(back.1, back.0)
        ),
        Finding::Pin { pinned, behind, .. } => format!(
            "Clouage : {} ne peut plus bouger sans exposer {}.",
            the(pinned.1, pinned.0),
            the(behind.1, behind.0)
        ),
        Finding::Promotion { kind, .. } => {
            let (name, feminine) = noun(*kind);
            let article = if feminine { "une" } else { "un" };
            format!("Promotion en {article} {name}.")
        }
        Finding::MaterialGain { .. } => "Ce coup gagne du matériel.".into(),
        Finding::Castling { .. } => "Le Roi est mis à l'abri par le roque.".into(),
        Finding::Hanging { .. } | Finding::Sacrifice { .. } => return None,
    })
}

fn threat_sentence(found: &[Finding]) -> Option<String> {
    found.iter().find_map(|finding| match finding {
        Finding::Fork { at, piece, .. } => Some(format!(
            "Ce coup permet une fourchette {}.",
            of_the(*piece, *at)
        )),
        Finding::Discovered { .. } => Some("Ce coup permet une attaque à la découverte.".into()),
        Finding::Skewer { back, .. } => Some(format!(
            "Ce coup permet une enfilade qui gagne {}.",
            the(back.1, back.0)
        )),
        Finding::Pin { pinned, .. } => Some(format!(
            "Ce coup permet de clouer {}.",
            the(pinned.1, pinned.0)
        )),
        Finding::MaterialGain { .. } => {
            Some("Ce coup permet à l'adversaire de gagner du matériel.".into())
        }
        Finding::Promotion { .. } => Some("Ce coup laisse l'adversaire promouvoir un pion.".into()),
        Finding::Checkmate
        | Finding::Castling { .. }
        | Finding::Hanging { .. }
        | Finding::Sacrifice { .. } => None,
    })
}

pub struct Line<'a> {
    pub move_number: u32,
    pub mover: Color,
    pub sans: &'a [String],
    pub eval: Eval,
}

impl Line<'_> {
    pub fn text(&self) -> String {
        format!(
            "{} ({})",
            numbered_line(self.move_number, self.mover, self.sans),
            eval_text(self.eval)
        )
    }
}

pub struct Coaching<'a> {
    pub class: Option<MoveClass>,
    pub mover: Color,
    pub opening: Option<&'a str>,
    pub before: Option<Eval>,
    pub after: Option<Eval>,
    pub played: &'a [Finding],
    pub hanging: Option<&'a Finding>,
    pub threat: &'a [Finding],
    pub weakens_king: bool,
    pub best: Option<Line<'a>>,
    pub best_findings: &'a [Finding],
    pub continuation: Option<Line<'a>>,
}

impl Coaching<'_> {
    fn error_reason(&self, before: Eval, after: Eval) -> String {
        let mover = self.mover;
        let opponent = mover.other();
        if let (None, Some(moves)) = (before.mate_for(opponent), after.mate_for(opponent)) {
            return format!(
                "Ce coup permet à l'adversaire de mater {}.",
                moves_word(moves)
            );
        }
        if let (Some(moves), None) = (before.mate_for(mover), after.mate_for(mover)) {
            return format!("Ce coup laisse passer un mat {}.", moves_word(moves));
        }
        if let Some(Finding::Hanging { at, piece }) = self.hanging {
            return format!("Ce coup laisse {} sans défense.", the(*piece, *at));
        }
        if let Some(sentence) = threat_sentence(self.threat) {
            return sentence;
        }
        if self.weakens_king {
            return "Ce coup affaiblit la protection du Roi.".into();
        }
        let was = before.win_for(mover);
        let now = after.win_for(mover);
        if was >= ADVANTAGE && now < ADVANTAGE {
            "Ce coup laisse échapper l'avantage.".into()
        } else if was >= DISADVANTAGE && now < DISADVANTAGE {
            "Ce coup donne l'avantage à l'adversaire.".into()
        } else if was < DISADVANTAGE {
            "Ce coup aggrave une position déjà difficile.".into()
        } else {
            "Ce coup cède une partie de l'évaluation sans nécessité.".into()
        }
    }

    fn miss_reason(&self) -> String {
        if self.best_findings.contains(&Finding::Checkmate)
            || self
                .best
                .as_ref()
                .is_some_and(|line| line.eval.mate_for(self.mover).is_some())
        {
            return "L'adversaire venait de se tromper : un mat forcé était possible.".into();
        }
        let winning = self
            .best_findings
            .iter()
            .any(|finding| matches!(finding, Finding::MaterialGain { .. } | Finding::Fork { .. }));
        if winning {
            "L'adversaire venait de se tromper : il fallait gagner du matériel.".into()
        } else {
            "L'adversaire venait de se tromper : il fallait en profiter.".into()
        }
    }

    fn standing(&self, after: Eval) -> &'static str {
        if after.mate_for(self.mover).is_some() {
            "mène à un mat forcé"
        } else {
            let win = after.win_for(self.mover);
            if win >= DECISIVE {
                "donne un avantage décisif"
            } else if win >= EDGE {
                "donne l'avantage"
            } else {
                "maintient l'équilibre"
            }
        }
    }

    fn with_line(mut text: String, prefix: &str, line: Option<&Line<'_>>) -> String {
        if let Some(line) = line.filter(|line| !line.sans.is_empty()) {
            text.push(' ');
            text.push_str(prefix);
            text.push_str(&line.text());
            text.push('.');
        }
        text
    }

    pub fn explain(&self) -> Option<String> {
        let tactic = tactic_sentence(self.played);
        let class = match self.class {
            Some(class) => class,
            None => return tactic,
        };
        let label = class.label();
        if class == MoveClass::Book {
            return Some(match self.opening {
                Some(name) => format!("{label} — {name}."),
                None => format!("{label} — coup répertorié dans les ouvertures."),
            });
        }
        let (Some(before), Some(after)) = (self.before, self.after) else {
            return tactic;
        };
        let text = match class {
            MoveClass::Brilliant => {
                let subject = self
                    .played
                    .iter()
                    .find_map(|finding| match finding {
                        Finding::Sacrifice { at, piece, .. } => {
                            Some(format!("Le sacrifice {}", of_the(*piece, *at)))
                        }
                        _ => None,
                    })
                    .unwrap_or_else(|| "Ce sacrifice".into());
                let mut text = format!("{label} — {subject} {}.", self.standing(after));
                if let Some(tactic) = tactic {
                    text.push(' ');
                    text.push_str(&tactic);
                }
                Self::with_line(text, "Suite : ", self.continuation.as_ref())
            }
            MoveClass::Great => {
                let win = after.win_for(self.mover);
                let reach = if after.mate_for(self.mover).is_some() {
                    "Seul coup qui mène au mat."
                } else if win >= EDGE {
                    "Seul coup qui conserve l'avantage."
                } else if win >= DISADVANTAGE {
                    "Seul coup qui maintient l'équilibre."
                } else {
                    "Seul coup qui limite les dégâts."
                };
                let mut text = format!("{label} — {reach}");
                if let Some(tactic) = tactic {
                    text.push(' ');
                    text.push_str(&tactic);
                }
                Self::with_line(text, "Suite : ", self.continuation.as_ref())
            }
            MoveClass::Book | MoveClass::Best | MoveClass::Excellent | MoveClass::Good => {
                let mut text = format!("{label}.");
                if let Some(tactic) = tactic {
                    text.push(' ');
                    text.push_str(&tactic);
                }
                text
            }
            MoveClass::Miss => Self::with_line(
                format!("{label} — {}", self.miss_reason()),
                "La meilleure suite était ",
                self.best.as_ref(),
            ),
            MoveClass::Inaccuracy | MoveClass::Mistake | MoveClass::Blunder => Self::with_line(
                format!("{label} — {}", self.error_reason(before, after)),
                "La meilleure suite était ",
                self.best.as_ref(),
            ),
        };
        Some(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::activities::games::chess::board::parse_square;

    fn square(name: &str) -> Square {
        parse_square(name).expect("square")
    }

    fn sans(moves: &[&str]) -> Vec<String> {
        moves.iter().map(|san| (*san).to_string()).collect()
    }

    fn coaching<'a>(class: MoveClass, before: Eval, after: Eval) -> Coaching<'a> {
        Coaching {
            class: Some(class),
            mover: Color::White,
            opening: None,
            before: Some(before),
            after: Some(after),
            played: &[],
            hanging: None,
            threat: &[],
            weakens_king: false,
            best: None,
            best_findings: &[],
            continuation: None,
        }
    }

    #[test]
    fn notation_is_french_with_move_numbers_and_decimal_commas() {
        assert_eq!(french_san("Nxe5+"), "Cxe5+");
        assert_eq!(french_san("exd8=Q#"), "exd8=D#");
        assert_eq!(french_san("O-O-O"), "O-O-O");
        assert_eq!(french_san("Kb1"), "Rb1");
        assert_eq!(
            numbered_line(18, Color::White, &sans(&["Bb3", "Nxe4", "Rxe4"])),
            "18.Fb3 Cxe4 19.Txe4"
        );
        assert_eq!(
            numbered_line(18, Color::Black, &sans(&["Bb3", "Re1"])),
            "18...Fb3 19.Te1"
        );
        assert_eq!(eval_text(Eval::Cp(180)), "+1,8");
        assert_eq!(eval_text(Eval::Cp(-42)), "-0,4");
        assert_eq!(eval_text(Eval::Cp(3)), "0,0");
        assert_eq!(eval_text(Eval::Mate(-2)), "mat en 2 pour les Noirs");
    }

    #[test]
    fn a_blunder_names_the_loose_piece_and_the_better_line() {
        let bishop = Piece::new(Color::White, Kind::Bishop);
        let hanging = Finding::Hanging {
            at: square("c4"),
            piece: bishop,
        };
        let best = sans(&["Bb3", "Nxe4", "Rxe4"]);
        let mut coach = coaching(MoveClass::Blunder, Eval::Cp(180), Eval::Cp(-150));
        coach.hanging = Some(&hanging);
        coach.best = Some(Line {
            move_number: 18,
            mover: Color::White,
            sans: &best,
            eval: Eval::Cp(180),
        });
        assert_eq!(
            coach.explain().as_deref(),
            Some("Gaffe — Ce coup laisse le Fou en c4 sans défense. La meilleure suite était 18.Fb3 Cxe4 19.Txe4 (+1,8).")
        );
    }

    #[test]
    fn mates_given_away_or_allowed_are_spelled_out() {
        let allowed = coaching(MoveClass::Blunder, Eval::Cp(0), Eval::Mate(-2));
        assert_eq!(
            allowed.explain().as_deref(),
            Some("Gaffe — Ce coup permet à l'adversaire de mater en 2 coups.")
        );
        let missed = coaching(MoveClass::Inaccuracy, Eval::Mate(1), Eval::Cp(1_500));
        assert_eq!(
            missed.explain().as_deref(),
            Some("Imprécision — Ce coup laisse passer un mat en un coup.")
        );
    }

    #[test]
    fn a_fork_allowed_or_played_is_described() {
        let knight = Piece::new(Color::Black, Kind::Knight);
        let fork = Finding::Fork {
            at: square("c2"),
            piece: knight,
            targets: vec![
                (square("e1"), Piece::new(Color::White, Kind::King)),
                (square("a1"), Piece::new(Color::White, Kind::Rook)),
            ],
        };
        let threat = [fork.clone()];
        let mut coach = coaching(MoveClass::Mistake, Eval::Cp(40), Eval::Cp(-200));
        coach.threat = &threat;
        assert_eq!(
            coach.explain().as_deref(),
            Some("Erreur — Ce coup permet une fourchette du Cavalier en c2.")
        );
        let mut good = coaching(MoveClass::Best, Eval::Cp(-40), Eval::Cp(-250));
        good.mover = Color::Black;
        good.played = &threat;
        assert_eq!(
            good.explain().as_deref(),
            Some("Meilleur coup. Fourchette du Cavalier en c2 sur le Roi en e1 et la Tour en a1.")
        );
    }

    #[test]
    fn brilliant_great_miss_and_book_moves_get_their_own_wording() {
        let sacrifice = [Finding::Sacrifice {
            at: square("h7"),
            piece: Piece::new(Color::White, Kind::Bishop),
            amount: 3,
        }];
        let line = sans(&["Bxh7+", "Kxh7", "Ng5+"]);
        let mut brilliant = coaching(MoveClass::Brilliant, Eval::Cp(50), Eval::Cp(320));
        brilliant.played = &sacrifice;
        brilliant.continuation = Some(Line {
            move_number: 12,
            mover: Color::White,
            sans: &line,
            eval: Eval::Cp(320),
        });
        assert_eq!(
            brilliant.explain().as_deref(),
            Some("Coup brillant — Le sacrifice du Fou en h7 donne un avantage décisif. Suite : 12.Fxh7+ Rxh7 13.Cg5+ (+3,2).")
        );
        let great = coaching(MoveClass::Great, Eval::Cp(0), Eval::Cp(10));
        assert_eq!(
            great.explain().as_deref(),
            Some("Très bon coup — Seul coup qui maintient l'équilibre.")
        );
        let best = sans(&["Qxd8+"]);
        let mut miss = coaching(MoveClass::Miss, Eval::Cp(600), Eval::Cp(30));
        miss.best = Some(Line {
            move_number: 20,
            mover: Color::White,
            sans: &best,
            eval: Eval::Cp(600),
        });
        miss.best_findings = &[Finding::MaterialGain { amount: 5 }];
        assert_eq!(
            miss.explain().as_deref(),
            Some("Occasion manquée — L'adversaire venait de se tromper : il fallait gagner du matériel. La meilleure suite était 20.Dxd8+ (+6,0).")
        );
        let mut book = coaching(MoveClass::Book, Eval::Cp(0), Eval::Cp(0));
        book.opening = Some("Partie italienne (C50)");
        assert_eq!(
            book.explain().as_deref(),
            Some("Théorie — Partie italienne (C50).")
        );
        book.before = None;
        assert_eq!(
            book.explain().as_deref(),
            Some("Théorie — Partie italienne (C50).")
        );
        book.opening = None;
        assert_eq!(
            book.explain().as_deref(),
            Some("Théorie — coup répertorié dans les ouvertures.")
        );
        let mut fallback = coaching(MoveClass::Best, Eval::Cp(0), Eval::Cp(0));
        fallback.class = None;
        fallback.played = &[Finding::Castling { king_side: true }];
        assert_eq!(
            fallback.explain().as_deref(),
            Some("Le Roi est mis à l'abri par le roque.")
        );
    }
}
