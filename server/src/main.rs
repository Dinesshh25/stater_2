use argon2::{
    password_hash::{
        Error as PasswordError, PasswordHash, PasswordHasher, PasswordVerifier, SaltString,
    },
    Argon2,
};
use axum::{
    extract::State,
    http::{header, HeaderMap, HeaderValue, StatusCode},
    routing::{get, post},
    Json, Router,
};
use rand_core::{OsRng, RngCore};
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard},
    time::{Duration, Instant},
};
use tokio::sync::Semaphore;
use tower_http::services::ServeDir;

#[path = "../../game_wasm/src/tower.rs"]
mod tower;
#[path = "../../game_wasm/src/vector_items.rs"]
mod vector_items;
use tower::{MAP_COLUMNS, MAP_ID, MAP_ROWS};
use vector_items::VECTOR_ITEMS;

const SESSION_COOKIE: &str = "vector_valley_session";
const SESSION_TTL: Duration = Duration::from_secs(8 * 60 * 60);

type ApiError = (StatusCode, Json<ErrRes>);

struct AppState {
    db: Mutex<Connection>,
    sessions: Mutex<HashMap<String, Session>>,
    auth_slots: Semaphore,
}

struct Session {
    user_id: i64,
    expires_at: Instant,
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
struct UserRecord {
    id: i64,
    username: String,
    password_hash: String,
}

#[derive(Debug, Clone, Serialize)]
struct PlayerSave {
    user_id: i64,
    pos_x: f32,
    pos_y: f32,
    map_id: String,
    bridge_open: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
struct PlayerVector {
    item_id: u8,
    label: String,
    x: f32,
    y: f32,
}

#[derive(Deserialize)]
struct AuthReq {
    username: String,
    password: String,
}

#[derive(Serialize)]
struct AuthRes {
    user_id: i64,
    pos_x: f32,
    pos_y: f32,
    map_id: String,
    bridge_open: bool,
    vector_ids: Vec<u8>,
}

#[derive(Debug, Serialize)]
struct ErrRes {
    error: String,
}

#[derive(Debug, Clone, Serialize)]
struct PlayerStateRes {
    #[serde(flatten)]
    save: PlayerSave,
    vector_ids: Vec<u8>,
    vectors: Vec<PlayerVector>,
}

#[derive(Deserialize)]
struct SaveReq {
    pos_x: f32,
    pos_y: f32,
    map_id: Option<String>,
    #[serde(default)]
    bridge_open: bool,
    #[serde(default)]
    vector_ids: Vec<u8>,
}

fn api_error(status: StatusCode, message: &str) -> ApiError {
    (
        status,
        Json(ErrRes {
            error: message.to_string(),
        }),
    )
}

fn internal_error(error: impl std::fmt::Display) -> ApiError {
    eprintln!("{error}");
    api_error(
        StatusCode::INTERNAL_SERVER_ERROR,
        "Terjadi kesalahan server.",
    )
}

fn lock<T>(mutex: &Mutex<T>) -> Result<MutexGuard<'_, T>, ApiError> {
    mutex.lock().map_err(internal_error)
}

fn hash_password(password: &str) -> Result<String, PasswordError> {
    let salt = SaltString::generate(&mut OsRng);
    Ok(Argon2::default()
        .hash_password(password.as_bytes(), &salt)?
        .to_string())
}

fn migrate_passwords(conn: &mut Connection) -> Result<(), Box<dyn std::error::Error>> {
    conn.pragma_update(None, "secure_delete", true)?;
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let legacy = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM pragma_table_info('users') WHERE name = 'password')",
        [],
        |row| row.get::<_, bool>(0),
    )?;
    if legacy {
        tx.execute_batch("ALTER TABLE users RENAME COLUMN password TO password_hash;")?;
        let accounts = {
            let mut stmt = tx.prepare("SELECT id, password_hash FROM users")?;
            let rows = stmt.query_map([], |row| {
                Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
            })?;
            rows.collect::<Result<Vec<_>, _>>()?
        };
        for (id, password) in accounts {
            let hash = hash_password(&password).map_err(|error| error.to_string())?;
            tx.execute(
                "UPDATE users SET password_hash = ?1 WHERE id = ?2",
                params![hash, id],
            )?;
        }
    }
    tx.commit()?;
    Ok(())
}

fn resolve_paths() -> (PathBuf, PathBuf) {
    if Path::new("../public").is_dir() {
        (PathBuf::from("game.db"), PathBuf::from("../public"))
    } else {
        let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        (manifest_dir.join("game.db"), manifest_dir.join("../public"))
    }
}

