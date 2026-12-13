//! Avisos (warns) y canales de log de moderación.

use anyhow::Result;
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::Value;

use super::{to_db_id, Database};

impl Database {
    /// Quita el aviso número `numero` (1 = el más antiguo). Devuelve cuántos quedan,
    /// o `None` si no existe ese número.
    pub async fn borrar_warn(&self, guild: u64, user: u64, numero: i64) -> Result<Option<i64>> {
        let (g, u) = (to_db_id(guild)?, to_db_id(user)?);
        self.run(move |c| {
            if numero < 1 {
                return Ok(None);
            }
            let tx = c.transaction()?;
            let id: Option<i64> = tx
                .query_row(
                    "SELECT id FROM warns WHERE guild_id = ?1 AND user_id = ?2
                     ORDER BY id LIMIT 1 OFFSET ?3",
                    params![g, u, numero - 1],
                    |r| r.get(0),
                )
                .optional()?;
            let Some(id) = id else {
                return Ok(None);
            };
            tx.execute("DELETE FROM warns WHERE id = ?1", params![id])?;
            let quedan: i64 = tx.query_row(
                "SELECT COUNT(*) FROM warns WHERE guild_id = ?1 AND user_id = ?2",
                params![g, u],
                |r| r.get(0),
            )?;
            tx.commit()?;
            Ok(Some(quedan))
        })
        .await
    }

    /// Borra todos los avisos de un miembro. Devuelve cuántos había.
    pub async fn borrar_warns(&self, guild: u64, user: u64) -> Result<i64> {
        let (g, u) = (to_db_id(guild)?, to_db_id(user)?);
        self.run(move |c| {
            let borrados = c.execute(
                "DELETE FROM warns WHERE guild_id = ?1 AND user_id = ?2",
                params![g, u],
            )?;
            Ok(borrados as i64)
        })
        .await
    }

    /// Canal de logs para una categoría (`moderacion`, `mensajes`...), con el canal
    /// general del servidor (`*`) como respaldo.
    pub async fn canal_log(&self, guild: u64, categoria: &str) -> Result<Option<u64>> {
        let g = to_db_id(guild)?;
        let categoria = categoria.to_string();
        self.run(move |c| {
            Ok(c.query_row(
                "SELECT channel_id FROM log_channels
                 WHERE guild_id = ?1 AND category IN (?2, '*')
                 ORDER BY (category = '*') ASC LIMIT 1",
                params![g, categoria],
                |r| r.get::<_, i64>(0),
            )
            .optional()?
            .map(|id| id as u64))
        })
        .await
    }
}

/// Importa los canales de log de la base Python (`logChannels` y `logs`).
pub(super) fn importar_legacy(c: &Connection) -> Result<()> {
    if let Some(json) = seccion_legacy(c, "logChannels")? {
        if let Value::Object(por_servidor) = serde_json::from_str::<Value>(&json)? {
            for (guild, categorias) in por_servidor {
                let (Some(g), Value::Object(categorias)) = (guild.parse::<i64>().ok(), categorias) else {
                    continue;
                };
                for (categoria, canal) in categorias {
                    if let Some(id) = id_desde_json(&canal) {
                        insertar_log(c, g, &categoria, id)?;
                    }
                }
            }
        }
    }
    if let Some(json) = seccion_legacy(c, "logs")? {
        if let Value::Object(por_servidor) = serde_json::from_str::<Value>(&json)? {
            for (guild, canal) in por_servidor {
                let (Ok(g), Some(id)) = (guild.parse::<i64>(), id_desde_json(&canal)) else {
                    continue;
                };
                // Un canal de log general no pisa a uno específico ya importado.
                insertar_log_si_no_existe(c, g, "*", id)?;
            }
        }
    }
    Ok(())
}

fn insertar_log(c: &Connection, g: i64, categoria: &str, id: i64) -> Result<()> {
    c.execute(
        "INSERT OR REPLACE INTO log_channels (guild_id, category, channel_id) VALUES (?1, ?2, ?3)",
        params![g, categoria, id],
    )?;
    Ok(())
}

