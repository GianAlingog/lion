use std::hint::black_box;

use bot::{BotConfig, beam, dellacherie, greedy};
use criterion::{BenchmarkId, Criterion, Throughput, criterion_group, criterion_main};
use engine::{board::Board, game::Game, piece::Piece, rules::Ruleset};

const PIECES: [Piece; 7] = [
    Piece::I,
    Piece::O,
    Piece::T,
    Piece::S,
    Piece::Z,
    Piece::J,
    Piece::L,
];

const FIXTURES: [(&str, &str); 3] = [
    ("empty", ".........."),
    (
        "midgame",
        concat!(
            "..........\n",
            "...XX.....\n",
            "..XXXX....\n",
            ".XXXXXX...\n",
            "XXXXXXX.X.\n",
            "XXXXXXXX.X\n",
            "XXX.XXXXXX\n",
            "XX.XXXXXXX",
        ),
    ),
    (
        "overhang",
        concat!(
            "XXX.XXX.XX\n",
            "X.......XX\n",
            "X...X...XX\n",
            "X.XXX...XX\n",
            "XXXXX.X.XX\n",
            "XXXXX.XXXX",
        ),
    ),
];

fn game_from(ascii: &str, p: Piece) -> Game {
    let board = Board::from_ascii(ascii);
    let mut game = Game::new(0xDEAD_BEEF_u64, 5, Ruleset::default());
    game.board = board;
    game.queue.push_front(p);
    game
}

fn benchmark_bot(c: &mut Criterion, name: &str, cfg: &BotConfig, samples: usize) {
    let mut g = c.benchmark_group(format!("pick/{name}"));
    g.sample_size(samples);
    g.throughput(Throughput::Elements(PIECES.len() as u64));

    for (name, ascii) in FIXTURES {
        let mut bot = cfg.build();
        let games = PIECES
            .iter()
            .map(|&p| game_from(ascii, p))
            .collect::<Vec<_>>();

        g.bench_with_input(BenchmarkId::from_parameter(name), &games, |b, games| {
            b.iter(|| {
                for game in games {
                    black_box(bot.pick(black_box(game)));
                }
            });
        });
    }

    g.finish();
}

fn greedy(c: &mut Criterion) {
    let cfg = &BotConfig::Greedy(greedy::Config {
        weights: greedy::Weights {
            holes: -4.0,
            bumpiness: -1.0,
            aggregate_height: -0.5,
            lines: 0.0,
        },
    });
    benchmark_bot(c, "greedy", cfg, 100);
}

fn dellacherie(c: &mut Criterion) {
    let cfg = &BotConfig::Dellacherie(dellacherie::Config {
        weights: dellacherie::Weights {
            holes: -4.0,
            cumulative_wells: -1.0,
            row_transitions: -1.0,
            column_transitions: -1.0,
            landing_height: -1.0,
            eroded_cells: 1.0,
        },
    });
    benchmark_bot(c, "dellacherie", cfg, 100);
}

fn beam(c: &mut Criterion) {
    let cfg = &BotConfig::Beam(beam::Config {
        depth: 3,
        width: 8,
        weights: beam::Weights {
            holes: -4.0,
            cumulative_wells: -1.0,
            row_transitions: -1.0,
            column_transitions: -1.0,
            landing_height: -1.0,
            eroded_cells: 1.0,
            attack: 1.0,
            b2b: 1.0,
            danger: -2.0,
        },
    });
    benchmark_bot(c, "beam", cfg, 20);
}

criterion_group!(benches, greedy, dellacherie, beam);
criterion_main!(benches);