fn migrate_schema(conn: &mut Connection) -> rusqlite::Result<()> {
    conn.pragma_update(None, "foreign_keys", true)?;
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    tx.execute_batch(
        "CREATE TABLE IF NOT EXISTS schema_migrations (
            name TEXT PRIMARY KEY,
            applied_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP
        );",
    )?;
    for (name, sql) in [
        ("01_init.sql", include_str!("../../migrations/01_init.sql")),
        (
            "02b_player_vectors.sql",
            include_str!("../../migrations/02b_player_vectors.sql"),
        ),
    ] {
        let applied = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM schema_migrations WHERE name = ?1)",
            [name],
            |row| row.get::<_, bool>(0),
        )?;
        if !applied {
            tx.execute_batch(sql)?;
            tx.execute("INSERT INTO schema_migrations (name) VALUES (?1)", [name])?;
        }
    }
    tx.commit()
}

fn setup_connection(conn: &mut Connection) -> Result<(), Box<dyn std::error::Error>> {
    conn.busy_timeout(Duration::from_secs(5))?;
    migrate_schema(conn)?;
    migrate_passwords(conn)?;
    Ok(())
}

fn build_app(state: Arc<AppState>, public_dir: &Path) -> Router {
    Router::new()
        .route("/api/login", post(login_or_register))
        .route("/api/save", post(save_progress))
        .route("/api/replay-save", post(save_replay))
        .route("/api/logout", post(logout))
        .route("/api/state", get(get_player_state))
        .route("/api/vectors", get(get_player_vectors))
        .nest_service("/", ServeDir::new(public_dir))
        .with_state(state)
}

#[tokio::main]
async fn main() {
    let (db_path, public_dir) = resolve_paths();
    let mut conn = Connection::open(&db_path).expect("Gagal membuka game.db");
    setup_connection(&mut conn).expect("Gagal menyiapkan database SQLite");

    let state = Arc::new(AppState {
        db: Mutex::new(conn),
        sessions: Mutex::new(HashMap::new()),
        auth_slots: Semaphore::new(2),
    });
    let app = build_app(state, &public_dir);

    let port = std::env::var("VECTOR_VALLEY_PORT").map_or(3000, |value| {
        value
            .parse::<u16>()
            .expect("VECTOR_VALLEY_PORT harus berupa nomor port")
    });
    let listener = tokio::net::TcpListener::bind(("0.0.0.0", port))
        .await
        .unwrap();
    let port = listener.local_addr().unwrap().port();
    println!("Database SQLite: {}", db_path.display());
    println!("Folder statis: {}", public_dir.display());
    println!("Server berjalan di http://localhost:{port}");
    axum::serve(listener, app).await.unwrap();
}

fn session_token(headers: &HeaderMap) -> Option<&str> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|cookies| cookies.split(';'))
        .filter_map(|cookie| cookie.trim().split_once('='))
        .find_map(|(name, value)| (name == SESSION_COOKIE).then_some(value))
}

fn require_user_id(state: &AppState, headers: &HeaderMap) -> Result<i64, ApiError> {
    let sessions = lock(&state.sessions)?;
    session_token(headers)
        .and_then(|token| sessions.get(token))
        .filter(|session| session.expires_at > Instant::now())
        .map(|session| session.user_id)
        .ok_or_else(|| {
            api_error(
                StatusCode::UNAUTHORIZED,
                "Sesi berakhir. Silakan login kembali.",
            )
        })
}

fn load_player_save(conn: &Connection, user_id: i64) -> rusqlite::Result<Option<PlayerSave>> {
    conn.query_row(
        "SELECT pos_x, pos_y, bridge_open, map_id FROM player_saves WHERE user_id = ?1",
        [user_id],
        |row| {
            Ok(PlayerSave {
                user_id,
                pos_x: row.get(0)?,
                pos_y: row.get(1)?,
                bridge_open: row.get(2)?,
                map_id: row.get(3)?,
            })
        },
    )
    .optional()
}

fn load_player_vectors(conn: &Connection, user_id: i64) -> rusqlite::Result<Vec<PlayerVector>> {
    let mut stmt = conn.prepare(
        "SELECT item_id, label, x, y FROM player_vectors WHERE user_id = ?1 ORDER BY item_id",
    )?;
    let rows = stmt.query_map([user_id], |row| {
        Ok(PlayerVector {
            item_id: row.get(0)?,
            label: row.get(1)?,
            x: row.get(2)?,
            y: row.get(3)?,
        })
    })?;
    rows.collect()
}

