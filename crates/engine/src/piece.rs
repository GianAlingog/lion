use {crate::board::Board, core::panic};

#[repr(u8)]
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, PartialOrd, Ord)]
pub enum Piece {
    I,
    O,
    T,
    S,
    Z,
    J,
    L,
}

#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Rot {
    N,
    E,
    S,
    W,
} // spawn, cw, 180, ccw

impl Rot {
    /// # Panics
    ///
    /// This call should always be within bounds [0, 4).
    #[must_use]
    pub fn from_index(index: usize) -> Self {
        assert!((0..4_usize).contains(&index));
        match index {
            0 => Rot::N,
            1 => Rot::E,
            2 => Rot::S,
            3 => Rot::W,
            _ => panic!("Failed to find rotation from_index"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Placement {
    pub piece: Piece,
    pub rot: Rot,

    // (x, y) represent the bottom-left corner of the bounding box
    pub x: i8,
    pub y: i8,
}

impl Piece {
    const CELLS_TABLE_UNSORTED: [[[(i8, i8); 4]; 4]; 7] = [
        // N, E, S, W order
        [
            // I piece
            [(0, 2), (1, 2), (2, 2), (3, 2)],
            [(2, 0), (2, 1), (2, 2), (2, 3)],
            [(0, 1), (1, 1), (2, 1), (3, 1)],
            [(1, 0), (1, 1), (1, 2), (1, 3)],
        ],
        [
            // O piece
            [(0, 0), (0, 1), (1, 0), (1, 1)],
            [(0, 0), (0, 1), (1, 0), (1, 1)],
            [(0, 0), (0, 1), (1, 0), (1, 1)],
            [(0, 0), (0, 1), (1, 0), (1, 1)],
        ],
        [
            // T piece
            [(1, 1), (0, 1), (1, 2), (2, 1)],
            [(1, 0), (1, 1), (1, 2), (2, 1)],
            [(1, 0), (0, 1), (1, 1), (2, 1)],
            [(1, 0), (0, 1), (1, 2), (1, 1)],
        ],
        [
            // S piece
            [(0, 1), (1, 1), (1, 2), (2, 2)],
            [(1, 2), (1, 1), (2, 1), (2, 0)],
            [(0, 0), (1, 0), (1, 1), (2, 1)],
            [(0, 2), (0, 1), (1, 1), (1, 0)],
        ],
        [
            // Z piece
            [(0, 2), (1, 2), (1, 1), (2, 1)],
            [(1, 0), (1, 1), (2, 1), (2, 2)],
            [(0, 1), (1, 1), (1, 0), (2, 0)],
            [(0, 0), (0, 1), (1, 1), (1, 2)],
        ],
        [
            // J piece
            [(0, 2), (0, 1), (1, 1), (2, 1)],
            [(1, 0), (1, 1), (1, 2), (2, 2)],
            [(0, 1), (1, 1), (2, 1), (2, 0)],
            [(0, 0), (1, 0), (1, 1), (1, 2)],
        ],
        [
            // L piece
            [(0, 1), (1, 1), (2, 1), (2, 2)],
            [(1, 2), (1, 1), (1, 0), (2, 0)],
            [(0, 0), (0, 1), (1, 1), (2, 1)],
            [(0, 2), (1, 2), (1, 1), (1, 0)],
        ],
    ];

    const fn cells_cmp(a: (i8, i8), b: (i8, i8)) -> bool {
        a.0 < b.0 || (a.0 == b.0 && a.1 < b.1)
    }

    const fn cells_sort(mut c: [(i8, i8); 4]) -> [(i8, i8); 4] {
        let mut i = 1;
        while i < 4 {
            let mut j = i;
            while j > 0 && Self::cells_cmp(c[j], c[j - 1]) {
                let tmp = c[j];
                c[j] = c[j - 1];
                c[j - 1] = tmp;
                j -= 1;
            }
            i += 1;
        }
        c
    }

    const fn table_sort(mut t: [[[(i8, i8); 4]; 4]; 7]) -> [[[(i8, i8); 4]; 4]; 7] {
        let mut p = 0;
        while p < 7 {
            let mut d = 0;
            while d < 4 {
                t[p][d] = Self::cells_sort(t[p][d]);
                d += 1;
            }
            p += 1;
        }
        t
    }

    const CELLS_TABLE: [[[(i8, i8); 4]; 4]; 7] = Self::table_sort(Self::CELLS_TABLE_UNSORTED);

    // produce a (dx, dy) given the (x, y)
    #[must_use]
    pub const fn cells(self, rot: Rot) -> [(i8, i8); 4] {
        Self::CELLS_TABLE[self as usize][rot as usize]
    }

    // WARN: Offsets and piece widths are hardcoded!
    // p.x = (remove piece) / 2
    // p.y = (top - 1) - dist to bottom cell
    #[must_use]
    pub const fn spawn(&self) -> Placement {
        let (x, y) = match *self {
            Piece::I => ((Board::WIDTH_I8 - 4) / 2, Board::VIEW_HEIGHT_I8 - 3),
            Piece::O => ((Board::WIDTH_I8 - 2) / 2, Board::VIEW_HEIGHT_I8 - 1),
            _ => ((Board::WIDTH_I8 - 3) / 2, Board::VIEW_HEIGHT_I8 - 2),
        };

        Placement {
            piece: *self,
            rot: Rot::N,
            x,
            y,
        }
    }
}

impl Placement {
    // TODO: Sort the cells table and remove this costly sort
    #[must_use]
    pub fn cells(&self) -> [(i8, i8); 4] {
        self.piece
            .cells(self.rot)
            .map(|(dx, dy)| (self.x + dx, self.y + dy))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_pieces_and_rotations() {
        const PIECES: [Piece; 7] = [
            Piece::I,
            Piece::O,
            Piece::T,
            Piece::S,
            Piece::Z,
            Piece::J,
            Piece::L,
        ];

        for p in PIECES {
            let mut placement = Placement {
                piece: p,
                rot: Rot::N,
                x: 3,
                y: 3,
            };

            println!("{placement:?}");
            println!("{:?}", placement.cells());
            placement.rot = Rot::E;
            println!("{placement:?}");
            println!("{:?}", placement.cells());
            placement.rot = Rot::S;
            println!("{placement:?}");
            println!("{:?}", placement.cells());
            placement.rot = Rot::W;
            println!("{placement:?}");
            println!("{:?}", placement.cells());
            placement.rot = Rot::N;
            println!("{placement:?}");
            println!("{:?}", placement.cells());
        }
    }
}
