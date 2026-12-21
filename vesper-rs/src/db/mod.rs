//! Persistencia de Vesper en SQLite.
//!
//! - Esquema versionado con `PRAGMA user_version`.
//! - Tablas reales para la economía, niveles y avisos.
//! - `legacy_sections` guarda cada sección de la base Python tal cual, para no
//!   perder datos de módulos que aún no se han portado.
//! - Las operaciones bloqueantes de SQLite se ejecutan en `spawn_blocking`.

mod automod;
mod bienvenida;
mod economia;
pub mod extras;
mod legacy;
pub mod sorteos;
pub mod tickets;
mod moderacion;

use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::Duration,
};

use anyhow::{anyhow, bail, Context as _, Result};
use rusqlite::{params, Connection, OptionalExtension};
use tracing::{info, warn};

/// Migraciones en orden. La posición indica la versión: la i-ésima deja `user_version = i + 1`.
const MIGRACIONES: &[&str] = &[SCHEMA_V1, SCHEMA_V2, SCHEMA_V3, SCHEMA_V4, SCHEMA_V5, SCHEMA_V6, SCHEMA_V7, SCHEMA_V8];

const SCHEMA_V1: &str = "
CREATE TABLE economy (
    guild_id INTEGER NOT NULL,
    user_id  INTEGER NOT NULL,
    balance  INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (guild_id, user_id)
);
CREATE TABLE levels (
    guild_id INTEGER NOT NULL,
    user_id  INTEGER NOT NULL,
    xp       INTEGER NOT NULL DEFAULT 0,
    level    INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (guild_id, user_id)
);
CREATE TABLE warns (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    guild_id    INTEGER NOT NULL,
    user_id     INTEGER NOT NULL,
    reason      TEXT,
    issued_by   TEXT,
    created_ms  INTEGER
);
CREATE INDEX warns_by_member ON warns (guild_id, user_id);
CREATE TABLE legacy_sections (
    name TEXT PRIMARY KEY,
    json TEXT NOT NULL
);
";

const SCHEMA_V2: &str = "
CREATE TABLE cooldowns (
    guild_id INTEGER NOT NULL,
    user_id  INTEGER NOT NULL,
    action   TEXT NOT NULL,
    last_ms  INTEGER NOT NULL,
    PRIMARY KEY (guild_id, user_id, action)
);
CREATE TABLE streaks (
    guild_id INTEGER NOT NULL,
    user_id  INTEGER NOT NULL,
    streak   INTEGER NOT NULL,
    last_ms  INTEGER NOT NULL,
    PRIMARY KEY (guild_id, user_id)
);
";

const SCHEMA_V3: &str = "
CREATE TABLE log_channels (
    guild_id   INTEGER NOT NULL,
    category   TEXT NOT NULL,
    channel_id INTEGER NOT NULL,
    PRIMARY KEY (guild_id, category)
);
";

const SCHEMA_V4: &str = "
CREATE TABLE automod_config (
    guild_id INTEGER PRIMARY KEY,
    json     TEXT NOT NULL
);
";

const SCHEMA_V5: &str = "
CREATE TABLE guild_ids (
    guild_id INTEGER NOT NULL,
    clave    TEXT NOT NULL,
    valor    INTEGER NOT NULL,
    PRIMARY KEY (guild_id, clave)
);
";

const SCHEMA_V6: &str = "
CREATE TABLE tickets (
    channel_id INTEGER PRIMARY KEY,
    guild_id   INTEGER NOT NULL,
    owner_id   INTEGER NOT NULL
);
CREATE INDEX tickets_by_owner ON tickets (guild_id, owner_id);
CREATE TABLE ticket_config (
    guild_id      INTEGER PRIMARY KEY,
    staff_role_id INTEGER,
    category_id   INTEGER
);
";