fn find_user(conn: &Connection, username: &str) -> rusqlite::Result<Option<(i64, String)>> {
    conn.query_row(
        "SELECT id, password_hash FROM users WHERE username = ?1",
        [username],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )
    .optional()
}

fn authenticate(db: &Mutex<Connection>, req: AuthReq) -> Result<AuthRes, ApiError> {
    let username = req.username.trim();
    let existing = {
        let conn = lock(db)?;
        find_user(&conn, username).map_err(internal_error)?
    };
    let (user_id, stored_hash) = match existing {
        Some(user) => user,
        None => {
            let hash = hash_password(&req.password).map_err(internal_error)?;
            let conn = lock(db)?;
            conn.execute(
                "INSERT INTO users (username, password_hash) VALUES (?1, ?2) ON CONFLICT(username) DO NOTHING",
                params![username, hash],
            ).map_err(internal_error)?;
            find_user(&conn, username)
                .map_err(internal_error)?
                .ok_or_else(|| internal_error("Akun tidak ditemukan setelah registrasi"))?
        }
    };
    let parsed_hash = PasswordHash::new(&stored_hash).map_err(internal_error)?;
    match Argon2::default().verify_password(req.password.as_bytes(), &parsed_hash) {
        Ok(()) => (),
        Err(PasswordError::Password) => {
            return Err(api_error(
                StatusCode::UNAUTHORIZED,
                "Kata sandi untuk akun ini salah.",
            ))
        }
        Err(error) => return Err(internal_error(error)),
    }

    let conn = lock(db)?;
    conn.execute(
        "INSERT OR IGNORE INTO player_saves (user_id) VALUES (?1)",
        [user_id],
    )
    .map_err(internal_error)?;
    let save = load_player_save(&conn, user_id)
        .map_err(internal_error)?
        .ok_or_else(|| internal_error("Progres awal pemain tidak ditemukan"))?;
    let vectors = load_player_vectors(&conn, user_id).map_err(internal_error)?;
    let vector_ids = vectors.iter().map(|v| v.item_id).collect();
    Ok(AuthRes {
        user_id: save.user_id,
        pos_x: save.pos_x,
        pos_y: save.pos_y,
        map_id: save.map_id,
        bridge_open: save.bridge_open,
        vector_ids,
    })
}

async fn login_or_register(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(req): Json<AuthReq>,
) -> Result<(HeaderMap, Json<AuthRes>), ApiError> {
    if req.username.trim().is_empty() || req.password.is_empty() {
        return Err(api_error(
            StatusCode::BAD_REQUEST,
            "Nama pengguna dan kata sandi wajib diisi.",
        ));
    }
    let auth_state = Arc::clone(&state);
    let response = tokio::task::spawn_blocking(move || {
        let _permit = auth_state.auth_slots.try_acquire().map_err(|_| {
            api_error(
                StatusCode::SERVICE_UNAVAILABLE,
                "Server sedang sibuk. Coba login lagi.",
            )
        })?;
        authenticate(&auth_state.db, req)
    })
    .await
    .map_err(internal_error)??;

    let mut random = [0; 32];
    OsRng.try_fill_bytes(&mut random).map_err(internal_error)?;
    let token = SaltString::encode_b64(&random)
        .map_err(internal_error)?
        .to_string();
    let mut response_headers = HeaderMap::new();
    let cookie = format!(
        "{SESSION_COOKIE}={token}; Path=/; HttpOnly; SameSite=Strict; Max-Age={}",
        SESSION_TTL.as_secs(),
    );
    response_headers.insert(
        header::SET_COOKIE,
        HeaderValue::from_str(&cookie).map_err(internal_error)?,
    );
    response_headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));

    let mut sessions = lock(&state.sessions)?;
    let now = Instant::now();
    sessions.retain(|_, session| session.expires_at > now);
    if let Some(previous) = session_token(&headers) {
        sessions.remove(previous);
    }
    sessions.insert(
        token,
        Session {
            user_id: response.user_id,
            expires_at: now + SESSION_TTL,
        },
    );
    Ok((response_headers, Json(response)))
}

