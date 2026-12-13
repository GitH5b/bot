//! Operaciones de economía sobre SQLite. Cada acción es una transacción.

use anyhow::Result;
use rand::{seq::SliceRandom, Rng};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::Value;

use super::{to_db_id, Database};
use crate::economia::{self as reglas, Resultado};

impl Database {
    /// Saldo actual. Un valor negativo (corrupto) cuenta como 0.
    pub async fn saldo(&self, guild: u64, user: u64) -> Result<i64> {
        let (g, u) = (to_db_id(guild)?, to_db_id(user)?);
        self.run(move |c| Ok(saldo_guardado(c, g, u)?.max(0))).await
    }

    pub async fn daily(&self, guild: u64, user: u64, ahora: i64) -> Result<Resultado> {
        let (g, u) = (to_db_id(guild)?, to_db_id(user)?);
        self.run(move |c| {
            let tx = c.transaction()?;
            let restante = en_cooldown(&tx, g, u, "daily", reglas::DAILY_MS, ahora)?;
            if restante > 0 {
                return Ok(Err(format!("Vuelve en {}.", reglas::formatear_tiempo(restante))));
            }

            let (n_previa, ultimo_previo) = racha_guardada(&tx, g, u)?;
            let n = reglas::siguiente_racha(n_previa, ultimo_previo, ahora);
            tx.execute(
                "INSERT INTO streaks (guild_id, user_id, streak, last_ms) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT (guild_id, user_id) DO UPDATE SET streak = excluded.streak, last_ms = excluded.last_ms",
                params![g, u, n, ahora],
            )?;

            let bono = reglas::bono_racha(n);
            let total = rand::thread_rng().gen_range(100i64..=300) + bono;
            sumar(&tx, g, u, total)?;
            tx.commit()?;

            let extra = if n > 1 {
                format!("\n🔥 Racha de **{n}** días (+{bono} de bono).")
            } else {
                "\n🔥 Vuelve mañana para empezar una racha.".to_string()
            };
            Ok(Ok(format!("🎁 Reclamaste **{total}** monedas diarias.{extra}")))
        })
        .await
    }

    pub async fn work(&self, guild: u64, user: u64, ahora: i64) -> Result<Resultado> {
        let (g, u) = (to_db_id(guild)?, to_db_id(user)?);
        self.run(move |c| {
            let tx = c.transaction()?;
            let restante = en_cooldown(&tx, g, u, "work", reglas::WORK_MS, ahora)?;
            if restante > 0 {
                return Ok(Err(format!("Descansa {} más.", reglas::formatear_tiempo(restante))));
            }
            let mut rng = rand::thread_rng();
            let ganancia = rng.gen_range(20i64..=120);
            let trabajo = reglas::TRABAJOS.choose(&mut rng).copied().unwrap_or("trabajaste");
            sumar(&tx, g, u, ganancia)?;
            tx.commit()?;
            Ok(Ok(format!("💼 {trabajo} y ganaste **{ganancia}** monedas.")))
        })
        .await
    }

    pub async fn pay(
        &self,
        guild: u64,
        de: u64,
        a: u64,
        cantidad: i64,
        nombre_destino: String,
    ) -> Result<Resultado> {
        if de == a {
            return Ok(Err("No te pagues a ti mismo.".into()));
        }
        if cantidad < 1 {
            return Ok(Err("La cantidad debe ser un entero positivo.".into()));
        }
        let (g, origen, destino) = (to_db_id(guild)?, to_db_id(de)?, to_db_id(a)?);
        self.run(move |c| {
            let tx = c.transaction()?;
            let saldo_origen = saldo_guardado(&tx, g, origen)?;
            let saldo_destino = saldo_guardado(&tx, g, destino)?;
            if saldo_origen < 0 || saldo_destino < 0 || saldo_origen < cantidad {
                return Ok(Err("Saldo insuficiente o saldo de cuenta inválido.".into()));
            }
            restar_saldo(&tx, g, origen, cantidad)?;
            sumar(&tx, g, destino, cantidad)?;
            tx.commit()?;
            Ok(Ok(format!("💸 Enviaste **{cantidad}** a **{nombre_destino}**.")))
        })
        .await
    }

