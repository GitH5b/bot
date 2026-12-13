//! Importación de la base SQLite que genera la versión Python (`vesper_state`).

use std::path::Path;

use anyhow::{bail, Context, Result};
use rusqlite::{params, Connection, OpenFlags};
use serde_json::Value;

/// Versión del payload que escribe el bot Python.
const PAYLOAD_SCHEMA: i64 = 1;

#[derive(Debug, Default)]
pub struct Report {
    pub economy: usize,
    pub levels: usize,
    pub warns: usize,
    pub sections: usize,
    pub skipped: Vec<String>,
}

/// Lee la base Python en solo lectura y vuelca su contenido en `conn`.
/// Debe llamarse dentro de la misma transacción que crea el esquema.
pub fn import(conn: &Connection, path: &Path) -> Result<Report> {
    let src = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .with_context(|| format!("no se pudo abrir {}", path.display()))?;

    let payload: String = src
        .query_row(
            "SELECT payload FROM vesper_state WHERE id = 1 AND schema_version = ?1",
            params![PAYLOAD_SCHEMA],
            |r| r.get(0),
        )
        .context("la base no contiene un estado compatible (tabla vesper_state)")?;

    let root = match serde_json::from_str::<Value>(&payload).context("payload JSON inválido")? {
        Value::Object(m) => m,
        _ => bail!("la raíz del payload no es un objeto"),
    };

    let mut report = Report::default();

    if let Some(Value::Object(eco)) = root.get("economy") {
        for (key, val) in eco {
            match (parse_key(key), val.as_i64()) {
                (Some((g, u)), Some(saldo)) => {
                    conn.execute(
                        "INSERT INTO economy (guild_id, user_id, balance) VALUES (?1, ?2, ?3)",
                        params![g, u, saldo],
                    )?;
                    report.economy += 1;
                }
                _ => report.skipped.push(format!("economy/{key}")),
            }
        }
    }

    if let Some(Value::Object(niveles)) = root.get("levels") {
        for (key, val) in niveles {
            let xp = val.get("xp").and_then(Value::as_i64);
            let level = val.get("level").and_then(Value::as_i64);
            match (parse_key(key), xp, level) {
                (Some((g, u)), Some(xp), Some(level)) => {
                    conn.execute(
                        "INSERT INTO levels (guild_id, user_id, xp, level) VALUES (?1, ?2, ?3, ?4)",
                        params![g, u, xp, level],
                    )?;
                    report.levels += 1;
                }
                _ => report.skipped.push(format!("levels/{key}")),
            }
        }
    }

    if let Some(Value::Object(avisos)) = root.get("warns") {
        for (key, val) in avisos {
            let Some((g, u)) = parse_key(key) else {
                report.skipped.push(format!("warns/{key}"));
                continue;
            };
            let Some(lista) = val.as_array() else {
                report.skipped.push(format!("warns/{key}"));
                continue;
            };
            for aviso in lista {
                conn.execute(
                    "INSERT INTO warns (guild_id, user_id, reason, issued_by, created_ms)
                     VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![
                        g,
                        u,
                        aviso.get("razon").and_then(Value::as_str),
                        aviso.get("por").and_then(Value::as_str),
                        aviso.get("fecha").and_then(Value::as_i64),
                    ],
                )?;
                report.warns += 1;
            }
        }
    }

    // Copia íntegra de todas las secciones, incluidas las ya importadas arriba.
    for (name, value) in &root {
        conn.execute(
            "INSERT INTO legacy_sections (name, json) VALUES (?1, ?2)",
            params![name, value.to_string()],
        )?;
        report.sections += 1;
    }

    Ok(report)
}

/// Convierte `"<guild>_<user>"` en un par de IDs.
fn parse_key(key: &str) -> Option<(i64, i64)> {
    let (g, u) = key.split_once('_')?;
    Some((g.parse::<i64>().ok()?, u.parse::<i64>().ok()?))
}
