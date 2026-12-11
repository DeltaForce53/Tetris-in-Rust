//! Logique du jeu : plateau, pièces (SRS), sac de 7, score, gravité, verrouillage.

use std::collections::VecDeque;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const W: usize = 10;
/// Hauteur totale, dont `HIDDEN` rangées invisibles au-dessus du plateau.
pub const H: usize = 22;
pub const HIDDEN: usize = 2;

const LOCK_DELAY: f32 = 0.5;
const MAX_LOCK_RESETS: u32 = 15;
const CLEAR_ANIM: f32 = 0.28;
const MESSAGE_TIME: f32 = 1.6;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    I,
    J,
    L,
    O,
    S,
    T,
    Z,
}

impl Kind {
    pub const ALL: [Kind; 7] = [
        Kind::I,
        Kind::J,
        Kind::L,
        Kind::O,
        Kind::S,
        Kind::T,
        Kind::Z,
    ];

    /// Cellules en orientation initiale (x vers la droite, y vers le bas).
    fn base(self) -> [(i32, i32); 4] {
        match self {
            Kind::I => [(0, 1), (1, 1), (2, 1), (3, 1)],
            Kind::J => [(0, 0), (0, 1), (1, 1), (2, 1)],
            Kind::L => [(2, 0), (0, 1), (1, 1), (2, 1)],
            Kind::O => [(1, 0), (2, 0), (1, 1), (2, 1)],
            Kind::S => [(1, 0), (2, 0), (0, 1), (1, 1)],
            Kind::T => [(1, 0), (0, 1), (1, 1), (2, 1)],
            Kind::Z => [(0, 0), (1, 0), (1, 1), (2, 1)],
        }
    }

    /// Cellules pour une orientation donnée (0, 1 = droite, 2, 3 = gauche).
    pub fn cells(self, rot: u8) -> [(i32, i32); 4] {
        let mut c = self.base();
        if self == Kind::O {
            return c;
        }
        let n = if self == Kind::I { 3 } else { 2 };
        for _ in 0..rot % 4 {
            for p in &mut c {
                *p = (n - p.1, p.0);
            }
        }
        c
    }
}