    pub async fn rob(
        &self,
        guild: u64,
        ladron: u64,
        victima: u64,
        nombre_victima: String,
        ahora: i64,
    ) -> Result<Resultado> {
        if ladron == victima {
            return Ok(Err("No te puedes robar a ti mismo.".into()));
        }
        let (g, l, v) = (to_db_id(guild)?, to_db_id(ladron)?, to_db_id(victima)?);
        self.run(move |c| {
            let tx = c.transaction()?;
            let saldo_ladron = saldo_guardado(&tx, g, l)?.max(0);
            if saldo_ladron < 50 {
                return Ok(Err("Necesitas al menos 50 monedas.".into()));
            }
            let saldo_victima = saldo_guardado(&tx, g, v)?.max(0);
            if saldo_victima < 50 {
                return Ok(Err("Esa persona es pobre, déjala en paz.".into()));
            }

            // Se comprueba ANTES de gastar el cooldown del ladrón, como en Python.
            let ultimo_robo = ultimo_cooldown(&tx, g, v, "robshield")?.unwrap_or(0);
            let protegida = reglas::ROB_ESCUDO_MS - (ahora - ultimo_robo);
            if protegida > 0 {
                return Ok(Err(format!(
                    "Esa persona acaba de ser robada. Déjala respirar {}.",
                    reglas::formatear_tiempo(protegida)
                )));
            }

            let restante = en_cooldown(&tx, g, l, "rob", reglas::ROB_MS, ahora)?;
            if restante > 0 {
                return Ok(Err(format!("Espera {}.", reglas::formatear_tiempo(restante))));
            }

            let mut rng = rand::thread_rng();
            if rng.gen_bool(0.4) {
                let perdida = rng.gen_range(20i64..=70).min(saldo_ladron);
                restar_saldo(&tx, g, l, perdida)?;
                tx.commit()?;
                return Ok(Ok(format!("🚨 ¡Te pillaron! Perdiste **{perdida}** monedas.")));
            }

            let ganancia = rng.gen_range(10i64..=300).min(saldo_victima);
            restar_saldo(&tx, g, v, ganancia)?;
            sumar(&tx, g, l, ganancia)?;
            fijar_cooldown(&tx, g, v, "robshield", ahora)?;
            tx.commit()?;
            Ok(Ok(format!("🦹 Robaste **{ganancia}** monedas a **{nombre_victima}**.")))
        })
        .await
    }

    pub async fn slots(&self, guild: u64, user: u64, apuesta: i64) -> Result<Resultado> {
        let (g, u) = (to_db_id(guild)?, to_db_id(user)?);
        self.run(move |c| {
            let tx = c.transaction()?;
            if !restar_saldo(&tx, g, u, apuesta)? {
                return Ok(Err("No tienes suficientes monedas.".into()));
            }
            let mut rng = rand::thread_rng();
            let giro = [rng.gen_range(0..5), rng.gen_range(0..5), rng.gen_range(0..5)];
            let premio = reglas::premio_slots(apuesta, giro);
            if premio > 0 {
                sumar(&tx, g, u, premio)?;
            }
            tx.commit()?;
            Ok(Ok(reglas::texto_slots(giro, premio, apuesta)))
        })
        .await
    }

    /// Los `limite` miembros con más monedas del servidor.
    pub async fn top(&self, guild: u64, limite: i64) -> Result<Vec<(u64, i64)>> {
        let g = to_db_id(guild)?;
        self.run(move |c| {
            let mut stmt = c.prepare(
                "SELECT user_id, balance FROM economy WHERE guild_id = ?1
                 ORDER BY balance DESC, user_id ASC LIMIT ?2",
            )?;
            let filas = stmt.query_map(params![g, limite], |r| {
                Ok((r.get::<_, i64>(0)? as u64, r.get::<_, i64>(1)?))
            })?;
            Ok(filas.collect::<rusqlite::Result<Vec<_>>>()?)
        })
        .await
    }
}

// --- Auxiliares SQL (siempre dentro de una transacción) ---

