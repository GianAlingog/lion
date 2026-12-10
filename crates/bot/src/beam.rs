use std::collections::VecDeque;

use engine::{
    board::{Board, LockData},
    game::{Game, next_streaks},
    garbage::{Clear, attack},
    movegen::placements,
    piece::{Piece, Placement},
    srs::SpinKind,
};

use crate::{Bot, Candidate, Move, rank};

pub const N: usize = 9;

#[cfg_attr(
    feature = "serde",
    derive(serde::Deserialize),
    serde(deny_unknown_fields)
)]
#[derive(Clone, Copy)]
pub struct Weights {
    pub holes: f64,
    pub cumulative_wells: f64,
    pub row_transitions: f64,
    pub column_transitions: f64,
    pub landing_height: f64,
    pub eroded_cells: f64,
    pub attack: f64,
    pub b2b: f64,
    // pub combo: f64,
    pub danger: f64,
}

impl Weights {
    #[must_use]
    pub fn to_array(self) -> [f64; N] {
        let Weights {
            holes,
            cumulative_wells,
            row_transitions,
            column_transitions,
            landing_height,
            eroded_cells,
            attack,
            b2b,
            danger,
        } = self;
        [
            holes,
            cumulative_wells,
            row_transitions,
            column_transitions,
            landing_height,
            eroded_cells,
            attack,
            b2b,
            danger,
        ]
    }
}

impl TryFrom<Vec<f64>> for Weights {
    type Error = String;
    fn try_from(value: Vec<f64>) -> Result<Self, Self::Error> {
        let [
            holes,
            cumulative_wells,
            row_transitions,
            column_transitions,
            landing_height,
            eroded_cells,
            attack,
            b2b,
            danger,
        ] = value
            .try_into()
            .map_err(|v: Vec<f64>| format!("need exactly {N} weights, got {}", v.len()))?;
        Ok(Weights {
            holes,
            cumulative_wells,
            row_transitions,
            column_transitions,
            landing_height,
            eroded_cells,
            attack,
            b2b,
            danger,
        })
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Features {
    pub holes: f64,
    pub cumulative_wells: f64,
    pub row_transitions: f64,
    pub column_transitions: f64,
    pub landing_height: f64,
    pub eroded_cells: f64,
    pub attack: f64,
    pub b2b: f64,
    pub danger: f64,
}

impl Features {
    #[must_use]
    pub fn to_array(self) -> [f64; N] {
        let Features {
            holes,
            cumulative_wells,
            row_transitions,
            column_transitions,
            landing_height,
            eroded_cells,
            attack,
            b2b,
            danger,
        } = self;
        [
            holes,
            cumulative_wells,
            row_transitions,
            column_transitions,
            landing_height,
            eroded_cells,
            attack,
            b2b,
            danger,
        ]
    }

    #[must_use]
    pub fn extract(
        board: &Board,
        landing_height: f64,
        eroded_cells: u32,
        attack: u32,
        b2b: u32,
        incoming: u32,
    ) -> Self {
        Features {
            holes: f64::from(board.count_holes()),
            cumulative_wells: f64::from(board.cumulative_wells()),
            row_transitions: f64::from(board.row_transitions()),
            column_transitions: f64::from(board.column_transitions()),
            landing_height,
            eroded_cells: f64::from(eroded_cells),
            attack: f64::from(attack),
            b2b: f64::from(b2b),
            danger: ((f64::from(board.max_height() + incoming) - 8.0)
                / (f64::from(Board::VIEW_HEIGHT_U8) - 8.0))
                .clamp(0.0, 1.0),
            // Piecewise starting from 8
        }
    }

    #[must_use]
    pub fn score(&self, w: &Weights) -> f64 {
        self.to_array()
            .iter()
            .zip(w.to_array().iter())
            .map(|(f, w)| f * w)
            .sum()
    }
}

#[derive(Clone, Copy)]
struct Node {
    board: Board,
    hold: Option<Piece>,
    // use_hold: bool,
    next: usize,
    incoming: u32,
    b2b: u32,
    combo: u32,
    cumulative: f64,
    estimate: f64,
    root: Option<(Placement, SpinKind, bool)>,
}

type State = (Piece, usize, bool, Option<Piece>);
impl Node {
    fn next(self, queue: &VecDeque<Piece>) -> [Option<State>; 2] {
        let mut out = [None; 2];
        if let Some(&p) = queue.get(self.next) {
            out[0] = Some((p, self.next + 1, false, self.hold));

            if let Some(q) = self.hold {
                out[1] = Some((q, self.next + 1, true, Some(p)));
            } else if let Some(&q) = queue.get(self.next + 1) {
                out[1] = Some((q, self.next + 2, true, Some(p)));
            }
        }

        out
    }
}

fn rank_nodes(a: &Node, b: &Node) -> std::cmp::Ordering {
    b.estimate
        .total_cmp(&a.estimate)
        .then_with(|| a.root.cmp(&b.root))
        .then_with(|| a.board.cmp(&b.board))
        .then_with(|| a.hold.cmp(&b.hold))
        .then_with(|| a.next.cmp(&b.next))
}

#[cfg_attr(
    feature = "serde",
    derive(serde::Deserialize),
    serde(deny_unknown_fields)
)]
pub struct Config {
    pub weights: Weights,
    pub depth: usize,
    pub width: usize,
}

