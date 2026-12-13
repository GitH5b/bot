//! Canales y roles de bienvenida, despedida y autorol (una fila por servidor y clave).

use anyhow::Result;
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::Value;

use super::{to_db_id, Database};

impl Database {
    /// Valor guardado para una clave (`welcome`, `goodbye` o `autorole`).
    pub async fn canal_de(&self, guild: u64, clave: &str) -> Result<Option<u64>> {
        let g = to_db_id(guild)?;
        let clave = clave.to_string();
        self.run(move |c| {
            Ok(c.query_row(
                "SELECT valor FROM guild_ids WHERE guild_id = ?1 AND clave = ?2",
                params![g, clave],
                |r| r.get::<_, i64>(0),
            )
            .optional()?
            .map(|v| v as u64))
        })
        .await
    }

    pub async fn fijar_canal_de(&self, guild: u64, clave: &str, id: u64) -> Result<()> {
        let g = to_db_id(guild)?;
        let v = to_db_id(id)?;
        let clave = clave.to_string();
        self.run(move |c| {
            c.execute(
                "INSERT INTO guild_ids (guild_id, clave, valor) VALUES (?1, ?2, ?3)
                 ON CONFLICT (guild_id, clave) DO UPDATE SET valor = excluded.valor",
                params![g, clave, v],
            )?;
            Ok(())
        })
        .await
    }
}

/// Importa `welcome`, `goodbye` y `autorole` de la base Python (guild -> ID como texto).
pub(super) fn importar_legacy(c: &Connection) -> Result<()> {
    for clave in ["welcome", "goodbye", "autorole"] {
        let json: Option<String> = c
            .query_row(
                "SELECT json FROM legacy_sections WHERE name = ?1",
                params![clave],
                |r| r.get(0),
            )
            .optional()?;
        let Some(json) = json else {
            continue;
        };
        if let Value::Object(mapa) = serde_json::from_str::<Value>(&json)? {
            for (guild, valor) in mapa {
                let (Ok(g), Some(v)) = (guild.parse::<i64>(), id_desde_json(&valor)) else {
                    continue;
                };
                c.execute(
                    "INSERT OR REPLACE INTO guild_ids (guild_id, clave, valor) VALUES (?1, ?2, ?3)",
                    params![g, clave, v],
                )?;
            }
        }
    }
    Ok(())
}

fn id_desde_json(v: &Value) -> Option<i64> {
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
    async fn guarda_y_lee_canales_y_roles() {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let ruta = std::env::temp_dir().join(format!("vesper-bien-{}-{nanos}.sqlite3", std::process::id()));
        let db = Database::open(ruta, None).await.unwrap();
        assert_eq!(db.canal_de(1, "welcome").await.unwrap(), None);
        db.fijar_canal_de(1, "welcome", 500).await.unwrap();
        db.fijar_canal_de(1, "welcome", 501).await.unwrap();
        db.fijar_canal_de(1, "autorole", 900).await.unwrap();
        assert_eq!(db.canal_de(1, "welcome").await.unwrap(), Some(501));
        assert_eq!(db.canal_de(1, "autorole").await.unwrap(), Some(900));
        assert_eq!(db.canal_de(2, "welcome").await.unwrap(), None);
    }

    #[test]
    fn importa_bienvenida_desde_python() {
        let c = Connection::open_in_memory().unwrap();
        c.execute_batch(
            "CREATE TABLE guild_ids (guild_id INTEGER NOT NULL, clave TEXT NOT NULL,
                valor INTEGER NOT NULL, PRIMARY KEY (guild_id, clave));
             CREATE TABLE legacy_sections (name TEXT PRIMARY KEY, json TEXT NOT NULL);
             INSERT INTO legacy_sections VALUES ('welcome', '{\"1\": \"529002755644067892\"}');
             INSERT INTO legacy_sections VALUES ('autorole', '{\"1\": 529005723886026852}');",
        )
        .unwrap();
        importar_legacy(&c).unwrap();
        let bienvenida: i64 = c
            .query_row("SELECT valor FROM guild_ids WHERE guild_id=1 AND clave='welcome'", [], |r| r.get(0))
            .unwrap();
        let autorol: i64 = c
            .query_row("SELECT valor FROM guild_ids WHERE guild_id=1 AND clave='autorole'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(bienvenida, 529002755644067892);
        assert_eq!(autorol, 529005723886026852);
    }
}
