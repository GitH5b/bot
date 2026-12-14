//! Recordatorios, roles por reacción, starboard y canales de log.

use anyhow::Result;
use rusqlite::{params, OptionalExtension};

use super::{to_db_id, Database};

#[derive(Debug, Clone)]
pub struct Recordatorio {
    pub id: i64,
    pub user_id: u64,
    pub channel_id: u64,
    pub texto: String,
    pub due_ms: i64,
}

#[derive(Debug, Clone, Copy)]
pub struct ConfigStarboard {
    pub canal: u64,
    pub minimo: i64,
}

impl Database {
    // ---------- recordatorios ----------

    pub async fn crear_recordatorio(&self, user: u64, canal: u64, texto: String, due_ms: i64) -> Result<i64> {
        let (u, ch) = (to_db_id(user)?, to_db_id(canal)?);
        self.run(move |c| {
            c.execute(
                "INSERT INTO reminders (user_id, channel_id, texto, due_ms) VALUES (?1, ?2, ?3, ?4)",
                params![u, ch, texto, due_ms],
            )?;
            Ok(c.last_insert_rowid())
        })
        .await
    }

    pub async fn contar_recordatorios(&self, user: u64) -> Result<i64> {
        let u = to_db_id(user)?;
        self.run(move |c| {
            Ok(c.query_row("SELECT COUNT(*) FROM reminders WHERE user_id = ?1", params![u], |r| r.get(0))?)
        })
        .await
    }

    pub async fn recordatorios_de(&self, user: u64) -> Result<Vec<Recordatorio>> {
        let u = to_db_id(user)?;
        self.run(move |c| {
            let mut s = c.prepare(
                "SELECT id, user_id, channel_id, texto, due_ms FROM reminders WHERE user_id = ?1 ORDER BY due_ms",
            )?;
            let filas = s.query_map(params![u], fila_recordatorio)?;
            Ok(filas.collect::<rusqlite::Result<Vec<_>>>()?)
        })
        .await
    }

    pub async fn recordatorios_vencidos(&self, ahora: i64) -> Result<Vec<Recordatorio>> {
        self.run(move |c| {
            let mut s = c.prepare(
                "SELECT id, user_id, channel_id, texto, due_ms FROM reminders WHERE due_ms <= ?1 ORDER BY due_ms",
            )?;
            let filas = s.query_map(params![ahora], fila_recordatorio)?;
            Ok(filas.collect::<rusqlite::Result<Vec<_>>>()?)
        })
        .await
    }

    /// Borra un recordatorio; con `user` solo si le pertenece. Devuelve si existía.
    pub async fn borrar_recordatorio(&self, id: i64, user: Option<u64>) -> Result<bool> {
        let u = user.map(to_db_id).transpose()?;
        self.run(move |c| {
            let n = match u {
                Some(u) => c.execute("DELETE FROM reminders WHERE id = ?1 AND user_id = ?2", params![id, u])?,
                None => c.execute("DELETE FROM reminders WHERE id = ?1", params![id])?,
            };
            Ok(n > 0)
        })
        .await
    }

    // ---------- roles por reacción ----------

    pub async fn fijar_rol_reaccion(&self, guild: u64, mensaje: u64, emoji: String, rol: u64) -> Result<()> {
        let (g, m, r) = (to_db_id(guild)?, to_db_id(mensaje)?, to_db_id(rol)?);
        self.run(move |c| {
            c.execute(
                "INSERT INTO reaction_roles (guild_id, message_id, emoji, role_id) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT (message_id, emoji) DO UPDATE SET role_id = excluded.role_id",
                params![g, m, emoji, r],
            )?;
            Ok(())
        })
        .await
    }

    pub async fn rol_reaccion(&self, mensaje: u64, emoji: String) -> Result<Option<u64>> {
        let m = to_db_id(mensaje)?;
        self.run(move |c| {
            Ok(c.query_row(
                "SELECT role_id FROM reaction_roles WHERE message_id = ?1 AND emoji = ?2",
                params![m, emoji],
                |r| r.get::<_, i64>(0),
            )
            .optional()?
            .map(|v| v as u64))
        })
        .await
    }

    pub async fn borrar_rol_reaccion(&self, mensaje: u64, emoji: String) -> Result<bool> {
        let m = to_db_id(mensaje)?;
        self.run(move |c| {
            Ok(c.execute(
                "DELETE FROM reaction_roles WHERE message_id = ?1 AND emoji = ?2",
                params![m, emoji],
            )? > 0)
        })
        .await
    }

