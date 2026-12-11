//! Rendu terminal avec ratatui : plateau, réserve, file d'attente, scores.

use ratatui::{
    layout::{Alignment, Constraint, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, BorderType, Clear, Paragraph},
    Frame,
};

use crate::game::{Game, Kind, State, H, HIDDEN, W};

const BG: Color = Color::Rgb(13, 15, 22);
const BORDER: Color = Color::Rgb(52, 58, 77);
const DIM: Color = Color::Rgb(108, 116, 140);
const TEXT: Color = Color::Rgb(226, 230, 240);
const GRID: Color = Color::Rgb(34, 38, 52);
const ACCENT: Color = Color::Rgb(192, 132, 252);

const SIDE_W: u16 = 18;
const BOARD_W: u16 = W as u16 * 2 + 2;
const TOTAL_W: u16 = SIDE_W * 2 + BOARD_W;
const TOTAL_H: u16 = (H - HIDDEN) as u16 + 2;

fn rgb(kind: Kind) -> (u8, u8, u8) {
    match kind {
        Kind::I => (34, 211, 238),
        Kind::J => (79, 124, 255),
        Kind::L => (251, 146, 60),
        Kind::O => (250, 204, 21),
        Kind::S => (74, 222, 128),
        Kind::T => (192, 132, 252),
        Kind::Z => (248, 113, 113),
    }
}

fn shade(kind: Kind, factor: f32) -> Color {
    let (r, g, b) = rgb(kind);
    let s = |v: u8| (v as f32 * factor) as u8;
    Color::Rgb(s(r), s(g), s(b))
}

/// Bloc plein : couleur vive avec un liseré sombre en bas pour le relief.
fn block(kind: Kind, factor: f32) -> Span<'static> {
    Span::styled(
        "▁▁",
        Style::new()
            .fg(shade(kind, factor * 0.55))
            .bg(shade(kind, factor)),
    )
}

fn ghost(kind: Kind) -> Span<'static> {
    Span::styled("░░", Style::new().fg(shade(kind, 0.55)))
}

fn empty() -> Span<'static> {
    Span::styled(" ·", Style::new().fg(GRID))
}

fn panel(title: &str) -> Block<'_> {
    Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(Style::new().fg(BORDER))
        .title(Line::from(format!(" {title} ")).style(Style::new().fg(DIM)))
        .title_alignment(Alignment::Center)
}

/// Aperçu d'une pièce sur deux lignes, centré dans une largeur de 8 colonnes.
fn preview(kind: Kind, factor: f32) -> [Line<'static>; 2] {
    let cells = kind.cells(0);
    let narrow = !matches!(kind, Kind::I | Kind::O);
    let cols = if narrow { 3 } else { 4 };
    [0, 1].map(|y| {
        let mut spans = Vec::new();
        if narrow {
            spans.push(Span::raw(" "));
        }
        for x in 0..cols {
            if cells.contains(&(x, y)) {
                spans.push(block(kind, factor));
            } else {
                spans.push(Span::raw("  "));
            }
        }
        if narrow {
            spans.push(Span::raw(" "));
        }
        Line::from(spans)
    })
}