async fn get_player_state(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Result<Json<PlayerStateRes>, ApiError> {
    let user_id = require_user_id(&state, &headers)?;
    let conn = lock(&state.db)?;
    let save = load_player_save(&conn, user_id)
        .map_err(internal_error)?
        .ok_or_else(|| {
            api_error(
                StatusCode::NOT_FOUND,
                "Progres tersimpan untuk akun ini tidak ditemukan.",
            )
        })?;
    let vectors = load_player_vectors(&conn, user_id).map_err(internal_error)?;
    let vector_ids = vectors.iter().map(|v| v.item_id).collect();
    Ok(Json(PlayerStateRes {
        save,
        vector_ids,
        vectors,
    }))
}

async fn get_player_vectors(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Result<Json<Vec<PlayerVector>>, ApiError> {
    let user_id = require_user_id(&state, &headers)?;
    let conn = lock(&state.db)?;
    let vectors = load_player_vectors(&conn, user_id).map_err(internal_error)?;
    Ok(Json(vectors))
}

fn validate_save_request(req: &SaveReq) -> Result<(), ApiError> {
    let valid_position = req.pos_x.is_finite()
        && req.pos_y.is_finite()
        && (0.0..(MAP_COLUMNS * 16) as f32).contains(&req.pos_x)
        && (0.0..(MAP_ROWS * 16) as f32).contains(&req.pos_y);
    if !valid_position
        || req
            .map_id
            .as_deref()
            .is_some_and(|id| id != MAP_ID && !(id == tower::GROVE && req.bridge_open))
    {
        return Err(api_error(
            StatusCode::BAD_REQUEST,
            "Lantai atau posisi tidak valid.",
        ));
    }
    for &id in &req.vector_ids {
        if VECTOR_ITEMS.get(usize::from(id)).is_none() {
            return Err(api_error(
                StatusCode::BAD_REQUEST,
                "ID item vektor tidak dikenal.",
            ));
        }
    }
    Ok(())
}

async fn logout(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Result<HeaderMap, ApiError> {
    if let Some(token) = session_token(&headers) {
        lock(&state.sessions)?.remove(token);
    }
    let mut response = HeaderMap::new();
    response.insert(
        header::SET_COOKIE,
        HeaderValue::from_str(&format!(
            "{SESSION_COOKIE}=; Path=/; HttpOnly; SameSite=Strict; Max-Age=0"
        ))
        .map_err(internal_error)?,
    );
    Ok(response)
}

async fn save_progress(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(req): Json<SaveReq>,
) -> Result<&'static str, ApiError> {
    write_progress(state, headers, req, false)
}

async fn save_replay(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(req): Json<SaveReq>,
) -> Result<&'static str, ApiError> {
    write_progress(state, headers, req, true)
}

fn write_progress(
    state: Arc<AppState>,
    headers: HeaderMap,
    req: SaveReq,
    replay: bool,
) -> Result<&'static str, ApiError> {
    let user_id = require_user_id(&state, &headers)?;
    validate_save_request(&req)?;
    let mut conn = lock(&state.db)?;
    let tx = conn.transaction().map_err(internal_error)?;
    if replay {
        tx.execute("DELETE FROM player_vectors WHERE user_id = ?1", [user_id])
            .map_err(internal_error)?;
        tx.execute(
            "UPDATE player_saves SET bridge_open = 0 WHERE user_id = ?1",
            [user_id],
        )
        .map_err(internal_error)?;
    }
    let affected = tx
        .execute(
            "UPDATE player_saves
         SET pos_x = ?1, pos_y = ?2, bridge_open = MAX(bridge_open, ?3), map_id = ?5,
             updated_at = CURRENT_TIMESTAMP
         WHERE user_id = ?4",
            params![
                req.pos_x,
                req.pos_y,
                req.bridge_open,
                user_id,
                req.map_id.as_deref().unwrap_or(MAP_ID)
            ],
        )
        .map_err(internal_error)?;
    if affected == 0 {
        return Err(api_error(
            StatusCode::NOT_FOUND,
            "Progres tersimpan untuk akun ini tidak ditemukan.",
        ));
    }
    for id in req.vector_ids {
        let Some(&(label, x, y)) = VECTOR_ITEMS.get(usize::from(id)) else {
            return Err(api_error(
                StatusCode::BAD_REQUEST,
                "ID item vektor tidak dikenal.",
            ));
        };
        tx.execute(
            "INSERT INTO player_vectors (user_id, item_id, label, x, y)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT (user_id, item_id) DO NOTHING",
            params![user_id, id, label, x, y],
        )
        .map_err(internal_error)?;
    }
    tx.commit().map_err(internal_error)?;
    Ok("OK")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_state() -> Arc<AppState> {
        let mut conn = Connection::open_in_memory().expect("open in-memory db");
        setup_connection(&mut conn).expect("run migrations");
        Arc::new(AppState {
            db: Mutex::new(conn),
            sessions: Mutex::new(HashMap::new()),
            auth_slots: Semaphore::new(2),
        })
    }

    fn cookie_header_from(headers: &HeaderMap) -> HeaderMap {
        let set_cookie = headers
            .get(header::SET_COOKIE)
            .and_then(|v| v.to_str().ok())
            .expect("missing set-cookie");
        let pair = set_cookie.split(';').next().expect("cookie pair");
        let mut req_headers = HeaderMap::new();
        req_headers.insert(
            header::COOKIE,
            HeaderValue::from_str(pair).expect("valid cookie"),
        );
        req_headers
    }

    #[tokio::test]
    async fn login_save_and_query_state_roundtrip() {
        let state = test_state();
        let (resp_headers, Json(auth)) = login_or_register(
            State(Arc::clone(&state)),
            HeaderMap::new(),
            Json(AuthReq {
                username: "uji-alifah".to_string(),
                password: "Password-123!".to_string(),
            }),
        )
        .await
        .expect("login succeeds");
        assert_eq!(auth.map_id, MAP_ID);
        assert!(!auth.bridge_open);
        assert!(auth.vector_ids.is_empty());

        let cookie_headers = cookie_header_from(&resp_headers);
        let res = save_progress(
            State(Arc::clone(&state)),
            cookie_headers.clone(),
            Json(SaveReq {
                pos_x: 224.0,
                pos_y: 112.0,
                map_id: Some(MAP_ID.to_string()),
                bridge_open: true,
                vector_ids: vec![0, 2, 3, 2],
            }),
        )
        .await
        .expect("save succeeds");
        assert_eq!(res, "OK");

        let Json(player_state) =
            get_player_state(State(Arc::clone(&state)), cookie_headers.clone())
                .await
                .expect("get_player_state succeeds");
        assert_eq!(player_state.save.pos_x, 224.0);
        assert!(player_state.save.bridge_open);
        assert_eq!(player_state.vector_ids, vec![0, 2, 3]);

        save_progress(
            State(Arc::clone(&state)),
            cookie_headers.clone(),
            Json(SaveReq {
                pos_x: 32.0,
                pos_y: 192.0,
                map_id: Some(tower::GROVE.to_owned()),
                bridge_open: true,
                vector_ids: vec![],
            }),
        )
        .await
        .expect("save grove");
        let Json(restored) = get_player_state(State(Arc::clone(&state)), cookie_headers.clone())
            .await
            .expect("restore grove");
        assert_eq!(restored.save.map_id, tower::GROVE);
        assert_eq!(restored.save.pos_y, 192.0);

        let Json(vectors) = get_player_vectors(State(state), cookie_headers)
            .await
            .expect("get_player_vectors succeeds");
        assert_eq!(vectors.len(), 3);
        assert_eq!(vectors[0].label, "A");
        assert_eq!(vectors[2].label, "D");
    }

    #[tokio::test]
    async fn rejects_invalid_payloads_and_unauthorized_requests() {
        let state = test_state();
        let err = save_progress(
            State(Arc::clone(&state)),
            HeaderMap::new(),
            Json(SaveReq {
                pos_x: 32.0,
                pos_y: 112.0,
                map_id: None,
                bridge_open: false,
                vector_ids: vec![],
            }),
        )
        .await
        .unwrap_err();
        assert_eq!(err.0, StatusCode::UNAUTHORIZED);

        let (resp_headers, _) = login_or_register(
            State(Arc::clone(&state)),
            HeaderMap::new(),
            Json(AuthReq {
                username: "uji-validasi".to_string(),
                password: "Password-123!".to_string(),
            }),
        )
        .await
        .expect("login succeeds");
        let cookie_headers = cookie_header_from(&resp_headers);

        let bad_vec = save_progress(
            State(Arc::clone(&state)),
            cookie_headers.clone(),
            Json(SaveReq {
                pos_x: 32.0,
                pos_y: 112.0,
                map_id: Some(MAP_ID.to_string()),
                bridge_open: false,
                vector_ids: vec![99],
            }),
        )
        .await
        .unwrap_err();
        assert_eq!(bad_vec.0, StatusCode::BAD_REQUEST);

        let bad_pos = save_progress(
            State(state),
            cookie_headers,
            Json(SaveReq {
                pos_x: -5.0,
                pos_y: 112.0,
                map_id: Some(MAP_ID.to_string()),
                bridge_open: false,
                vector_ids: vec![],
            }),
        )
        .await
        .unwrap_err();
        assert_eq!(bad_pos.0, StatusCode::BAD_REQUEST);
    }
}
