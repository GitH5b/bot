//! Sorteos: sorteos, participantes y ganadores.

use anyhow::Result;
use rusqlite::{params, OptionalExtension, Row};

use super::{to_db_id, Database};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sorteo {
    pub id: i64,
    pub guild: u64,
    pub canal: u64,
    pub mensaje: Option<u64>,
    pub host: u64,
    pub premio: String,
    pub ganadores: i64,
    pub termina: i64,
    pub terminado: bool,
}

const COLUMNAS: &str = "id, guild_id, channel_id, message_id, host_id, prize, winners, ends_at, ended";

fn fila_sorteo(r: &Row) -> rusqlite::Result<Sorteo> {
    Ok(Sorteo {
        id: r.get(0)?,
        guild: r.get::<_, i64>(1)? as u64,
        canal: r.get::<_, i64>(2)? as u64,
        mensaje: r.get::<_, Option<i64>>(3)?.map(|v| v as u64),
        host: r.get::<_, i64>(4)? as u64,
        premio: r.get(5)?,
        ganadores: r.get(6)?,
        termina: r.get(7)?,
        terminado: r.get::<_, i64>(8)? != 0,
    })
}

impl Database {
    pub async fn crear_sorteo(
        &self,
        guild: u64,
        canal: u64,
        host: u64,
        premio: String,
        ganadores: i64,
        termina: i64,
        mensaje: u64,
    ) -> Result<i64> {
        let (g, c, h, m) = (to_db_id(guild)?, to_db_id(canal)?, to_db_id(host)?, to_db_id(mensaje)?);
        self.run(move |conn| {
            conn.execute(
                "INSERT INTO giveaways (guild_id, channel_id, message_id, host_id, prize, winners, ends_at, ended)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 0)",
                params![g, c, m, h, premio, ganadores, termina],
            )?;
            Ok(conn.last_insert_rowid())
        })
        .await
    }

    pub async fn sorteo_por_mensaje(&self, mensaje: u64) -> Result<Option<Sorteo>> {
        let m = to_db_id(mensaje)?;
        self.run(move |conn| {
            let sql = format!("SELECT {COLUMNAS} FROM giveaways WHERE message_id = ?1");
            Ok(conn.query_row(&sql, params![m], fila_sorteo).optional()?)
        })
        .await
    }

    pub async fn sorteos_activos(&self, guild: u64) -> Result<i64> {
        let g = to_db_id(guild)?;
        self.run(move |conn| {
            Ok(conn.query_row(
                "SELECT COUNT(*) FROM giveaways WHERE guild_id = ?1 AND ended = 0",
                params![g],
                |r| r.get(0),
            )?)
        })
        .await
    }

    /// Alterna la participación. Devuelve `true` si ahora participa.
    pub async fn alternar_participacion(&self, sorteo: i64, usuario: u64) -> Result<bool> {
        let u = to_db_id(usuario)?;
        self.run(move |conn| {
            let tx = conn.transaction()?;
            let ya: i64 = tx.query_row(
                "SELECT COUNT(*) FROM giveaway_entries WHERE giveaway_id = ?1 AND user_id = ?2",
                params![sorteo, u],
                |r| r.get(0),
            )?;
            let participa = if ya > 0 {
                tx.execute(
                    "DELETE FROM giveaway_entries WHERE giveaway_id = ?1 AND user_id = ?2",
                    params![sorteo, u],
                )?;
                false
            } else {
                tx.execute(
                    "INSERT INTO giveaway_entries (giveaway_id, user_id) VALUES (?1, ?2)",
                    params![sorteo, u],
                )?;
                true
            };
            tx.commit()?;
            Ok(participa)
        })
        .await
    }

    pub async fn participantes(&self, sorteo: i64) -> Result<Vec<u64>> {
        self.run(move |conn| {
            let mut stmt = conn.prepare("SELECT user_id FROM giveaway_entries WHERE giveaway_id = ?1")?;
            let filas = stmt.query_map(params![sorteo], |r| Ok(r.get::<_, i64>(0)? as u64))?;
            Ok(filas.collect::<rusqlite::Result<Vec<_>>>()?)
        })
        .await
    }

