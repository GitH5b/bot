//! Reglas de la economía: constantes, rachas, premios y formato. No toca la base de datos.
//! Portado de `bot/economia.py`.

use std::time::{SystemTime, UNIX_EPOCH};

/// Resultado de una acción: `Ok(texto)` para el usuario, `Err(motivo)` cuando no se puede hacer.
pub type Resultado = Result<String, String>;

pub const DAILY_MS: i64 = 24 * 3600 * 1000;
pub const WORK_MS: i64 = 3600 * 1000;
pub const ROB_MS: i64 = 30 * 60 * 1000;
/// Tras un robo con éxito, la víctima queda protegida este tiempo.
pub const ROB_ESCUDO_MS: i64 = 30 * 60 * 1000;
/// Hay que reclamar el daily antes de 48 h para no perder la racha.
pub const RACHA_GRACIA_MS: i64 = 48 * 3600 * 1000;
/// Monedas extra por cada día de racha anterior al de hoy.
pub const RACHA_BONO: i64 = 20;
/// El bono deja de crecer a los 10 días.
pub const RACHA_BONO_MAX: i64 = 10;

pub const TRABAJOS: [&str; 5] = [
    "programaste un bot",
    "repartiste pizzas",
    "arreglaste un PC",
    "diseñaste un logo",
    "cuidaste un gato",
];

pub const EMOJIS_SLOTS: [&str; 5] = ["🍒", "🍋", "🍊", "💎", "7️⃣"];
const INDICE_DIAMANTE: usize = 3;
const INDICE_SIETE: usize = 4;

pub fn ahora_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Racha nueva a partir de la anterior. Si se pasó la gracia, empieza en 1.
pub fn siguiente_racha(n_previa: i64, ultimo_previo: i64, ahora: i64) -> i64 {
    if n_previa > 0 && ahora - ultimo_previo <= RACHA_GRACIA_MS {
        n_previa + 1
    } else {
        1
    }
}

pub fn bono_racha(n: i64) -> i64 {
    RACHA_BONO * (n - 1).clamp(0, RACHA_BONO_MAX)
}

/// Premio de la tragaperras. `giro` son índices de `EMOJIS_SLOTS`.
pub fn premio_slots(apuesta: i64, giro: [usize; 3]) -> i64 {
    if giro[0] == giro[1] && giro[1] == giro[2] {
        let multiplicador = match giro[0] {
            INDICE_SIETE => 10,
            INDICE_DIAMANTE => 5,
            _ => 3,
        };
        apuesta * multiplicador
    } else if giro[0] == giro[1] || giro[1] == giro[2] || giro[0] == giro[2] {
        apuesta * 3 / 2
    } else {
        0
    }
}

pub fn texto_slots(giro: [usize; 3], premio: i64, apuesta: i64) -> String {
    let caras: Vec<&str> = giro.iter().map(|&i| EMOJIS_SLOTS[i]).collect();
    let linea = format!("🎰 {}", caras.join(" | "));
    if premio > 0 {
        format!("{linea}\n🎉 Ganaste **{premio}**!")
    } else {
        format!("{linea}\n💸 Perdiste **{apuesta}**.")
    }
}

/// Tiempo legible, redondeando hacia arriba al segundo (como `format_time` en Python).
pub fn formatear_tiempo(ms: i64) -> String {
    let s = (ms.max(0) + 999) / 1000;
    let (d, h, m) = (s / 86_400, (s % 86_400) / 3_600, (s % 3_600) / 60);
    if d > 0 {
        format!("{d}d {h}h")
    } else if h > 0 {
        format!("{h}h {m}m")
    } else if m > 0 {
        format!("{m}m {}s", s % 60)
    } else {
        format!("{s}s")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn racha_crece_dentro_de_la_gracia_y_se_reinicia_fuera() {
        let dia = 24 * 3600 * 1000;
        assert_eq!(siguiente_racha(0, 0, dia), 1);
        assert_eq!(siguiente_racha(3, dia, 2 * dia), 4);
        assert_eq!(siguiente_racha(3, 0, 3 * dia), 1); // pasaron más de 48 h
    }

    #[test]
    fn bono_se_limita_a_diez_dias() {
        assert_eq!(bono_racha(1), 0);
        assert_eq!(bono_racha(3), 40);
        assert_eq!(bono_racha(50), RACHA_BONO * RACHA_BONO_MAX);
    }

    #[test]
    fn premios_de_la_tragaperras() {
        assert_eq!(premio_slots(100, [4, 4, 4]), 1000);
        assert_eq!(premio_slots(100, [3, 3, 3]), 500);
        assert_eq!(premio_slots(100, [0, 0, 0]), 300);
        assert_eq!(premio_slots(101, [0, 0, 1]), 151);
        assert_eq!(premio_slots(100, [0, 1, 2]), 0);
    }

    #[test]
    fn formato_de_tiempo() {
        assert_eq!(formatear_tiempo(1), "1s");
        assert_eq!(formatear_tiempo(61_000), "1m 1s");
        assert_eq!(formatear_tiempo(3_600_000 + 60_000), "1h 1m");
        assert_eq!(formatear_tiempo(90_000_000), "1d 1h");
        assert_eq!(formatear_tiempo(-5), "0s");
    }
}