const SCHEMA_V7: &str = "
CREATE TABLE giveaways (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    guild_id   INTEGER NOT NULL,
    channel_id INTEGER NOT NULL,
    message_id INTEGER UNIQUE,
    host_id    INTEGER NOT NULL,
    prize      TEXT NOT NULL,
    winners    INTEGER NOT NULL,
    ends_at    INTEGER NOT NULL,
    ended      INTEGER NOT NULL DEFAULT 0,
    ended_at   INTEGER
);
CREATE INDEX giveaways_by_guild ON giveaways (guild_id, ended);
CREATE TABLE giveaway_entries (
    giveaway_id INTEGER NOT NULL,
    user_id     INTEGER NOT NULL,
    PRIMARY KEY (giveaway_id, user_id)
);
CREATE TABLE giveaway_winners (
    giveaway_id INTEGER NOT NULL,
    user_id     INTEGER NOT NULL,
    position    INTEGER NOT NULL,
    PRIMARY KEY (giveaway_id, position)
);
";

const SCHEMA_V8: &str = "
CREATE TABLE reminders (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    user_id    INTEGER NOT NULL,
    channel_id INTEGER NOT NULL,
    texto      TEXT NOT NULL,
    due_ms     INTEGER NOT NULL
);
CREATE INDEX reminders_by_due ON reminders (due_ms);
CREATE TABLE reaction_roles (
    guild_id   INTEGER NOT NULL,
    message_id INTEGER NOT NULL,
    emoji      TEXT NOT NULL,
    role_id    INTEGER NOT NULL,
    PRIMARY KEY (message_id, emoji)
);
CREATE TABLE starboard_config (
    guild_id   INTEGER PRIMARY KEY,
    channel_id INTEGER NOT NULL,
    minimo     INTEGER NOT NULL DEFAULT 3
);
CREATE TABLE starboard_posts (
    source_id INTEGER PRIMARY KEY,
    post_id   INTEGER NOT NULL
);
";