    pub async fn ganadores(&self, sorteo: i64) -> Result<Vec<u64>> {
        self.run(move |conn| {
            let mut stmt = conn.prepare(
                "SELECT user_id FROM giveaway_winners WHERE giveaway_id = ?1 ORDER BY position",
            )?;
            let filas = stmt.query_map(params![sorteo], |r| Ok(r.get::<_, i64>(0)? as u64))?;
            Ok(filas.collect::<rusqlite::Result<Vec<_>>>()?)
        })
        .await
    }

    /// Guarda la lista de ganadores tal cual (la usa el cierre).
    pub async fn guardar_ganadores(&self, sorteo: i64, usuarios: Vec<u64>) -> Result<()> {
        let convertidos: Vec<i64> = usuarios.iter().map(|u| to_db_id(*u)).collect::<Result<_>>()?;
        self.run(move |conn| {
            let tx = conn.transaction()?;
            tx.execute("DELETE FROM giveaway_winners WHERE giveaway_id = ?1", params![sorteo])?;
            for (pos, u) in convertidos.iter().enumerate() {
                tx.execute(
                    "INSERT INTO giveaway_winners (giveaway_id, user_id, position) VALUES (?1, ?2, ?3)",
                    params![sorteo, u, pos as i64],
                )?;
            }
            tx.commit()?;
            Ok(())
        })
        .await
    }

    pub async fn anadir_ganador(&self, sorteo: i64, usuario: u64) -> Result<()> {
        let u = to_db_id(usuario)?;
        self.run(move |conn| {
            conn.execute(
                "INSERT INTO giveaway_winners (giveaway_id, user_id, position)
                 VALUES (?1, ?2, (SELECT COUNT(*) FROM giveaway_winners WHERE giveaway_id = ?1))",
                params![sorteo, u],
            )?;
            Ok(())
        })
        .await
    }

    /// Marca el sorteo como terminado. Devuelve `false` si ya lo estaba (evita cerrarlo dos veces).
    pub async fn marcar_terminado(&self, sorteo: i64, ahora: i64) -> Result<bool> {
        self.run(move |conn| {
            let cambios = conn.execute(
                "UPDATE giveaways SET ended = 1, ended_at = ?2 WHERE id = ?1 AND ended = 0",
                params![sorteo, ahora],
            )?;
            Ok(cambios == 1)
        })
        .await
    }

    pub async fn sorteos_vencidos(&self, ahora: i64) -> Result<Vec<Sorteo>> {
        self.run(move |conn| {
            let sql = format!(
                "SELECT {COLUMNAS} FROM giveaways WHERE ended = 0 AND ends_at <= ?1 AND message_id IS NOT NULL"
            );
            let mut stmt = conn.prepare(&sql)?;
            let filas = stmt.query_map(params![ahora], fila_sorteo)?;
            Ok(filas.collect::<rusqlite::Result<Vec<_>>>()?)
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    async fn base_temporal() -> Database {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let ruta = std::env::temp_dir().join(format!("vesper-gw-{}-{nanos}.sqlite3", std::process::id()));
        Database::open(ruta, None).await.unwrap()
    }

    #[tokio::test]
    async fn participar_alterna_y_el_cierre_ocurre_una_vez() {
        let db = base_temporal().await;
        let id = db.crear_sorteo(1, 10, 99, "Nitro".into(), 1, 5_000, 777).await.unwrap();
        assert_eq!(db.sorteo_por_mensaje(777).await.unwrap().unwrap().premio, "Nitro");

        assert!(db.alternar_participacion(id, 5).await.unwrap());
        assert!(db.alternar_participacion(id, 6).await.unwrap());
        assert!(!db.alternar_participacion(id, 5).await.unwrap());
        assert_eq!(db.participantes(id).await.unwrap(), vec![6]);

        assert!(db.marcar_terminado(id, 6_000).await.unwrap());
        assert!(!db.marcar_terminado(id, 7_000).await.unwrap()); // segunda vez: no cambia nada
        assert!(db.sorteos_vencidos(9_999_999).await.unwrap().is_empty());
        assert_eq!(db.sorteos_activos(1).await.unwrap(), 0);
    }

    #[tokio::test]
    async fn guarda_ganadores_y_permite_reroll() {
        let db = base_temporal().await;
        let id = db.crear_sorteo(1, 10, 99, "Juego".into(), 2, 1_000, 888).await.unwrap();
        db.guardar_ganadores(id, vec![3, 4]).await.unwrap();
        db.anadir_ganador(id, 9).await.unwrap();
        assert_eq!(db.ganadores(id).await.unwrap(), vec![3, 4, 9]);
    }
}
