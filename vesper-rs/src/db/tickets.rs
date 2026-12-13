//! Tickets abiertos y configuración de staff/categoría por servidor.

use anyhow::Result;
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::Value;

use super::{to_db_id, Database};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ConfigTickets {
    pub rol_staff: Option<u64>,
    pub categoria: Option<u64>,
}

impl Database {
    pub async fn ticket_owner(&self, canal: u64) -> Result<Option<u64>> {
        let c = to_db_id(canal)?;
        self.run(move |conn| {
            Ok(conn
                .query_row("SELECT owner_id FROM tickets WHERE channel_id = ?1", params![c], |r| {
                    r.get::<_, i64>(0)
                })
                .optional()?
                .map(|v| v as u64))
        })
        .await
    }

    /// Canal de ticket abierto por un usuario en el servidor, si lo hay.
    pub async fn ticket_de_usuario(&self, guild: u64, user: u64) -> Result<Option<u64>> {
        let (g, u) = (to_db_id(guild)?, to_db_id(user)?);
        self.run(move |conn| {
            Ok(conn
                .query_row(
                    "SELECT channel_id FROM tickets WHERE guild_id = ?1 AND owner_id = ?2 LIMIT 1",
                    params![g, u],
                    |r| r.get::<_, i64>(0),
                )
                .optional()?
                .map(|v| v as u64))
        })
        .await
    }

    pub async fn contar_tickets(&self, guild: u64) -> Result<i64> {
        let g = to_db_id(guild)?;
        self.run(move |conn| {
            Ok(conn.query_row("SELECT COUNT(*) FROM tickets WHERE guild_id = ?1", params![g], |r| r.get(0))?)
        })
        .await
    }

    pub async fn registrar_ticket(&self, guild: u64, canal: u64, owner: u64) -> Result<()> {
        let (g, c, o) = (to_db_id(guild)?, to_db_id(canal)?, to_db_id(owner)?);
        self.run(move |conn| {
            conn.execute(
                "INSERT INTO tickets (channel_id, guild_id, owner_id) VALUES (?1, ?2, ?3)
                 ON CONFLICT (channel_id) DO UPDATE SET owner_id = excluded.owner_id",
                params![c, g, o],
            )?;
            Ok(())
        })
        .await
    }

    pub async fn borrar_ticket(&self, canal: u64) -> Result<()> {
        let c = to_db_id(canal)?;
        self.run(move |conn| {
            conn.execute("DELETE FROM tickets WHERE channel_id = ?1", params![c])?;
            Ok(())
        })
        .await
    }

    pub async fn config_tickets(&self, guild: u64) -> Result<ConfigTickets> {
        let g = to_db_id(guild)?;
        self.run(move |conn| {
            let fila: Option<(Option<i64>, Option<i64>)> = conn
                .query_row(
                    "SELECT staff_role_id, category_id FROM ticket_config WHERE guild_id = ?1",
                    params![g],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?;
            Ok(fila
                .map(|(s, c)| ConfigTickets {
                    rol_staff: s.map(|v| v as u64),
                    categoria: c.map(|v| v as u64),
                })
                .unwrap_or_default())
        })
        .await
    }

    /// Cambia solo los campos que se pasan (`Some`); los `None` conservan su valor.
    pub async fn fijar_config_tickets(
        &self,
        guild: u64,
        rol_staff: Option<u64>,
        categoria: Option<u64>,
    ) -> Result<()> {
        let g = to_db_id(guild)?;
        let rol = rol_staff.map(to_db_id).transpose()?;
        let cat = categoria.map(to_db_id).transpose()?;
        self.run(move |conn| {
            conn.execute(
                "INSERT INTO ticket_config (guild_id, staff_role_id, category_id) VALUES (?1, ?2, ?3)
                 ON CONFLICT (guild_id) DO UPDATE SET
                    staff_role_id = COALESCE(excluded.staff_role_id, staff_role_id),
                    category_id   = COALESCE(excluded.category_id, category_id)",
                params![g, rol, cat],
            )?;
            Ok(())
        })
        .await
    }
}

/// Importa `ticketConfig` (servidor -> staff y categoría). Los tickets abiertos no se importan:
/// en Python no guardan el servidor, y son estado de ejecución, no configuración.
pub(super) fn importar_legacy(c: &Connection) -> Result<()> {
    if let Some(json) = seccion(c, "ticketConfig")? {
        if let Value::Object(mapa) = serde_json::from_str::<Value>(&json)? {
            for (guild, cfg) in mapa {
                let Ok(g) = guild.parse::<i64>() else {
                    continue;
                };
                let rol = cfg.get("staffRoleId").and_then(id_json);
                let cat = cfg.get("categoryId").and_then(id_json);
                if rol.is_none() && cat.is_none() {
                    continue;
                }
                c.execute(
                    "INSERT OR REPLACE INTO ticket_config (guild_id, staff_role_id, category_id) VALUES (?1, ?2, ?3)",
                    params![g, rol, cat],
                )?;
            }
        }
    }
    Ok(())
}

fn seccion(c: &Connection, nombre: &str) -> Result<Option<String>> {
    Ok(c.query_row(
        "SELECT json FROM legacy_sections WHERE name = ?1",
        params![nombre],
        |r| r.get::<_, String>(0),
    )
    .optional()?)
}

fn id_json(v: &Value) -> Option<i64> {
    match v {
        Value::Number(n) => n.as_i64(),
        Value::String(s) => s.parse::<i64>().ok(),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[tokio::test]
    async fn registra_busca_y_borra_tickets() {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let ruta = std::env::temp_dir().join(format!("vesper-tk-{}-{nanos}.sqlite3", std::process::id()));
        let db = Database::open(ruta, None).await.unwrap();
        db.registrar_ticket(1, 100, 7).await.unwrap();
        db.registrar_ticket(1, 101, 8).await.unwrap();
        assert_eq!(db.ticket_owner(100).await.unwrap(), Some(7));
        assert_eq!(db.ticket_de_usuario(1, 8).await.unwrap(), Some(101));
        assert_eq!(db.contar_tickets(1).await.unwrap(), 2);
        db.borrar_ticket(100).await.unwrap();
        assert_eq!(db.ticket_owner(100).await.unwrap(), None);
        assert_eq!(db.contar_tickets(1).await.unwrap(), 1);
    }

    #[tokio::test]
    async fn la_configuracion_cambia_solo_los_campos_indicados() {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let ruta = std::env::temp_dir().join(format!("vesper-tkc-{}-{nanos}.sqlite3", std::process::id()));
        let db = Database::open(ruta, None).await.unwrap();
        db.fijar_config_tickets(1, Some(50), Some(60)).await.unwrap();
        db.fijar_config_tickets(1, None, Some(61)).await.unwrap();
        let cfg = db.config_tickets(1).await.unwrap();
        assert_eq!(cfg, ConfigTickets { rol_staff: Some(50), categoria: Some(61) });
    }
}
