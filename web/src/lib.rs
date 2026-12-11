//! Pont WebAssembly : expose la logique de `src/game.rs` au navigateur.
//!
//! Aucune dépendance : le JavaScript appelle les fonctions exportées et lit
//! l'état du jeu dans un tampon de `u32` dont l'adresse est donnée par `snapshot`.

#[allow(dead_code)]
#[path = "../../src/game.rs"]
mod game;

use std::cell::RefCell;
use std::time::Duration;

use game::{Game, Kind, State, H, W};

/// Nombre de pièces suivantes exposées.
const NEXT: usize = 5;
const MSG_MAX: usize = 24;

// Disposition du tampon (indices en u32) — à garder en phase avec app.js.
const I_STATE: usize = 0;
const I_SCORE: usize = 1;
const I_BEST: usize = 2;
const I_LEVEL: usize = 3;
const I_LINES: usize = 4;
const I_HOLD: usize = 5;
const I_CAN_HOLD: usize = 6;
const I_NEXT: usize = 7;
const I_CURRENT: usize = I_NEXT + NEXT; // 12
const I_CELLS: usize = I_CURRENT + 1; // 13 : 4 × (x, y)
const I_GHOST: usize = I_CELLS + 8; // 21 : 4 × (x, y)
const I_CLEAR_MS: usize = I_GHOST + 8; // 29
const I_CLEAR_ROWS: usize = I_CLEAR_MS + 1; // 30 : masque de bits des rangées
const I_MSG_LEN: usize = I_CLEAR_ROWS + 1; // 31
const I_BOARD: usize = I_MSG_LEN + 1; // 32 : W × H cases
const I_MSG: usize = I_BOARD + W * H; // 252
const SNAP_LEN: usize = I_MSG + MSG_MAX;

thread_local! {
    static GAME: RefCell<Option<Game>> = const { RefCell::new(None) };
    static SNAP: RefCell<[u32; SNAP_LEN]> = const { RefCell::new([0; SNAP_LEN]) };
}

fn with_game(f: impl FnOnce(&mut Game)) {
    GAME.with(|g| {
        if let Some(game) = g.borrow_mut().as_mut() {
            f(game);
        }
    });
}

/// 0 = vide, 1..=7 = type de pièce.
fn code(kind: Kind) -> u32 {
    kind as u32 + 1
}

#[no_mangle]
pub extern "C" fn init(seed_lo: u32, seed_hi: u32, best: u32) {
    let seed = (seed_hi as u64) << 32 | seed_lo as u64;
    GAME.with(|g| *g.borrow_mut() = Some(Game::with_seed(best, seed)));
}

#[no_mangle]
pub extern "C" fn update(dt_ms: f32) {
    let dt = Duration::from_secs_f32(dt_ms.clamp(0.0, 1000.0) / 1000.0);
    with_game(|g| g.update(dt));
}

/// 0 gauche, 1 droite, 2 descente, 3 chute, 4 rotation horaire,
/// 5 rotation anti-horaire, 6 réserve, 7 pause, 8 nouvelle partie.
#[no_mangle]
pub extern "C" fn input(action: u32) {
    with_game(|g| match action {
        0 => g.move_horizontal(-1),
        1 => g.move_horizontal(1),
        2 => g.soft_drop(),
        3 => g.hard_drop(),
        4 => g.rotate(true),
        5 => g.rotate(false),
        6 => g.hold(),
        7 => g.toggle_pause(),
        8 => g.restart(),
        _ => {}
    });
}

/// Forme initiale d'une pièce (code 1..=7) : 4 cases de 4 bits, `x | y << 2`.
#[no_mangle]
pub extern "C" fn shape(code: u32) -> u32 {
    let Some(&kind) = Kind::ALL.get(code.wrapping_sub(1) as usize) else {
        return 0;
    };
    kind.cells(0)
        .iter()
        .enumerate()
        .fold(0, |acc, (i, &(x, y))| acc | ((x | y << 2) as u32) << (4 * i))
}

#[no_mangle]
pub extern "C" fn snapshot_len() -> u32 {
    SNAP_LEN as u32
}

/// Écrit l'état courant dans le tampon et renvoie son adresse.
#[no_mangle]
pub extern "C" fn snapshot() -> *const u32 {
    SNAP.with(|s| {
        let mut s = s.borrow_mut();
        s.fill(0);
        GAME.with(|g| {
            if let Some(g) = g.borrow().as_ref() {
                fill(&mut s[..], g);
            }
        });
        s.as_ptr()
    })
}

fn fill(s: &mut [u32], g: &Game) {
    s[I_STATE] = match g.state {
        State::Playing => 0,
        State::Paused => 1,
        State::GameOver => 2,
    };
    s[I_SCORE] = g.score;
    s[I_BEST] = g.best.max(g.score);
    s[I_LEVEL] = g.level;
    s[I_LINES] = g.lines;
    s[I_HOLD] = g.hold.map_or(0, code);
    s[I_CAN_HOLD] = g.can_hold as u32;
    for (i, &kind) in g.queue.iter().take(NEXT).enumerate() {
        s[I_NEXT + i] = code(kind);
    }

    // La pièce courante n'est visible ni pendant l'effacement ni après la fin.
    if g.state != State::GameOver && g.clearing.is_none() {
        s[I_CURRENT] = code(g.current.kind);
        let cells = g.current.cells();
        let ghost = g.ghost().cells();
        for i in 0..4 {
            s[I_CELLS + 2 * i] = cells[i].0 as u32;
            s[I_CELLS + 2 * i + 1] = cells[i].1 as u32;
            s[I_GHOST + 2 * i] = ghost[i].0 as u32;
            s[I_GHOST + 2 * i + 1] = ghost[i].1 as u32;
        }
    }

    if let Some((rows, t)) = &g.clearing {
        s[I_CLEAR_MS] = (t.max(0.0) * 1000.0) as u32;
        s[I_CLEAR_ROWS] = rows.iter().fold(0, |m, &y| m | 1 << y);
    }

    for y in 0..H {
        for x in 0..W {
            s[I_BOARD + y * W + x] = g.board[y][x].map_or(0, code);
        }
    }

    if let Some((text, _)) = &g.message {
        let mut n = 0;
        for c in text.chars().take(MSG_MAX) {
            s[I_MSG + n] = c as u32;
            n += 1;
        }
        s[I_MSG_LEN] = n as u32;
    }
}