pub fn draw(f: &mut Frame, g: &Game) {
    let area = f.area();
    f.render_widget(Block::new().style(Style::new().bg(BG).fg(TEXT)), area);

    if area.width < TOTAL_W || area.height < TOTAL_H {
        let msg = format!(
            "Terminal trop petit : {}×{} (minimum {TOTAL_W}×{TOTAL_H})",
            area.width, area.height
        );
        f.render_widget(
            Paragraph::new(msg).style(Style::new().fg(DIM)).centered(),
            area,
        );
        return;
    }

    let root = Rect::new(
        area.x + (area.width - TOTAL_W) / 2,
        area.y + (area.height - TOTAL_H) / 2,
        TOTAL_W,
        TOTAL_H,
    );
    let [left, board, right] = Layout::horizontal([
        Constraint::Length(SIDE_W),
        Constraint::Length(BOARD_W),
        Constraint::Length(SIDE_W),
    ])
    .areas(root);
    let [hold, stats] = Layout::vertical([Constraint::Length(6), Constraint::Min(0)]).areas(left);
    let [next, help] = Layout::vertical([Constraint::Length(13), Constraint::Min(0)]).areas(right);

    draw_board(f, g, board);
    draw_hold(f, g, hold);
    draw_stats(f, g, stats);
    draw_next(f, g, next);
    draw_help(f, help);

    match g.state {
        State::Paused => overlay(f, board, "PAUSE", &["P pour reprendre"]),
        State::GameOver => overlay(
            f,
            board,
            "PARTIE TERMINÉE",
            &[&format!("Score {}", g.score), "", "R rejouer", "Q quitter"],
        ),
        State::Playing => {}
    }
}

fn draw_board(f: &mut Frame, g: &Game, area: Rect) {
    let title: Vec<Span> = [
        ('T', Kind::Z),
        ('E', Kind::L),
        ('T', Kind::O),
        ('R', Kind::S),
        ('I', Kind::I),
        ('S', Kind::T),
    ]
    .iter()
    .map(|&(c, k)| {
        Span::styled(
            format!(" {c}"),
            Style::new().fg(shade(k, 1.0)).add_modifier(Modifier::BOLD),
        )
    })
    .chain([Span::raw(" ")])
    .collect();
    let frame = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(Style::new().fg(BORDER))
        .title(Line::from(title))
        .title_alignment(Alignment::Center);

    let playing = g.state == State::Playing;
    let (current, shadow) = if playing && g.clearing.is_none() {
        (g.current.cells(), g.ghost().cells())
    } else if g.state == State::Paused {
        (g.current.cells(), g.current.cells())
    } else {
        ([(-1, -1); 4], [(-1, -1); 4])
    };
    let flash = g.clearing.as_ref().map(|(rows, t)| {
        // Alterne clair/sombre pendant l'animation d'effacement.
        (rows, ((t * 14.0) as i32) % 2 == 0)
    });

    let lines: Vec<Line> = (HIDDEN..H)
        .map(|y| {
            if let Some((rows, bright)) = &flash {
                if rows.contains(&y) {
                    let bg = if *bright { TEXT } else { DIM };
                    return Line::from(Span::styled(
                        "  ".repeat(W),
                        Style::new().bg(bg),
                    ));
                }
            }
            let spans: Vec<Span> = (0..W)
                .map(|x| {
                    let pos = (x as i32, y as i32);
                    if let Some(kind) = g.board[y][x] {
                        block(kind, if g.state == State::GameOver { 0.45 } else { 1.0 })
                    } else if current.contains(&pos) {
                        block(g.current.kind, 1.0)
                    } else if shadow.contains(&pos) {
                        ghost(g.current.kind)
                    } else {
                        empty()
                    }
                })
                .collect();
            Line::from(spans)
        })
        .collect();
    f.render_widget(Paragraph::new(lines).block(frame), area);
}

fn draw_hold(f: &mut Frame, g: &Game, area: Rect) {
    let mut lines = vec![Line::raw("")];
    if let Some(kind) = g.hold {
        lines.extend(preview(kind, if g.can_hold { 1.0 } else { 0.4 }));
    }
    f.render_widget(Paragraph::new(lines).centered().block(panel("RÉSERVE")), area);
}

fn draw_next(f: &mut Frame, g: &Game, area: Rect) {
    let mut lines = Vec::new();
    for (i, &kind) in g.queue.iter().take(4).enumerate() {
        if i > 0 {
            lines.push(Line::raw(""));
        }
        lines.extend(preview(kind, if i == 0 { 1.0 } else { 0.7 }));
    }
    f.render_widget(Paragraph::new(lines).centered().block(panel("SUIVANTS")), area);
}