fn saldo_guardado(c: &Connection, g: i64, u: i64) -> rusqlite::Result<i64> {
    Ok(c.query_row(
        "SELECT balance FROM economy WHERE guild_id = ?1 AND user_id = ?2",
        params![g, u],
        |r| r.get(0),
    )
    .optional()?
    .unwrap_or(0))
}

fn sumar(c: &Connection, g: i64, u: i64, cantidad: i64) -> rusqlite::Result<()> {
    c.execute(
        "INSERT INTO economy (guild_id, user_id, balance) VALUES (?1, ?2, ?3)
         ON CONFLICT (guild_id, user_id) DO UPDATE SET balance = balance + excluded.balance",
        params![g, u, cantidad],
    )?;
    Ok(())
}

/// Resta solo si hay saldo suficiente. Devuelve si se pudo.
fn restar_saldo(c: &Connection, g: i64, u: i64, cantidad: i64) -> rusqlite::Result<bool> {
    let actual = saldo_guardado(c, g, u)?;
    if actual < 0 || actual < cantidad {
        return Ok(false);
    }
    sumar(c, g, u, -cantidad)?;
    Ok(true)
}

fn ultimo_cooldown(c: &Connection, g: i64, u: i64, accion: &str) -> rusqlite::Result<Option<i64>> {
    c.query_row(
        "SELECT last_ms FROM cooldowns WHERE guild_id = ?1 AND user_id = ?2 AND action = ?3",
        params![g, u, accion],
        |r| r.get(0),
    )
    .optional()
}

fn fijar_cooldown(c: &Connection, g: i64, u: i64, accion: &str, ahora: i64) -> rusqlite::Result<()> {
    c.execute(
        "INSERT INTO cooldowns (guild_id, user_id, action, last_ms) VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT (guild_id, user_id, action) DO UPDATE SET last_ms = excluded.last_ms",
        params![g, u, accion, ahora],
    )?;
    Ok(())
}

/// Equivalente a `is_on_cooldown`: devuelve el tiempo restante (> 0) o, si no hay
/// cooldown, marca la acción como usada ahora y devuelve 0.
fn en_cooldown(c: &Connection, g: i64, u: i64, accion: &str, duracion: i64, ahora: i64) -> rusqlite::Result<i64> {
    let ultimo = ultimo_cooldown(c, g, u, accion)?.unwrap_or(0);
    let restante = duracion - (ahora - ultimo);
    if restante > 0 {
        return Ok(restante);
    }
    fijar_cooldown(c, g, u, accion, ahora)?;
    Ok(0)
}

fn racha_guardada(c: &Connection, g: i64, u: i64) -> rusqlite::Result<(i64, i64)> {
    Ok(c.query_row(
        "SELECT streak, last_ms FROM streaks WHERE guild_id = ?1 AND user_id = ?2",
        params![g, u],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )
    .optional()?
    .unwrap_or((0, 0)))
}

// --- Importación desde la base Python (se ejecuta al migrar a la versión 2) ---

pub(super) fn importar_legacy(c: &Connection) -> Result<()> {
    if let Some(json) = seccion_legacy(c, "cooldowns")? {
        if let Value::Object(mapa) = serde_json::from_str::<Value>(&json)? {
            for (clave, valor) in mapa {
                let (Some((g, u, accion)), Some(ts)) = (partir_clave(&clave), valor.as_i64()) else {
                    continue;
                };
                c.execute(
                    "INSERT OR REPLACE INTO cooldowns (guild_id, user_id, action, last_ms) VALUES (?1, ?2, ?3, ?4)",
                    params![g, u, accion, ts],
                )?;
            }
        }
    }
    if let Some(json) = seccion_legacy(c, "streaks")? {
        if let Value::Object(mapa) = serde_json::from_str::<Value>(&json)? {
            for (clave, valor) in mapa {
                let (Some((g, u, _)), Some(n), Some(ultimo)) = (
                    partir_clave(&clave),
                    valor.get("n").and_then(Value::as_i64),
                    valor.get("last").and_then(Value::as_i64),
                ) else {
                    continue;
                };
                c.execute(
                    "INSERT OR REPLACE INTO streaks (guild_id, user_id, streak, last_ms) VALUES (?1, ?2, ?3, ?4)",
                    params![g, u, n, ultimo],
                )?;
            }
        }
    }
    Ok(())
}

