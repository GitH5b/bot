//! Configuración del AutoMod por servidor, guardada como JSON en `automod_config`.

use anyhow::Result;
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::Value;

use super::{to_db_id, Database};
use crate::automod::config::{aplicar_preset, AutomodConfig, Nivel};

impl Database {
    /// Configuración del servidor. Si no existe, se crea con el preset básico,
    /// igual que hace la versión Python.
    pub async fn automod_config(&self, guild: u64) -> Result<AutomodConfig> {
        let g = to_db_id(guild)?;
        self.run(move |c| {
            let previa: Option<String> = c
                .query_row(
                    "SELECT json FROM automod_config WHERE guild_id = ?1",
                    params![g],
                    |r| r.get(0),
                )
                .optional()?;
            match previa {
                Some(json) => {
                    let mut cfg: AutomodConfig = serde_json::from_str(&json)?;
                    if !cfg.preset_applied {
                        cfg.preset_applied = true;
                        guardar(c, g, &cfg)?;
                    }
                    Ok(cfg)
                }
                None => {
                    let mut cfg = AutomodConfig::default();
                    aplicar_preset(&mut cfg, Nivel::Basico);
                    guardar(c, g, &cfg)?;
                    Ok(cfg)
                }
            }
        })
        .await
    }

    pub async fn guardar_automod(&self, guild: u64, cfg: AutomodConfig) -> Result<()> {
        let g = to_db_id(guild)?;
        self.run(move |c| guardar(c, g, &cfg)).await
    }
}

fn guardar(c: &Connection, g: i64, cfg: &AutomodConfig) -> Result<()> {
    let json = serde_json::to_string(cfg)?;
    c.execute(
        "INSERT INTO automod_config (guild_id, json) VALUES (?1, ?2)
         ON CONFLICT (guild_id) DO UPDATE SET json = excluded.json",
        params![g, json],
    )?;
    Ok(())
}

/// Importa la sección `automod` de la base Python (un objeto por servidor).
pub(super) fn importar_legacy(c: &Connection) -> Result<()> {
    let json: Option<String> = c
        .query_row(
            "SELECT json FROM legacy_sections WHERE name = 'automod'",
            [],
            |r| r.get(0),
        )
        .optional()?;
    let Some(json) = json else {
        return Ok(());
    };
    if let Value::Object(por_servidor) = serde_json::from_str::<Value>(&json)? {
        for (guild, cfg) in por_servidor {
            let Ok(g) = guild.parse::<i64>() else {
                continue;
            };
            c.execute(
                "INSERT OR REPLACE INTO automod_config (guild_id, json) VALUES (?1, ?2)",
                params![g, cfg.to_string()],
            )?;
        }
    }
    Ok(())
}