fn insertar_log_si_no_existe(c: &Connection, g: i64, categoria: &str, id: i64) -> Result<()> {
    c.execute(
        "INSERT OR IGNORE INTO log_channels (guild_id, category, channel_id) VALUES (?1, ?2, ?3)",
        params![g, categoria, id],
    )?;
    Ok(())
}

/// Los IDs de Discord pueden venir como texto o como número.
fn id_desde_json(v: &Value) -> Option<i64> {
    match v {
        Value::Number(n) => n.as_i64(),
        Value::String(s) => s.parse::<i64>().ok(),
        _ => None,
    }
}

fn seccion_legacy(c: &Connection, nombre: &str) -> Result<Option<String>> {
    Ok(c.query_row(
        "SELECT json FROM legacy_sections WHERE name = ?1",
        params![nombre],
        |r| r.get::<_, String>(0),
    )
    .optional()?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Warn;
    use std::time::{SystemTime, UNIX_EPOCH};

    async fn base_temporal() -> Database {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let ruta = std::env::temp_dir().join(format!("vesper-mod-{}-{nanos}.sqlite3", std::process::id()));
        Database::open(ruta, None).await.unwrap()
    }

    fn aviso(texto: &str) -> Warn {
        Warn { reason: Some(texto.into()), issued_by: Some("mod".into()), created_ms: Some(1) }
    }

    #[tokio::test]
    async fn borrar_avisos_por_numero_y_todos() {
        let db = base_temporal().await;
        for t in ["uno", "dos", "tres"] {
            db.add_warn(1, 2, aviso(t)).await.unwrap();
        }
        assert_eq!(db.borrar_warn(1, 2, 2).await.unwrap(), Some(2));
        let quedan = db.warns(1, 2).await.unwrap();
        assert_eq!(quedan[0].reason.as_deref(), Some("uno"));
        assert_eq!(quedan[1].reason.as_deref(), Some("tres"));
        assert_eq!(db.borrar_warn(1, 2, 9).await.unwrap(), None);
        assert_eq!(db.borrar_warn(1, 2, 0).await.unwrap(), None);
        assert_eq!(db.borrar_warns(1, 2).await.unwrap(), 2);
        assert!(db.warns(1, 2).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn canal_de_log_usa_categoria_y_respaldo() {
        let db = base_temporal().await;
        db.run(|c| {
            c.execute("INSERT INTO log_channels VALUES (1, '*', 500)", [])?;
            c.execute("INSERT INTO log_channels VALUES (1, 'moderacion', 600)", [])?;
            Ok(())
        })
        .await
        .unwrap();
        assert_eq!(db.canal_log(1, "moderacion").await.unwrap(), Some(600));
        assert_eq!(db.canal_log(1, "mensajes").await.unwrap(), Some(500));
        assert_eq!(db.canal_log(2, "moderacion").await.unwrap(), None);
    }

    #[test]
    fn importa_logs_de_la_base_python() {
        let c = Connection::open_in_memory().unwrap();
        c.execute_batch(
            "CREATE TABLE log_channels (guild_id INTEGER NOT NULL, category TEXT NOT NULL,
                channel_id INTEGER NOT NULL, PRIMARY KEY (guild_id, category));
             CREATE TABLE legacy_sections (name TEXT PRIMARY KEY, json TEXT NOT NULL);
             INSERT INTO legacy_sections VALUES ('logChannels',
                '{\"1\": {\"moderacion\": \"600\", \"voz\": 700}}');
             INSERT INTO legacy_sections VALUES ('logs', '{\"1\": \"500\", \"2\": \"900\"}');",
        )
        .unwrap();
        importar_legacy(&c).unwrap();
        let moderacion: i64 = c
            .query_row("SELECT channel_id FROM log_channels WHERE guild_id=1 AND category='moderacion'", [], |r| r.get(0))
            .unwrap();
        let general: i64 = c
            .query_row("SELECT channel_id FROM log_channels WHERE guild_id=1 AND category='*'", [], |r| r.get(0))
            .unwrap();
        let voz: i64 = c
            .query_row("SELECT channel_id FROM log_channels WHERE guild_id=1 AND category='voz'", [], |r| r.get(0))
            .unwrap();
        assert_eq!((moderacion, general, voz), (600, 500, 700));
    }
}