fn seccion_legacy(c: &Connection, nombre: &str) -> Result<Option<String>> {
    Ok(c.query_row(
        "SELECT json FROM legacy_sections WHERE name = ?1",
        params![nombre],
        |r| r.get::<_, String>(0),
    )
    .optional()?)
}

/// `"<guild>_<user>[_<accion>]"` -> (guild, user, accion). La acción puede contener `_`.
fn partir_clave(clave: &str) -> Option<(i64, i64, &str)> {
    let mut partes = clave.splitn(3, '_');
    let g = partes.next()?.parse::<i64>().ok()?;
    let u = partes.next()?.parse::<i64>().ok()?;
    Some((g, u, partes.next().unwrap_or("")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    async fn base_temporal() -> Database {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let ruta = std::env::temp_dir().join(format!("vesper-eco-{}-{nanos}.sqlite3", std::process::id()));
        Database::open(ruta, None).await.unwrap()
    }

    async fn dar(db: &Database, g: u64, u: u64, cantidad: i64) {
        let (g, u) = (to_db_id(g).unwrap(), to_db_id(u).unwrap());
        db.run(move |c| Ok(sumar(c, g, u, cantidad)?)).await.unwrap();
    }

    #[tokio::test]
    async fn daily_solo_una_vez_y_racha() {
        let db = base_temporal().await;
        let ahora = reglas::ahora_ms();
        assert!(db.daily(1, 2, ahora).await.unwrap().is_ok());
        let segunda = db.daily(1, 2, ahora).await.unwrap();
        assert!(segunda.unwrap_err().starts_with("Vuelve en"));
        assert!(db.saldo(1, 2).await.unwrap() >= 100);
    }

    #[tokio::test]
    async fn pagar_valida_y_transfiere() {
        let db = base_temporal().await;
        dar(&db, 1, 2, 100).await;
        assert!(db.pay(1, 2, 2, 10, "yo".into()).await.unwrap().is_err());
        assert!(db.pay(1, 2, 3, 500, "otro".into()).await.unwrap().is_err());
        assert!(db.pay(1, 2, 3, 40, "otro".into()).await.unwrap().is_ok());
        assert_eq!(db.saldo(1, 2).await.unwrap(), 60);
        assert_eq!(db.saldo(1, 3).await.unwrap(), 40);
    }

    #[tokio::test]
    async fn tragaperras_exige_saldo() {
        let db = base_temporal().await;
        assert_eq!(
            db.slots(1, 2, 100).await.unwrap(),
            Err("No tienes suficientes monedas.".to_string())
        );
    }

    #[tokio::test]
    async fn robo_respeta_minimos_y_escudo() {
        let db = base_temporal().await;
        let ahora = reglas::ahora_ms();
        assert!(db.rob(1, 2, 2, "yo".into(), ahora).await.unwrap().is_err());
        dar(&db, 1, 2, 100).await;
        assert_eq!(
            db.rob(1, 2, 3, "otro".into(), ahora).await.unwrap(),
            Err("Esa persona es pobre, déjala en paz.".to_string())
        );
    }

    #[tokio::test]
    async fn top_ordena_por_saldo() {
        let db = base_temporal().await;
        dar(&db, 1, 10, 5).await;
        dar(&db, 1, 11, 50).await;
        dar(&db, 2, 12, 999).await; // otro servidor, no debe aparecer
        assert_eq!(db.top(1, 10).await.unwrap(), vec![(11, 50), (10, 5)]);
    }

    #[test]
    fn partir_clave_admite_guiones_bajos_en_la_accion() {
        assert_eq!(partir_clave("1_2_daily"), Some((1, 2, "daily")));
        assert_eq!(partir_clave("1_2_robshield"), Some((1, 2, "robshield")));
        assert_eq!(partir_clave("x_2_daily"), None);
    }
}
