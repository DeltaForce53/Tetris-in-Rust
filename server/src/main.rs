//! Serveur du Tetris web : fichiers statiques + API du classement.
//!
//! Pas de mot de passe : un pseudo est réservé à l'inscription contre un jeton
//! aléatoire que le navigateur conserve et renvoie pour publier ses scores.
//! Les données tiennent dans un fichier JSON réécrit de façon atomique.

use std::{
    collections::HashMap,
    env, fs,
    io::{self, Read},
    path::PathBuf,
    sync::{Arc, Mutex},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use axum::{
    extract::{DefaultBodyLimit, State},
    http::{header, HeaderValue, StatusCode},
    routing::{get, post},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use tower_http::{services::ServeDir, set_header::SetResponseHeaderLayer};

const TOP: usize = 50;
const MAX_PLAYERS: usize = 5000;
const NAME_MIN: usize = 2;
const NAME_MAX: usize = 16;
/// Écritures acceptées par minute, tous clients confondus.
const REGISTRATIONS_PER_MINUTE: u32 = 20;
const SCORES_PER_MINUTE: u32 = 240;

#[derive(Clone, Serialize, Deserialize)]
struct Best {
    score: u32,
    lines: u32,
    level: u32,
    at: u64,
}

#[derive(Clone, Serialize, Deserialize)]
struct Player {
    name: String,
    token: String,
    created: u64,
    #[serde(default)]
    best: Option<Best>,
}

/// Joueurs indexés par pseudo normalisé (minuscules).
#[derive(Default, Serialize, Deserialize)]
struct Db {
    players: HashMap<String, Player>,
}

/// Compteur à fenêtre fixe d'une minute.
struct Limiter {
    max: u32,
    window: Instant,
    count: u32,
}

impl Limiter {
    fn new(max: u32) -> Self {
        Limiter { max, window: Instant::now(), count: 0 }
    }

    fn allow(&mut self) -> bool {
        if self.window.elapsed() >= Duration::from_secs(60) {
            self.window = Instant::now();
            self.count = 0;
        }
        self.count += 1;
        self.count <= self.max
    }
}

struct App {
    db: Mutex<Db>,
    path: PathBuf,
    registrations: Mutex<Limiter>,
    scores: Mutex<Limiter>,
}

type Shared = Arc<App>;

#[derive(Serialize)]
struct ErrorBody {
    error: &'static str,
}

type ApiError = (StatusCode, Json<ErrorBody>);
type ApiResult<T> = Result<Json<T>, ApiError>;

fn fail(status: StatusCode, error: &'static str) -> ApiError {
    (status, Json(ErrorBody { error }))
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Nettoie un pseudo ; `None` s'il est invalide.
fn clean_name(raw: &str) -> Option<String> {
    let name = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    let len = name.chars().count();
    let allowed = |c: char| c.is_alphanumeric() || matches!(c, ' ' | '_' | '-' | '.');
    ((NAME_MIN..=NAME_MAX).contains(&len) && name.chars().all(allowed)).then_some(name)
}

fn key(name: &str) -> String {
    name.to_lowercase()
}

/// Rejette les scores impossibles : niveau incohérent avec les lignes, ou score
/// hors de portée pour ce nombre de lignes. Ce n'est pas un anti-triche complet.
fn plausible(score: u32, lines: u32, level: u32) -> bool {
    let bound = 1000 * (lines as u64 + 10) * level as u64;
    lines <= 100_000 && level == lines / 10 + 1 && score as u64 <= bound
}

fn new_token() -> io::Result<String> {
    let mut bytes = [0u8; 16];
    fs::File::open("/dev/urandom")?.read_exact(&mut bytes)?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

/// Comparaison en temps constant, pour ne rien révéler du jeton attendu.
fn same_token(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0, |acc, (x, y)| acc | (x ^ y)) == 0
}

fn load(path: &PathBuf) -> io::Result<Db> {
    match fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(io::Error::other),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Db::default()),
        Err(e) => Err(e),
    }
}

fn save(path: &PathBuf, db: &Db) -> io::Result<()> {
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, serde_json::to_vec(db).map_err(io::Error::other)?)?;
    fs::rename(tmp, path)
}

fn persist(app: &App, db: &Db) -> Result<(), ApiError> {
    save(&app.path, db).map_err(|e| {
        eprintln!("écriture de {} impossible : {e}", app.path.display());
        fail(StatusCode::INTERNAL_SERVER_ERROR, "Enregistrement impossible.")
    })
}

#[derive(Serialize)]
struct Entry {
    rank: usize,
    name: String,
    score: u32,
    lines: u32,
    level: u32,
    at: u64,
}