fn draw_stats(f: &mut Frame, g: &Game, area: Rect) {
    let label = |s: &'static str| Line::styled(s, Style::new().fg(DIM));
    let value = |v: u32| {
        Line::styled(
            v.to_string(),
            Style::new().fg(TEXT).add_modifier(Modifier::BOLD),
        )
    };
    let mut lines = vec![
        Line::raw(""),
        label("SCORE"),
        value(g.score),
        Line::raw(""),
        label("RECORD"),
        value(g.best.max(g.score)),
        Line::raw(""),
        label("NIVEAU"),
        value(g.level),
        Line::raw(""),
        label("LIGNES"),
        value(g.lines),
        Line::raw(""),
    ];
    if let Some((text, _)) = &g.message {
        lines.push(Line::styled(
            text.clone(),
            Style::new().fg(ACCENT).add_modifier(Modifier::BOLD),
        ));
    }
    f.render_widget(Paragraph::new(lines).centered().block(panel("PARTIE")), area);
}

fn draw_help(f: &mut Frame, area: Rect) {
    let row = |key: &'static str, what: &'static str| {
        Line::from(vec![
            Span::styled(format!(" {key:<7}"), Style::new().fg(TEXT)),
            Span::styled(what, Style::new().fg(DIM)),
        ])
    };
    let lines = vec![
        row("← →", "déplacer"),
        row("↑ Z", "tourner"),
        row("↓", "descente"),
        row("Espace", "chute"),
        row("C", "réserve"),
        row("P", "pause"),
        row("Q", "quitter"),
    ];
    f.render_widget(Paragraph::new(lines).block(panel("TOUCHES")), area);
}

fn overlay(f: &mut Frame, board: Rect, title: &str, body: &[&str]) {
    let h = body.len() as u16 + 4;
    let w = 20;
    let area = Rect::new(
        board.x + (board.width - w) / 2,
        board.y + (board.height - h) / 2,
        w,
        h,
    );
    let mut lines = vec![
        Line::styled(
            title.to_string(),
            Style::new().fg(TEXT).add_modifier(Modifier::BOLD),
        ),
        Line::raw(""),
    ];
    lines.extend(
        body.iter()
            .map(|s| Line::styled(s.to_string(), Style::new().fg(DIM))),
    );
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(Style::new().fg(ACCENT))
        .style(Style::new().bg(BG));
    f.render_widget(Clear, area);
    f.render_widget(Paragraph::new(lines).centered().block(block), area);
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::{backend::TestBackend, Terminal};

    fn render(g: &Game, w: u16, h: u16) -> String {
        let mut terminal = Terminal::new(TestBackend::new(w, h)).unwrap();
        terminal.draw(|f| draw(f, g)).unwrap();
        let buf = terminal.backend().buffer().clone();
        (0..h)
            .map(|y| (0..w).map(|x| buf[(x, y)].symbol()).collect::<String>())
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn renders_all_panels() {
        let mut g = Game::with_seed(4200, 42);
        g.hold();
        g.hard_drop();
        let screen = render(&g, 80, 24);
        println!("{screen}");
        for needle in ["T E T R I S", "RÉSERVE", "SUIVANTS", "SCORE", "RECORD", "4200", "TOUCHES", "descente", "quitter"] {
            assert!(screen.contains(needle), "« {needle} » absent");
        }
        // 4 blocs posés + pièce courante + fantôme + réserve + 4 suivants.
        assert!(screen.matches("▁▁").count() >= 4 + 4 + 4 + 16);
        assert!(screen.contains("░░"));
    }

    #[test]
    fn overlays_and_small_terminal() {
        let mut g = Game::with_seed(0, 42);
        g.toggle_pause();
        let paused = render(&g, TOTAL_W, TOTAL_H);
        println!("{paused}");
        assert!(paused.contains("PAUSE"));
        assert!(render(&g, 40, 10).contains("trop petit"));
    }
}