/// Conexión compartida y segura entre tareas.
#[derive(Clone)]
pub struct Database {
    conn: Arc<Mutex<Connection>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Level {
    pub xp: i64,
    pub level: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rank {
    pub level: Level,
    pub position: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Warn {
    pub reason: Option<String>,
    pub issued_by: Option<String>,
    pub created_ms: Option<i64>,
}

impl Database {
    /// Abre (o crea) la base. Si es nueva y existe `legacy`, importa la base Python.
    pub async fn open(path: PathBuf, legacy: Option<PathBuf>) -> Result<Self> {
        let conn = tokio::task::spawn_blocking(move || -> Result<Connection> {
            let mut conn = Connection::open(&path)
                .with_context(|| format!("no se pudo abrir {}", path.display()))?;
            conn.pragma_update(None, "journal_mode", "WAL")?;
            conn.pragma_update(None, "synchronous", "FULL")?;
            conn.busy_timeout(Duration::from_secs(10))?;
            migrate(&mut conn, legacy.as_deref())?;
            Ok(conn)
        })
        .await??;

        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
        })
    }

    /// Ejecuta una operación sobre la conexión fuera del hilo async.
    async fn run<T, F>(&self, f: F) -> Result<T>
    where
        F: FnOnce(&mut Connection) -> Result<T> + Send + 'static,
        T: Send + 'static,
    {
        let conn = Arc::clone(&self.conn);
        tokio::task::spawn_blocking(move || {
            let mut guard = conn
                .lock()
                .map_err(|_| anyhow!("la conexión a la base quedó inutilizable tras un error"))?;
            f(&mut guard)
        })
        .await?
    }

    pub async fn level(&self, guild: u64, user: u64) -> Result<Option<Level>> {
        let (g, u) = (to_db_id(guild)?, to_db_id(user)?);
        self.run(move |c| {
            Ok(c.query_row(
                "SELECT xp, level FROM levels WHERE guild_id = ?1 AND user_id = ?2",
                params![g, u],
                |r| {
                    Ok(Level {
                        xp: r.get(0)?,
                        level: r.get(1)?,
                    })
                },
            )
            .optional()?)
        })
        .await
    }

    pub async fn warns(&self, guild: u64, user: u64) -> Result<Vec<Warn>> {
        let (g, u) = (to_db_id(guild)?, to_db_id(user)?);
        self.run(move |c| {
            let mut stmt = c.prepare(
                "SELECT reason, issued_by, created_ms FROM warns
                 WHERE guild_id = ?1 AND user_id = ?2 ORDER BY id",
            )?;
            let filas = stmt.query_map(params![g, u], |r| {
                Ok(Warn {
                    reason: r.get(0)?,
                    issued_by: r.get(1)?,
                    created_ms: r.get(2)?,
                })
            })?;
            Ok(filas.collect::<rusqlite::Result<Vec<_>>>()?)
        })
        .await
    }

    pub async fn add_warn(&self, guild: u64, user: u64, aviso: Warn) -> Result<()> {
        let (g, u) = (to_db_id(guild)?, to_db_id(user)?);
        self.run(move |c| {
            c.execute(
                "INSERT INTO warns (guild_id, user_id, reason, issued_by, created_ms)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![g, u, aviso.reason, aviso.issued_by, aviso.created_ms],
            )?;
            Ok(())
        })
        .await
    }

    /// Suma XP de forma atómica. Devuelve el nuevo nivel si el miembro subió.
    pub async fn add_xp(&self, guild: u64, user: u64, cantidad: i64) -> Result<Option<i64>> {
        let (g, u) = (to_db_id(guild)?, to_db_id(user)?);
        self.run(move |c| {
            let tx = c.transaction()?;
            let actual = tx
                .query_row(
                    "SELECT xp, level FROM levels WHERE guild_id = ?1 AND user_id = ?2",
                    params![g, u],
                    |r| Ok(Level { xp: r.get(0)?, level: r.get(1)? }),
                )
                .optional()?
                .unwrap_or(Level { xp: 0, level: 1 });
            let (nuevo, subio) = crate::xp::aplicar_xp(actual, cantidad);
            tx.execute(
                "INSERT INTO levels (guild_id, user_id, xp, level) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT (guild_id, user_id) DO UPDATE SET xp = excluded.xp, level = excluded.level",
                params![g, u, nuevo.xp, nuevo.level],
            )?;
            tx.commit()?;
            Ok(subio.then_some(nuevo.level))
        })
        .await
    }

    /// Nivel y posición en el ranking del servidor (ordenado por nivel y XP).
    /// Un miembro sin registro aparece en nivel 1 con 0 XP, al final del ranking.
    pub async fn rank(&self, guild: u64, user: u64) -> Result<Rank> {
        let (g, u) = (to_db_id(guild)?, to_db_id(user)?);
        self.run(move |c| {
            let fila = c
                .query_row(
                    "SELECT xp, level FROM levels WHERE guild_id = ?1 AND user_id = ?2",
                    params![g, u],
                    |r| Ok(Level { xp: r.get(0)?, level: r.get(1)? }),
                )
                .optional()?;
            match fila {
                Some(nivel) => {
                    let por_encima: i64 = c.query_row(
                        "SELECT COUNT(*) FROM levels WHERE guild_id = ?1
                         AND (level > ?2 OR (level = ?2 AND xp > ?3))",
                        params![g, nivel.level, nivel.xp],
                        |r| r.get(0),
                    )?;
                    Ok(Rank { level: nivel, position: por_encima + 1 })
                }
                None => {
                    let total: i64 = c.query_row(
                        "SELECT COUNT(*) FROM levels WHERE guild_id = ?1",
                        params![g],
                        |r| r.get(0),
                    )?;
                    Ok(Rank { level: Level { xp: 0, level: 1 }, position: total + 1 })
                }
            }
        })
        .await
    }
}

fn to_db_id(id: u64) -> Result<i64> {
    i64::try_from(id).context("ID de Discord fuera de rango")
}

/// Aplica las migraciones pendientes en una sola transacción.
/// La importación de la base Python ocurre solo al crear una base nueva.
fn migrate(conn: &mut Connection, legacy: Option<&Path>) -> Result<()> {
    let version: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    let actual = MIGRACIONES.len() as i64;
    if version > actual {
        bail!("la base es de una versión más nueva del bot ({version})");
    }
    if version == actual {
        return Ok(());
    }

    let tx = conn.transaction()?;
    for (indice, sql) in MIGRACIONES.iter().enumerate().skip(version as usize) {
        tx.execute_batch(sql)?;
        if indice == 0 && version == 0 {
            if let Some(path) = legacy.filter(|p| p.exists()) {
                let report = legacy::import(&tx, path)?;
                info!(
                    economia = report.economy,
                    niveles = report.levels,
                    avisos = report.warns,
                    secciones = report.sections,
                    "base Python importada desde {}",
                    path.display()
                );
                for omitido in &report.skipped {
                    warn!("registro omitido durante la importación: {omitido}");
                }
            }
        }
        if indice == 1 {
            // Cooldowns y rachas: se leen de la copia de las secciones ya guardada.
            economia::importar_legacy(&tx)?;
        }
        if indice == 2 {
            moderacion::importar_legacy(&tx)?;
        }
        if indice == 3 {
            automod::importar_legacy(&tx)?;
        }
        if indice == 4 {
            bienvenida::importar_legacy(&tx)?;
        }
        if indice == 5 {
            tickets::importar_legacy(&tx)?;
        }
        tx.execute_batch(&format!("PRAGMA user_version = {}", indice + 1))?;
    }
    tx.commit()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn ruta_temporal(nombre: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!("vesper-test-{}-{nanos}-{nombre}", std::process::id()))
    }

