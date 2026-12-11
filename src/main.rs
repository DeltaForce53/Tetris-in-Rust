mod game;
mod ui;

use std::{
    env, fs, io,
    path::PathBuf,
    time::{Duration, Instant},
};

use ratatui::{
    crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers},
    DefaultTerminal,
};

use game::{Game, State};

const FRAME: Duration = Duration::from_millis(16);
/// Borne le pas de temps pour éviter un saut après une suspension du processus.
const MAX_STEP: Duration = Duration::from_millis(100);

fn main() -> io::Result<()> {
    let mut terminal = ratatui::init();
    let result = run(&mut terminal);
    ratatui::restore();
    result
}

fn run(terminal: &mut DefaultTerminal) -> io::Result<()> {
    let mut saved_best = load_best();
    let mut game = Game::new(saved_best);
    let mut last = Instant::now();

    loop {
        terminal.draw(|f| ui::draw(f, &game))?;

        if event::poll(FRAME)? {
            loop {
                if let Event::Key(key) = event::read()? {
                    if key.kind != KeyEventKind::Release && handle_key(&mut game, key.code, key.modifiers) {
                        save_best(game.best.max(game.score), saved_best);
                        return Ok(());
                    }
                }
                if !event::poll(Duration::ZERO)? {
                    break;
                }
            }
        }

        let now = Instant::now();
        game.update((now - last).min(MAX_STEP));
        last = now;

        if game.state == State::GameOver && game.best > saved_best {
            save_best(game.best, saved_best);
            saved_best = game.best;
        }
    }
}

/// Applique une touche ; renvoie `true` s'il faut quitter.
fn handle_key(game: &mut Game, code: KeyCode, modifiers: KeyModifiers) -> bool {
    let code = match code {
        KeyCode::Char(c) => KeyCode::Char(c.to_ascii_lowercase()),
        other => other,
    };
    match code {
        KeyCode::Char('c') if modifiers.contains(KeyModifiers::CONTROL) => return true,
        KeyCode::Char('q') | KeyCode::Esc => return true,
        KeyCode::Char('p') => game.toggle_pause(),
        KeyCode::Char('r') if game.state == State::GameOver => game.restart(),
        KeyCode::Left | KeyCode::Char('h') => game.move_horizontal(-1),
        KeyCode::Right | KeyCode::Char('l') => game.move_horizontal(1),
        KeyCode::Down | KeyCode::Char('j') => game.soft_drop(),
        KeyCode::Up | KeyCode::Char('x') | KeyCode::Char('k') => game.rotate(true),
        KeyCode::Char('z') | KeyCode::Char('w') => game.rotate(false),
        KeyCode::Char(' ') => game.hard_drop(),
        KeyCode::Char('c') => game.hold(),
        _ => {}
    }
    false
}

fn best_path() -> Option<PathBuf> {
    let base = env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))?;
    Some(base.join("tetris-rs").join("record"))
}

fn load_best() -> u32 {
    best_path()
        .and_then(|p| fs::read_to_string(p).ok())
        .and_then(|s| s.trim().parse().ok())
        .unwrap_or(0)
}

/// Enregistre le record s'il dépasse celui déjà sur disque (échec silencieux).
fn save_best(best: u32, saved: u32) {
    if best <= saved {
        return;
    }
    if let Some(path) = best_path() {
        if let Some(dir) = path.parent() {
            let _ = fs::create_dir_all(dir);
        }
        let _ = fs::write(path, best.to_string());
    }
}