pub struct Beam {
    pub weights: Weights,
    pub depth: usize,
    pub width: usize,
    curr_buf: Vec<Node>,
    next_buf: Vec<Node>,
    placement_buf: Vec<(Placement, SpinKind)>,
    out_buf: Vec<Candidate>,
}

impl Beam {
    const NAMES: [&'static str; N] = [
        "holes",
        "cumulative_wells",
        "row_transitions",
        "column_transitions",
        "landing_height",
        "eroded_cells",
        "attack",
        "b2b",
        "danger",
    ];

    #[must_use]
    pub fn new(cfg: &Config) -> Self {
        Beam {
            weights: cfg.weights,
            depth: cfg.depth,
            width: cfg.width,
            curr_buf: Vec::new(),
            next_buf: Vec::new(),
            placement_buf: Vec::new(),
            out_buf: Vec::new(),
        }
    }

    /// # Panics
    ///
    /// May panic on taking cell min/max
    /// May panic on taking preview indices 0 or 1
    // I don't see a good way to refactor this for the line count.
    // A lot of the code is completely localized and low EV to factor out.
    #[allow(clippy::too_many_lines)]
    pub fn candidates(&mut self, game: &Game) {
        self.curr_buf.clear();
        self.next_buf.clear();

        // Initialize with root
        let base = Node {
            board: game.board,
            hold: game.hold,
            next: 0,
            incoming: game.garbage.incoming(),
            b2b: game.b2b,
            combo: game.combo,
            cumulative: 0.0,
            estimate: 0.0,
            root: None,
        };

        self.curr_buf.push(base);

        let rules = game.rules();

        // Go through all depths
        for _ in 1..=self.depth {
            self.next_buf.clear();
            for node in &self.curr_buf {
                for (piece, next, use_hold, hold) in node.next(&game.queue).into_iter().flatten() {
                    self.placement_buf.clear();
                    placements(&node.board, piece, &mut self.placement_buf);
                    for &(placement, spin) in &self.placement_buf {
                        let mut next_board = node.board;
                        let LockData {
                            lines: lines_cleared,
                            eroded_cells,
                        } = next_board.lock(placement);

                        let min_y = placement.cells().iter().map(|(_, y)| *y).min().unwrap();
                        let max_y = placement.cells().iter().map(|(_, y)| *y).max().unwrap();
                        let landing_height = f64::from(min_y + max_y) / 2.0 + 1.0;

                        let perfect_clear = lines_cleared > 0 && next_board.is_empty();

                        let attack: u32 = attack(
                            &rules,
                            &Clear {
                                lines_cleared,
                                spin,
                                perfect_clear,
                                b2b: node.b2b,
                                combo: node.combo,
                            },
                        );

                        let cancel = node.incoming.min(attack);
                        let attack = attack - cancel;
                        let incoming = node.incoming - cancel;

                        let (b2b, combo) = next_streaks(lines_cleared, spin, node.b2b, node.combo);

                        let features = Features::extract(
                            &next_board,
                            landing_height,
                            eroded_cells,
                            attack,
                            b2b,
                            incoming,
                        );

                        // Calculate any accumulated score here
                        let mut accumulated_score = node.cumulative;
                        accumulated_score += f64::from(eroded_cells) * self.weights.eroded_cells;
                        accumulated_score += landing_height * self.weights.landing_height;
                        accumulated_score += f64::from(attack) * self.weights.attack;

                        self.next_buf.push(Node {
                            board: next_board,
                            hold,
                            next,
                            incoming,
                            b2b,
                            combo,
                            cumulative: accumulated_score,
                            estimate: node.cumulative + features.score(&self.weights),
                            root: if let Some(root) = node.root {
                                Some(root)
                            } else {
                                Some((placement, spin, use_hold))
                            },
                        });
                    }
                }
            }

            if self.next_buf.is_empty() {
                break;
            }

            // Dedup
            // let mut best: HashMap<(Board, Option<Piece>, usize), Node> = HashMap::new();
            // let mut best: BTreeMap<(Board, Option<Piece>, usize), Node> = BTreeMap::new();
            self.next_buf.sort_unstable_by(|a, b| {
                a.board
                    .cmp(&b.board)
                    .then(a.hold.cmp(&b.hold))
                    .then(a.next.cmp(&b.next))
                    .then_with(|| rank_nodes(a, b))
            });
            self.next_buf
                .dedup_by(|a, b| a.board == b.board && a.hold == b.hold && a.next == b.next);

            let real_width = self.width.min(self.next_buf.len());
            self.next_buf
                .select_nth_unstable_by(real_width - 1, rank_nodes);
            self.next_buf.truncate(real_width);

            std::mem::swap(&mut self.curr_buf, &mut self.next_buf);
        }

        // TODO: Revisit for multi-piece preview display
        // Take accumulated score + static board score
        self.out_buf.clear();
        for node in &self.curr_buf {
            let features = Features::extract(&node.board, 0.0, 0, 0, node.b2b, node.incoming);
            let (placement, spin, use_hold) = node.root.unwrap();
            self.out_buf.push(Candidate {
                mv: Move {
                    placement,
                    spin,
                    use_hold,
                },
                score: node.cumulative + features.score(&self.weights),
            });
        }
    }
}