    pub async fn roles_reaccion_de(&self, guild: u64) -> Result<Vec<(u64, String, u64)>> {
        let g = to_db_id(guild)?;
        self.run(move |c| {
            let mut s = c.prepare(
                "SELECT message_id, emoji, role_id FROM reaction_roles WHERE guild_id = ?1 ORDER BY message_id",
            )?;
            let filas = s.query_map(params![g], |r| {
                Ok((r.get::<_, i64>(0)? as u64, r.get::<_, String>(1)?, r.get::<_, i64>(2)? as u64))
            })?;
            Ok(filas.collect::<rusqlite::Result<Vec<_>>>()?)
        })
        .await
    }

    // ---------- starboard ----------

    pub async fn fijar_starboard(&self, guild: u64, canal: u64, minimo: i64) -> Result<()> {
        let (g, ch) = (to_db_id(guild)?, to_db_id(canal)?);
        self.run(move |c| {
            c.execute(
                "INSERT INTO starboard_config (guild_id, channel_id, minimo) VALUES (?1, ?2, ?3)
                 ON CONFLICT (guild_id) DO UPDATE SET channel_id = excluded.channel_id, minimo = excluded.minimo",
                params![g, ch, minimo],
            )?;
            Ok(())
        })
        .await
    }

    pub async fn config_starboard(&self, guild: u64) -> Result<Option<ConfigStarboard>> {
        let g = to_db_id(guild)?;
        self.run(move |c| {
            Ok(c.query_row(
                "SELECT channel_id, minimo FROM starboard_config WHERE guild_id = ?1",
                params![g],
                |r| Ok(ConfigStarboard { canal: r.get::<_, i64>(0)? as u64, minimo: r.get(1)? }),
            )
            .optional()?)
        })
        .await
    }

    pub async fn post_starboard(&self, origen: u64) -> Result<Option<u64>> {
        let o = to_db_id(origen)?;
        self.run(move |c| {
            Ok(c.query_row(
                "SELECT post_id FROM starboard_posts WHERE source_id = ?1",
                params![o],
                |r| r.get::<_, i64>(0),
            )
            .optional()?
            .map(|v| v as u64))
        })
        .await
    }

    pub async fn guardar_post_starboard(&self, origen: u64, post: u64) -> Result<()> {
        let (o, p) = (to_db_id(origen)?, to_db_id(post)?);
        self.run(move |c| {
            c.execute(
                "INSERT OR REPLACE INTO starboard_posts (source_id, post_id) VALUES (?1, ?2)",
                params![o, p],
            )?;
            Ok(())
        })
        .await
    }

    // ---------- canales de log ----------

    pub async fn fijar_canal_log(&self, guild: u64, categoria: &str, canal: u64) -> Result<()> {
        let (g, ch) = (to_db_id(guild)?, to_db_id(canal)?);
        let categoria = categoria.to_string();
        self.run(move |c| {
            c.execute(
                "INSERT INTO log_channels (guild_id, category, channel_id) VALUES (?1, ?2, ?3)
                 ON CONFLICT (guild_id, category) DO UPDATE SET channel_id = excluded.channel_id",
                params![g, categoria, ch],
            )?;
            Ok(())
        })
        .await
    }
}

fn fila_recordatorio(r: &rusqlite::Row<'_>) -> rusqlite::Result<Recordatorio> {
    Ok(Recordatorio {
        id: r.get(0)?,
        user_id: r.get::<_, i64>(1)? as u64,
        channel_id: r.get::<_, i64>(2)? as u64,
        texto: r.get(3)?,
        due_ms: r.get(4)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn recordatorios_y_starboard() {
        let ruta = std::env::temp_dir().join(format!("vesper-extras-{}.sqlite3", std::process::id()));
        let _ = std::fs::remove_file(&ruta);
        let db = Database::open(ruta, None).await.unwrap();

        let id = db.crear_recordatorio(1, 2, "pan".into(), 100).await.unwrap();
        assert_eq!(db.recordatorios_vencidos(50).await.unwrap().len(), 0);
        assert_eq!(db.recordatorios_vencidos(150).await.unwrap().len(), 1);
        assert!(!db.borrar_recordatorio(id, Some(9)).await.unwrap());
        assert!(db.borrar_recordatorio(id, Some(1)).await.unwrap());

        db.fijar_rol_reaccion(1, 10, "🎮".into(), 77).await.unwrap();
        assert_eq!(db.rol_reaccion(10, "🎮".into()).await.unwrap(), Some(77));
        assert_eq!(db.rol_reaccion(10, "x".into()).await.unwrap(), None);

        db.fijar_starboard(1, 5, 3).await.unwrap();
        assert_eq!(db.config_starboard(1).await.unwrap().unwrap().minimo, 3);
        assert_eq!(db.post_starboard(8).await.unwrap(), None);
        db.guardar_post_starboard(8, 9).await.unwrap();
        assert_eq!(db.post_starboard(8).await.unwrap(), Some(9));
    }
}