#[derive(Serialize)]
struct Leaderboard {
    entries: Vec<Entry>,
    players: usize,
}

/// Meilleurs scores, du plus haut au plus bas ; à égalité, le plus ancien d'abord.
fn ranking(db: &Db) -> Vec<(&Player, &Best)> {
    let mut all: Vec<_> = db
        .players
        .values()
        .filter_map(|p| p.best.as_ref().map(|b| (p, b)))
        .collect();
    all.sort_by(|a, b| b.1.score.cmp(&a.1.score).then(a.1.at.cmp(&b.1.at)));
    all
}

async fn leaderboard(State(app): State<Shared>) -> Json<Leaderboard> {
    let db = app.db.lock().unwrap();
    let all = ranking(&db);
    let entries = all
        .iter()
        .take(TOP)
        .enumerate()
        .map(|(i, (p, b))| Entry {
            rank: i + 1,
            name: p.name.clone(),
            score: b.score,
            lines: b.lines,
            level: b.level,
            at: b.at,
        })
        .collect();
    Json(Leaderboard { entries, players: all.len() })
}

#[derive(Deserialize)]
struct RegisterBody {
    name: String,
}

#[derive(Serialize)]
struct Registered {
    name: String,
    token: String,
}

async fn register(State(app): State<Shared>, Json(body): Json<RegisterBody>) -> ApiResult<Registered> {
    let Some(name) = clean_name(&body.name) else {
        return Err(fail(
            StatusCode::BAD_REQUEST,
            "Pseudo invalide : 2 à 16 caractères, lettres, chiffres, espace, « _ », « - » ou « . ».",
        ));
    };
    if !app.registrations.lock().unwrap().allow() {
        return Err(fail(StatusCode::TOO_MANY_REQUESTS, "Trop d'inscriptions, réessaie dans une minute."));
    }
    let mut db = app.db.lock().unwrap();
    let k = key(&name);
    if db.players.contains_key(&k) {
        return Err(fail(StatusCode::CONFLICT, "Ce pseudo est déjà pris."));
    }
    if db.players.len() >= MAX_PLAYERS {
        return Err(fail(StatusCode::SERVICE_UNAVAILABLE, "Le classement est complet."));
    }
    let token = new_token().map_err(|e| {
        eprintln!("génération du jeton impossible : {e}");
        fail(StatusCode::INTERNAL_SERVER_ERROR, "Inscription impossible.")
    })?;
    let player = Player { name: name.clone(), token: token.clone(), created: now(), best: None };
    db.players.insert(k.clone(), player);
    if let Err(e) = persist(&app, &db) {
        db.players.remove(&k);
        return Err(e);
    }
    Ok(Json(Registered { name, token }))
}

#[derive(Deserialize)]
struct ScoreBody {
    name: String,
    token: String,
    score: u32,
    lines: u32,
    level: u32,
}

#[derive(Serialize)]
struct Submitted {
    /// Rang du meilleur score du joueur (1 = premier).
    rank: usize,
    best: u32,
    improved: bool,
}

async fn submit(State(app): State<Shared>, Json(body): Json<ScoreBody>) -> ApiResult<Submitted> {
    if !app.scores.lock().unwrap().allow() {
        return Err(fail(StatusCode::TOO_MANY_REQUESTS, "Trop de requêtes, réessaie dans une minute."));
    }
    if !plausible(body.score, body.lines, body.level) {
        return Err(fail(StatusCode::UNPROCESSABLE_ENTITY, "Score refusé."));
    }
    let mut db = app.db.lock().unwrap();
    let k = key(&body.name);
    let Some(player) = db.players.get(&k).filter(|p| same_token(&p.token, &body.token)) else {
        return Err(fail(StatusCode::UNAUTHORIZED, "Pseudo inconnu ou jeton invalide."));
    };
    let previous = player.best.clone();
    let improved = previous.as_ref().is_none_or(|b| body.score > b.score);
    if improved {
        let best = Best { score: body.score, lines: body.lines, level: body.level, at: now() };
        db.players.get_mut(&k).expect("joueur présent").best = Some(best);
        if let Err(e) = persist(&app, &db) {
            db.players.get_mut(&k).expect("joueur présent").best = previous;
            return Err(e);
        }
    }
    let rank = ranking(&db)
        .iter()
        .position(|(p, _)| key(&p.name) == k)
        .map_or(0, |i| i + 1);
    let best = db.players[&k].best.as_ref().map_or(0, |b| b.score);
    Ok(Json(Submitted { rank, best, improved }))
}