impl Bot for Beam {
    fn name(&self) -> &'static str {
        "Beam 1.0"
    }

    fn pick(&mut self, game: &Game) -> Option<Move> {
        self.candidates(game);
        self.out_buf.iter().min_by(|a, b| rank(a, b)).map(|c| c.mv)
    }

    fn moves(&mut self, game: &Game) -> Vec<Candidate> {
        self.candidates(game);
        self.out_buf.sort_unstable_by(rank);
        self.out_buf.clone()
    }

    fn feature_names(&self) -> &'static [&'static str] {
        &Beam::NAMES
    }

    fn weights(&self) -> Vec<f64> {
        self.weights.to_array().to_vec()
    }
}

#[cfg(test)]
mod tests {
    use crate::{Bot, beam::Beam};
    use engine::{game::Game, rules::Ruleset};

    #[test]
    fn deterministic_beam() {
        let mut game = Game::new(0xDEAD_BEEF_u64, 5, Ruleset::default());
        let mut bot = Beam::new(&super::Config {
            weights: crate::beam::Weights::try_from(vec![
                -4.0, -1.0, -1.0, -1.0, -1.0, 1.0, 0.0, 0.0, 0.0,
            ])
            .unwrap(),
            depth: 3,
            width: 16,
        });

        for _ in 0..10 {
            let base = bot.pick(&game).unwrap();
            for _ in 0..20 {
                assert_eq!(bot.pick(&game).unwrap(), base);
            }

            if base.use_hold {
                game.swap_hold();
            }
            game.advance(base.placement, base.spin);
        }
    }
}
