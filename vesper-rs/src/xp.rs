//! Reglas de XP y niveles, portadas de la versión Python (`helpers.add_xp`).

use std::{collections::HashMap, sync::Mutex, time::{Duration, Instant}};

use crate::db::Level;

/// XP mínima y máxima por mensaje (ambas incluidas).
pub const XP_MIN: i64 = 15;
pub const XP_MAX: i64 = 25;
/// Tiempo mínimo entre dos ganancias de XP del mismo miembro en el mismo servidor.
pub const XP_COOLDOWN: Duration = Duration::from_secs(60);

/// Para subir de nivel hacen falta `nivel * 100` XP.
pub fn xp_necesaria(nivel: i64) -> i64 {
    nivel * 100
}

/// Suma `cantidad` de XP y sube de nivel tantas veces como haga falta.
/// Devuelve el nuevo estado y si hubo al menos una subida.
pub fn aplicar_xp(actual: Level, cantidad: i64) -> (Level, bool) {
    let mut nivel = actual.level.max(1); // protege frente a datos corruptos con nivel 0 o negativo
    let mut xp = actual.xp + cantidad;
    let mut subio = false;
    while xp >= xp_necesaria(nivel) {
        xp -= xp_necesaria(nivel);
        nivel += 1;
        subio = true;
    }
    (Level { xp, level: nivel }, subio)
}

/// Barra de progreso: `barra(7, 10, 10)` -> `▰▰▰▰▰▰▰▱▱▱`.
pub fn barra(valor: i64, maximo: i64, ancho: usize) -> String {
    let frac = if maximo <= 0 {
        0.0
    } else {
        (valor as f64 / maximo as f64).clamp(0.0, 1.0)
    };
    let llenos = (frac * ancho as f64).round() as usize;
    format!("{}{}", "▰".repeat(llenos), "▱".repeat(ancho - llenos))
}

/// Cooldown por (servidor, usuario). Solo se marca cuando se concede.
pub struct Cooldown {
    ultimo: Mutex<HashMap<(u64, u64), Instant>>,
    duracion: Duration,
}

impl Cooldown {
    pub fn new(duracion: Duration) -> Self {
        Self { ultimo: Mutex::new(HashMap::new()), duracion }
    }

    pub fn listo(&self, clave: (u64, u64)) -> bool {
        let mut mapa = match self.ultimo.lock() {
            Ok(m) => m,
            Err(poisoned) => poisoned.into_inner(),
        };
        let ahora = Instant::now();
        match mapa.get(&clave) {
            Some(t) if ahora.duration_since(*t) < self.duracion => false,
            _ => {
                mapa.insert(clave, ahora);
                true
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subida_simple_y_multiple() {
        assert_eq!(aplicar_xp(Level { xp: 0, level: 1 }, 100), (Level { xp: 0, level: 2 }, true));
        assert_eq!(aplicar_xp(Level { xp: 0, level: 1 }, 150), (Level { xp: 50, level: 2 }, true));
        // 250 XP: sube a 2 (100 XP) y se queda en 150 (no llega a 200).
        assert_eq!(aplicar_xp(Level { xp: 0, level: 1 }, 250), (Level { xp: 150, level: 2 }, true));
        assert_eq!(aplicar_xp(Level { xp: 10, level: 1 }, 5), (Level { xp: 15, level: 1 }, false));
    }

    #[test]
    fn nivel_corrupto_no_se_queda_en_bucle() {
        let (nuevo, _) = aplicar_xp(Level { xp: 0, level: 0 }, 100);
        assert_eq!(nuevo.level, 2);
    }

    #[test]
    fn barra_de_progreso() {
        assert_eq!(barra(7, 10, 10), "▰▰▰▰▰▰▰▱▱▱");
        assert_eq!(barra(50, 0, 4), "▱▱▱▱");
        assert_eq!(barra(999, 10, 4), "▰▰▰▰");
    }

    #[test]
    fn cooldown_concede_una_vez() {
        let cd = Cooldown::new(Duration::from_secs(60));
        assert!(cd.listo((1, 2)));
        assert!(!cd.listo((1, 2)));
        assert!(cd.listo((1, 3)));
    }
}