fn router(app: Shared, static_dir: PathBuf) -> Router {
    Router::new()
        .route("/api/leaderboard", get(leaderboard))
        .route("/api/register", post(register))
        .route("/api/scores", post(submit))
        .with_state(app)
        .fallback_service(ServeDir::new(static_dir))
        .layer(DefaultBodyLimit::max(4096))
        // Toujours revalider : une nouvelle version du jeu est prise en compte aussitôt.
        .layer(SetResponseHeaderLayer::if_not_present(
            header::CACHE_CONTROL,
            HeaderValue::from_static("no-cache"),
        ))
}

async fn shutdown() {
    let ctrl_c = tokio::signal::ctrl_c();
    let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        .expect("gestionnaire SIGTERM");
    tokio::select! {
        _ = ctrl_c => {}
        _ = term.recv() => {}
    }
}

#[tokio::main]
async fn main() -> io::Result<()> {
    let var = |name: &str, default: &str| env::var(name).unwrap_or_else(|_| default.to_string());
    let static_dir = PathBuf::from(var("STATIC_DIR", "dist"));
    let data_dir = PathBuf::from(var("DATA_DIR", "data"));
    let addr = format!("{}:{}", var("HOST", "0.0.0.0"), var("PORT", "8080"));

    fs::create_dir_all(&data_dir)?;
    let path = data_dir.join("leaderboard.json");
    let db = load(&path)?;
    println!("{} joueur(s) chargé(s) depuis {}", db.players.len(), path.display());

    let app = Arc::new(App {
        db: Mutex::new(db),
        path,
        registrations: Mutex::new(Limiter::new(REGISTRATIONS_PER_MINUTE)),
        scores: Mutex::new(Limiter::new(SCORES_PER_MINUTE)),
    });

    let listener = tokio::net::TcpListener::bind(&addr).await?;
    println!("Tetris servi sur http://{addr} (fichiers : {})", static_dir.display());
    axum::serve(listener, router(app, static_dir))
        .with_graceful_shutdown(shutdown())
        .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_cleaned_and_validated() {
        assert_eq!(clean_name("  Luigi   53 ").as_deref(), Some("Luigi 53"));
        assert_eq!(clean_name("Zoé_la-pro.2").as_deref(), Some("Zoé_la-pro.2"));
        assert_eq!(clean_name("a"), None);
        assert_eq!(clean_name("x".repeat(17).as_str()), None);
        assert_eq!(clean_name("<script>"), None);
        assert_eq!(clean_name("a/b"), None);
        assert_eq!(key("LuIgI"), key("luigi"));
    }

    #[test]
    fn implausible_scores_are_rejected() {
        assert!(plausible(0, 0, 1));
        assert!(plausible(4_000, 0, 1));
        assert!(plausible(1250 + 800, 8, 1));
        assert!(plausible(150_000, 95, 10));
        assert!(!plausible(999_999, 0, 1), "score trop haut sans ligne");
        assert!(!plausible(100, 0, 9), "niveau incohérent");
        assert!(!plausible(u32::MAX, 20, 3));
    }

    #[test]
    fn tokens_compare_exactly() {
        let token = new_token().unwrap();
        assert_eq!(token.len(), 32);
        assert_ne!(token, new_token().unwrap());
        assert!(same_token(&token, &token.clone()));
        assert!(!same_token(&token, &token[1..]));
        assert!(!same_token(&token, &"0".repeat(32)));
    }

    #[test]
    fn limiter_caps_a_window() {
        let mut limiter = Limiter::new(2);
        assert!(limiter.allow());
        assert!(limiter.allow());
        assert!(!limiter.allow());
    }

    #[test]
    fn ranking_orders_by_score_then_age() {
        let mut db = Db::default();
        for (name, score, at) in [("a", 100, 5), ("b", 300, 9), ("c", 300, 2), ("d", 0, 0)] {
            let best = (name != "d").then_some(Best { score, lines: 0, level: 1, at });
            db.players.insert(
                name.into(),
                Player { name: name.into(), token: String::new(), created: 0, best },
            );
        }
        let order: Vec<_> = ranking(&db).iter().map(|(p, _)| p.name.as_str()).collect();
        assert_eq!(order, ["c", "b", "a"]);
    }

    #[test]
    fn database_round_trips_through_disk() {
        let dir = env::temp_dir().join(format!("tetris-test-{}", new_token().unwrap()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("leaderboard.json");
        assert!(load(&path).unwrap().players.is_empty());
        let mut db = Db::default();
        let best = Some(Best { score: 42, lines: 1, level: 1, at: 7 });
        db.players.insert("zoé".into(), Player { name: "Zoé".into(), token: "t".into(), created: 1, best });
        save(&path, &db).unwrap();
        let back = load(&path).unwrap();
        assert_eq!(back.players["zoé"].best.as_ref().unwrap().score, 42);
        fs::remove_dir_all(dir).unwrap();
    }
}