    fn crear_legacy(path: &Path, payload: &str) {
        let c = Connection::open(path).unwrap();
        c.execute_batch(
            "CREATE TABLE vesper_state (
                id INTEGER PRIMARY KEY CHECK (id = 1),
                schema_version INTEGER NOT NULL,
                payload TEXT NOT NULL,
                updated_at REAL NOT NULL
            );",
        )
        .unwrap();
        c.execute(
            "INSERT INTO vesper_state (id, schema_version, payload, updated_at) VALUES (1, 1, ?1, 0)",
            params![payload],
        )
        .unwrap();
    }

    #[tokio::test]
    async fn importa_la_base_python_una_sola_vez() {
        let legacy = ruta_temporal("legacy.sqlite3");
        crear_legacy(
            &legacy,
            r#"{"economy":{"1_2":52},
                "levels":{"1_2":{"xp":10,"level":1}},
                "warns":{"1_2":[{"razon":"spam","por":"AutoMod","fecha":123}]},
                "afk":{"1_9":"ausente"}}"#,
        );
        let nueva = ruta_temporal("vesper.sqlite3");

        let db = Database::open(nueva.clone(), Some(legacy.clone())).await.unwrap();
        assert_eq!(db.level(1, 2).await.unwrap(), Some(Level { xp: 10, level: 1 }));
        assert_eq!(db.level(1, 3).await.unwrap(), None);

        let avisos = db.warns(1, 2).await.unwrap();
        assert_eq!(avisos.len(), 1);
        assert_eq!(avisos[0].reason.as_deref(), Some("spam"));
        assert_eq!(avisos[0].issued_by.as_deref(), Some("AutoMod"));

        db.add_warn(
            1,
            2,
            Warn {
                reason: Some("prueba".into()),
                issued_by: None,
                created_ms: Some(456),
            },
        )
        .await
        .unwrap();
        drop(db);

        // Reabrir no debe volver a importar: el aviso añadido se conserva y no se duplica.
        let db = Database::open(nueva, Some(legacy)).await.unwrap();
        assert_eq!(db.warns(1, 2).await.unwrap().len(), 2);
    }

    #[tokio::test]
    async fn base_nueva_sin_legado_arranca_vacia() {
        let db = Database::open(ruta_temporal("solo.sqlite3"), None).await.unwrap();
        assert_eq!(db.level(5, 6).await.unwrap(), None);
        assert!(db.warns(5, 6).await.unwrap().is_empty());
    }
}

#[cfg(test)]
mod tests_xp {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[tokio::test]
    async fn add_xp_sube_de_nivel_y_rank_ordena() {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let ruta = std::env::temp_dir().join(format!("vesper-xp-{}-{nanos}.sqlite3", std::process::id()));
        let db = Database::open(ruta, None).await.unwrap();

        assert_eq!(db.add_xp(1, 10, 100).await.unwrap(), Some(2));
        assert_eq!(db.add_xp(1, 10, 10).await.unwrap(), None);
        assert_eq!(db.add_xp(1, 20, 30).await.unwrap(), None);

        let r = db.rank(1, 10).await.unwrap();
        assert_eq!(r.level, Level { xp: 10, level: 2 });
        assert_eq!(r.position, 1);
        assert_eq!(db.rank(1, 20).await.unwrap().position, 2);

        // Sin registro: nivel 1, 0 XP y al final del ranking.
        let nuevo = db.rank(1, 99).await.unwrap();
        assert_eq!(nuevo.level, Level { xp: 0, level: 1 });
        assert_eq!(nuevo.position, 3);
    }
}