// Tables de « wall kicks » SRS, indexées par l'orientation de départ.
// Convention d'origine : y vers le haut (inversé à l'application).
const KICKS_CW: [[(i32, i32); 5]; 4] = [
    [(0, 0), (-1, 0), (-1, 1), (0, -2), (-1, -2)],
    [(0, 0), (1, 0), (1, -1), (0, 2), (1, 2)],
    [(0, 0), (1, 0), (1, 1), (0, -2), (1, -2)],
    [(0, 0), (-1, 0), (-1, -1), (0, 2), (-1, 2)],
];
const KICKS_CCW: [[(i32, i32); 5]; 4] = [
    [(0, 0), (1, 0), (1, 1), (0, -2), (1, -2)],
    [(0, 0), (1, 0), (1, -1), (0, 2), (1, 2)],
    [(0, 0), (-1, 0), (-1, 1), (0, -2), (-1, -2)],
    [(0, 0), (-1, 0), (-1, -1), (0, 2), (-1, 2)],
];
const KICKS_I_CW: [[(i32, i32); 5]; 4] = [
    [(0, 0), (-2, 0), (1, 0), (-2, -1), (1, 2)],
    [(0, 0), (-1, 0), (2, 0), (-1, 2), (2, -1)],
    [(0, 0), (2, 0), (-1, 0), (2, 1), (-1, -2)],
    [(0, 0), (1, 0), (-2, 0), (1, -2), (-2, 1)],
];
const KICKS_I_CCW: [[(i32, i32); 5]; 4] = [
    [(0, 0), (-1, 0), (2, 0), (-1, 2), (2, -1)],
    [(0, 0), (2, 0), (-1, 0), (2, 1), (-1, -2)],
    [(0, 0), (1, 0), (-2, 0), (1, -2), (-2, 1)],
    [(0, 0), (-2, 0), (1, 0), (-2, -1), (1, 2)],
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Piece {
    pub kind: Kind,
    pub rot: u8,
    pub x: i32,
    pub y: i32,
}

impl Piece {
    fn spawn(kind: Kind) -> Self {
        Piece { kind, rot: 0, x: 3, y: 0 }
    }

    /// Positions absolues des 4 cellules sur le plateau.
    pub fn cells(&self) -> [(i32, i32); 4] {
        let mut c = self.kind.cells(self.rot);
        for p in &mut c {
            *p = (p.0 + self.x, p.1 + self.y);
        }
        c
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum State {
    Playing,
    Paused,
    GameOver,
}

/// Générateur xorshift64* : suffisant pour mélanger un sac de 7 pièces.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
}

pub type Board = [[Option<Kind>; W]; H];

pub struct Game {
    pub board: Board,
    pub current: Piece,
    pub hold: Option<Kind>,
    pub can_hold: bool,
    pub queue: VecDeque<Kind>,
    pub score: u32,
    pub best: u32,
    pub level: u32,
    pub lines: u32,
    pub state: State,
    /// Rangées en cours d'effacement et temps d'animation restant.
    pub clearing: Option<(Vec<usize>, f32)>,
    /// Message éphémère (« TETRIS ! », combo…) et temps d'affichage restant.
    pub message: Option<(String, f32)>,
    combo: i32,
    back_to_back: bool,
    gravity_acc: f32,
    lock_timer: f32,
    lock_resets: u32,
    rng: Rng,
}

impl Game {
    pub fn new(best: u32) -> Self {
        let seed = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0x9E37_79B9_7F4A_7C15);
        Self::with_seed(best, seed)
    }

    pub fn with_seed(best: u32, seed: u64) -> Self {
        let mut g = Game {
            board: [[None; W]; H],
            current: Piece::spawn(Kind::I),
            hold: None,
            can_hold: true,
            queue: VecDeque::new(),
            score: 0,
            best,
            level: 1,
            lines: 0,
            state: State::Playing,
            clearing: None,
            message: None,
            combo: -1,
            back_to_back: false,
            gravity_acc: 0.0,
            lock_timer: 0.0,
            lock_resets: 0,
            rng: Rng(seed | 1),
        };
        g.spawn_next();
        g
    }

    pub fn restart(&mut self) {
        let seed = self.rng.next();
        *self = Game::with_seed(self.best, seed);
    }

    pub fn toggle_pause(&mut self) {
        self.state = match self.state {
            State::Playing => State::Paused,
            State::Paused => State::Playing,
            State::GameOver => State::GameOver,
        };
    }

    fn refill_queue(&mut self) {
        while self.queue.len() < 7 {
            let mut bag = Kind::ALL;
            for i in (1..bag.len()).rev() {
                let j = (self.rng.next() % (i as u64 + 1)) as usize;
                bag.swap(i, j);
            }
            self.queue.extend(bag);
        }
    }

    fn spawn_next(&mut self) {
        self.refill_queue();
        let kind = self.queue.pop_front().expect("file non vide");
        self.refill_queue();
        self.spawn(kind);
        self.can_hold = true;
    }

    fn spawn(&mut self, kind: Kind) {
        self.current = Piece::spawn(kind);
        self.gravity_acc = 0.0;
        self.lock_timer = 0.0;
        self.lock_resets = 0;
        if !self.fits(&self.current) {
            self.game_over();
            return;
        }
        // La pièce apparaît dans la zone cachée puis entre aussitôt d'un cran.
        self.shift(0, 1);
    }

    fn game_over(&mut self) {
        self.state = State::GameOver;
        self.best = self.best.max(self.score);
    }

    pub fn fits(&self, p: &Piece) -> bool {
        p.cells().iter().all(|&(x, y)| {
            x >= 0
                && (x as usize) < W
                && y >= 0
                && (y as usize) < H
                && self.board[y as usize][x as usize].is_none()
        })
    }

    fn active(&self) -> bool {
        self.state == State::Playing && self.clearing.is_none()
    }

    fn grounded(&self) -> bool {
        let mut p = self.current;
        p.y += 1;
        !self.fits(&p)
    }

    fn shift(&mut self, dx: i32, dy: i32) -> bool {
        let mut p = self.current;
        p.x += dx;
        p.y += dy;
        if self.fits(&p) {
            self.current = p;
            true
        } else {
            false
        }
    }

    /// Un mouvement réussi au sol repousse le verrouillage (nombre limité).
    fn on_successful_move(&mut self) {
        if self.lock_resets < MAX_LOCK_RESETS {
            self.lock_timer = 0.0;
            self.lock_resets += 1;
        }
    }

    pub fn move_horizontal(&mut self, dx: i32) {
        if self.active() && self.shift(dx, 0) {
            self.on_successful_move();
        }
    }

    pub fn rotate(&mut self, clockwise: bool) {
        if !self.active() || self.current.kind == Kind::O {
            return;
        }
        let from = self.current.rot as usize;
        let to = if clockwise { (from + 1) % 4 } else { (from + 3) % 4 };
        let kicks = match (self.current.kind, clockwise) {
            (Kind::I, true) => &KICKS_I_CW[from],
            (Kind::I, false) => &KICKS_I_CCW[from],
            (_, true) => &KICKS_CW[from],
            (_, false) => &KICKS_CCW[from],
        };
        for &(dx, dy) in kicks {
            let p = Piece {
                rot: to as u8,
                x: self.current.x + dx,
                y: self.current.y - dy,
                ..self.current
            };
            if self.fits(&p) {
                self.current = p;
                self.on_successful_move();
                return;
            }
        }
    }

    pub fn soft_drop(&mut self) {
        if self.active() && self.shift(0, 1) {
            self.score += 1;
            self.gravity_acc = 0.0;
            self.lock_timer = 0.0;
        }
    }

    pub fn hard_drop(&mut self) {
        if !self.active() {
            return;
        }
        let mut dropped = 0;
        while self.shift(0, 1) {
            dropped += 1;
        }
        self.score += 2 * dropped;
        self.lock();
    }

    pub fn hold(&mut self) {
        if !self.active() || !self.can_hold {
            return;
        }
        let kind = self.current.kind;
        match self.hold.replace(kind) {
            Some(held) => self.spawn(held),
            None => self.spawn_next(),
        }
        self.can_hold = false;
    }

    /// Rangée où la pièce courante atterrirait (pièce fantôme).
    pub fn ghost(&self) -> Piece {
        let mut p = self.current;
        loop {
            let mut next = p;
            next.y += 1;
            if !self.fits(&next) {
                return p;
            }
            p = next;
        }
    }

    /// Durée d'une rangée de chute au niveau courant (formule « guideline »).
    fn gravity_interval(&self) -> f32 {
        let l = (self.level.min(20) - 1) as f32;
        (0.8 - l * 0.007).powf(l).max(0.001)
    }

    pub fn update(&mut self, dt: Duration) {
        let dt = dt.as_secs_f32();
        if self.state != State::Playing {
            return;
        }
        if let Some((_, t)) = &mut self.message {
            *t -= dt;
            if *t <= 0.0 {
                self.message = None;
            }
        }
        if let Some((_, t)) = &mut self.clearing {
            *t -= dt;
            if *t <= 0.0 {
                self.finish_clear();
            }
            return;
        }
        if self.grounded() {
            self.gravity_acc = 0.0;
            self.lock_timer += dt;
            if self.lock_timer >= LOCK_DELAY {
                self.lock();
            }
            return;
        }
        self.gravity_acc += dt;
        let interval = self.gravity_interval();
        while self.gravity_acc >= interval {
            self.gravity_acc -= interval;
            if !self.shift(0, 1) {
                break;
            }
            self.lock_timer = 0.0;
            if self.grounded() {
                self.gravity_acc = 0.0;
                break;
            }
        }
    }

    fn lock(&mut self) {
        let cells = self.current.cells();
        for &(x, y) in &cells {
            self.board[y as usize][x as usize] = Some(self.current.kind);
        }
        // Pièce verrouillée entièrement hors du plateau visible : partie perdue.
        if cells.iter().all(|&(_, y)| (y as usize) < HIDDEN) {
            self.game_over();
            return;
        }
        let full: Vec<usize> = (0..H)
            .filter(|&y| self.board[y].iter().all(Option::is_some))
            .collect();
        if full.is_empty() {
            self.combo = -1;
            self.spawn_next();
            return;
        }
        self.apply_score(full.len());
        self.clearing = Some((full, CLEAR_ANIM));
    }

    fn apply_score(&mut self, n: usize) {
        let mut points = [0, 100, 300, 500, 800][n.min(4)] * self.level;
        let mut label = match n {
            1 => "SIMPLE",
            2 => "DOUBLE",
            3 => "TRIPLE",
            _ => "TETRIS !",
        }
        .to_string();
        if n >= 4 {
            if self.back_to_back {
                points = points * 3 / 2;
                label = "TETRIS ×1.5 !".to_string();
            }
            self.back_to_back = true;
        } else {
            self.back_to_back = false;
        }
        self.combo += 1;
        if self.combo > 0 {
            points += 50 * self.combo as u32 * self.level;
            if n < 4 {
                label = format!("COMBO ×{}", self.combo + 1);
            }
        }
        self.score += points;
        self.lines += n as u32;
        self.level = self.lines / 10 + 1;
        self.message = Some((label, MESSAGE_TIME));
    }

    fn finish_clear(&mut self) {
        let Some((rows, _)) = self.clearing.take() else {
            return;
        };
        let mut board: Board = [[None; W]; H];
        let mut dst = H;
        for y in (0..H).rev() {
            if !rows.contains(&y) {
                dst -= 1;
                board[dst] = self.board[y];
            }
        }
        self.board = board;
        self.spawn_next();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LONG: Duration = Duration::from_secs(1);

    fn game() -> Game {
        Game::with_seed(0, 42)
    }

    fn filled(g: &Game) -> usize {
        g.board.iter().flatten().filter(|c| c.is_some()).count()
    }

    #[test]
    fn every_orientation_has_four_distinct_cells_in_its_box() {
        for kind in Kind::ALL {
            for rot in 0..4 {
                let cells = kind.cells(rot);
                for (i, a) in cells.iter().enumerate() {
                    assert!((0..4).contains(&a.0) && (0..4).contains(&a.1));
                    assert!(cells[i + 1..].iter().all(|b| a != b), "{kind:?} rot {rot}");
                }
            }
        }
    }

    #[test]
    fn four_rotations_return_to_start() {
        for kind in Kind::ALL {
            let mut a = kind.cells(0);
            let mut b = kind.cells(4);
            a.sort();
            b.sort();
            assert_eq!(a, b);
        }
        let mut g = game();
        g.current = Piece { kind: Kind::T, rot: 0, x: 3, y: 8 };
        let start = g.current;
        for _ in 0..4 {
            g.rotate(true);
        }
        assert_eq!(g.current, start);
        g.rotate(true);
        g.rotate(false);
        assert_eq!(g.current, start);
    }

    #[test]
    fn bag_contains_each_piece_once_per_seven() {
        let mut g = game();
        let mut seen = vec![g.current.kind];
        for _ in 0..6 {
            g.spawn_next();
            seen.push(g.current.kind);
        }
        for kind in Kind::ALL {
            assert_eq!(seen.iter().filter(|&&k| k == kind).count(), 1, "{kind:?}");
        }
    }

    #[test]
    fn walls_block_horizontal_moves() {
        let mut g = game();
        for _ in 0..20 {
            g.move_horizontal(-1);
        }
        assert!(g.current.cells().iter().any(|&(x, _)| x == 0));
        for _ in 0..20 {
            g.move_horizontal(1);
        }
        assert!(g.current.cells().iter().any(|&(x, _)| x == W as i32 - 1));
        assert!(g.fits(&g.current));
    }

    #[test]
    fn rotation_kicks_off_the_wall() {
        let mut g = game();
        // I vertical collé au mur gauche : la rotation doit réussir par kick.
        g.current = Piece { kind: Kind::I, rot: 1, x: -2, y: 8 };
        assert!(g.fits(&g.current));
        g.rotate(true);
        assert_eq!(g.current.rot, 2);
        assert!(g.fits(&g.current));
    }

    #[test]
    fn hard_drop_locks_at_the_bottom() {
        let mut g = game();
        let ghost = g.ghost();
        g.hard_drop();
        assert_eq!(filled(&g), 4);
        for (x, y) in ghost.cells() {
            assert!(g.board[y as usize][x as usize].is_some());
        }
        assert!(ghost.cells().iter().any(|&(_, y)| y as usize == H - 1));
        assert!(g.score > 0);
    }

    #[test]
    fn gravity_then_lock_delay_locks_the_piece() {
        let mut g = game();
        for _ in 0..40 {
            g.update(LONG);
        }
        assert!(filled(&g) >= 4);
    }

    #[test]
    fn full_line_is_cleared_and_scored() {
        let mut g = game();
        // Rangée du bas pleine sauf les colonnes 3 à 6, plus un bloc témoin au-dessus.
        for x in (0..3).chain(7..W) {
            g.board[H - 1][x] = Some(Kind::Z);
        }
        g.board[H - 2][0] = Some(Kind::J);
        g.current = Piece { kind: Kind::I, rot: 0, x: 3, y: 5 };
        g.hard_drop();
        assert!(g.clearing.is_some());
        g.update(LONG);
        assert!(g.clearing.is_none());
        assert_eq!(g.lines, 1);
        assert_eq!(g.score, 100 + 2 * 15);
        // Le bloc témoin est descendu d'une rangée, le reste est vide.
        assert_eq!(g.board[H - 1][0], Some(Kind::J));
        assert_eq!(filled(&g), 1);
    }

    #[test]
    fn tetris_scores_800_and_back_to_back_bonus() {
        let mut g = game();
        for round in 0..2 {
            for y in H - 4..H {
                for x in 1..W {
                    g.board[y][x] = Some(Kind::O);
                }
            }
            let before = g.score;
            g.current = Piece { kind: Kind::I, rot: 1, x: -2, y: 17 };
            assert!(g.fits(&g.current));
            g.hard_drop();
            g.update(LONG);
            let drop_points = 2;
            let gained = g.score - before - drop_points;
            if round == 0 {
                assert_eq!(gained, 800);
            } else {
                // Enchaînement : ×1.5, plus 50 de combo.
                assert_eq!(gained, 1200 + 50);
            }
            assert_eq!(filled(&g), 0);
        }
        assert_eq!(g.lines, 8);
    }

    #[test]
    fn hold_swaps_once_per_piece() {
        let mut g = game();
        let first = g.current.kind;
        let second = g.queue[0];
        g.hold();
        assert_eq!(g.hold, Some(first));
        assert_eq!(g.current.kind, second);
        g.hold();
        assert_eq!(g.current.kind, second, "une seule réserve par pièce");
        g.hard_drop();
        let third = g.current.kind;
        g.hold();
        assert_eq!(g.current.kind, first);
        assert_eq!(g.hold, Some(third));
    }

    #[test]
    fn level_increases_every_ten_lines() {
        let mut g = game();
        g.lines = 9;
        g.apply_score(1);
        assert_eq!(g.level, 2);
        assert!(g.gravity_interval() < 0.8);
    }

    #[test]
    fn stacking_to_the_top_ends_the_game() {
        let mut g = Game::with_seed(123, 7);
        for _ in 0..200 {
            g.hard_drop();
            g.update(LONG);
            if g.state == State::GameOver {
                break;
            }
        }
        assert_eq!(g.state, State::GameOver);
        assert!(g.best >= 123);
        let score = g.score;
        g.hard_drop();
        assert_eq!(g.score, score, "plus aucune action après la fin");
        g.restart();
        assert_eq!(g.state, State::Playing);
        assert_eq!(filled(&g), 0);
    }

    #[test]
    fn pause_freezes_the_game() {
        let mut g = game();
        g.toggle_pause();
        let before = g.current;
        g.update(LONG);
        g.move_horizontal(1);
        g.hard_drop();
        assert_eq!(g.current, before);
        g.toggle_pause();
        g.move_horizontal(1);
        assert_ne!(g.current, before);
    }
}
