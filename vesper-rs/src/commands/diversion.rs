//! Comandos de diversión (portados de `bot/prefix/fun.py`).
//!
//! `unreachable_code` se silencia aquí: poise genera ese aviso en el comando con `#[rest]`.
#![allow(unreachable_code)]

use rand::{seq::SliceRandom, Rng};

use crate::{errores::aviso, estilo, Context, Error};

const OCHO_BOLA: [&str; 12] = [
    "Sí, definitivamente.",
    "Sin duda.",
    "Puedes contar con ello.",
    "Lo veo bien.",
    "Las señales dicen que sí.",
    "Pregunta más tarde.",
    "Mejor no te lo digo ahora.",
    "No lo sé.",
    "No cuentes con ello.",
    "Mis fuentes dicen que no.",
    "Lo dudo mucho.",
    "Definitivamente no.",
];

/// La bola mágica responde tu pregunta.
#[poise::command(slash_command, prefix_command, rename = "8ball")]
pub async fn bola_magica(
    ctx: Context<'_>,
    #[description = "Tu pregunta"]
    #[rest]
    pregunta: String,
) -> Result<(), Error> {
    if pregunta.trim().is_empty() {
        return Err(aviso("Escribe tu pregunta."));
    }
    let respuesta = *OCHO_BOLA
        .choose(&mut rand::thread_rng())
        .ok_or_else(|| aviso("La bola mágica se quedó sin respuestas"))?;
    estilo::info(ctx, "🎱 Bola mágica", format!("{respuesta}")).await?;
    Ok(())
}

/// Tira dados con formato NdM (por defecto 1d6).
#[poise::command(slash_command, prefix_command)]
pub async fn dice(
    ctx: Context<'_>,
    #[description = "Formato NdM, por ejemplo 2d6"] expresion: Option<String>,
) -> Result<(), Error> {
    let texto = expresion
        .filter(|t| !t.trim().is_empty())
        .unwrap_or_else(|| "1d6".to_string());
    let (n, caras) = parsear_dado(&texto)
        .ok_or_else(|| aviso("Formato: `dice 2d6` (dados × caras)."))?;
    if !(1..=10).contains(&n) || !(2..=100).contains(&caras) {
        return Err(aviso("Máximo 10 dados de hasta 100 caras."));
    }
    let tiros: Vec<u32> = {
        let mut rng = rand::thread_rng();
        (0..n).map(|_| rng.gen_range(1..=caras)).collect()
    };
    let suma: u32 = tiros.iter().sum();
    estilo::info(ctx, "🎲 Dados", format!("Tiros: `{tiros:?}`\nTotal: **{suma}**")).await?;
    Ok(())
}

/// Lanza una moneda.
#[poise::command(slash_command, prefix_command)]
pub async fn coin(ctx: Context<'_>) -> Result<(), Error> {
    let cara = rand::thread_rng().gen_bool(0.5);
    let resultado = if cara { "Cara" } else { "Cruz" };
    estilo::info(ctx, "🪙 Moneda", format!("Ha salido **{resultado}**")).await?;
    Ok(())
}

/// Piedra, papel o tijera contra el bot.
#[poise::command(slash_command, prefix_command, rename = "rps")]
pub async fn piedra_papel_tijera(
    ctx: Context<'_>,
    #[description = "piedra, papel o tijera"] eleccion: String,
) -> Result<(), Error> {
    const OPCIONES: [&str; 3] = ["piedra", "papel", "tijera"];
    let tuya = eleccion.trim().to_lowercase();
    if !OPCIONES.contains(&tuya.as_str()) {
        return Err(aviso("Elige: piedra, papel o tijera."));
    }
    let bot = *OPCIONES
        .choose(&mut rand::thread_rng())
        .ok_or_else(|| aviso("Sin opciones"))?;
    let veredicto = if bot == tuya {
        "Empate"
    } else if matches!(
        (tuya.as_str(), bot),
        ("piedra", "tijera") | ("papel", "piedra") | ("tijera", "papel")
    ) {
        "¡Ganaste!"
    } else {
        "Gané yo"
    };
    estilo::info(ctx, "🪨📄✂️ Piedra, papel o tijera", format!("Tú: **{tuya}**\nYo: **{bot}**\n\n{veredicto}")).await?;
    Ok(())
}

/// Dice si un número es par o impar.
#[poise::command(slash_command, prefix_command)]
pub async fn even(
    ctx: Context<'_>,
    #[description = "Un número entero"] numero: i64,
) -> Result<(), Error> {
    const LIMITE: i64 = 1_000_000_000_000;
    if numero.abs() > LIMITE {
        return Err(aviso("El número es demasiado grande."));
    }
    let paridad = if numero % 2 == 0 { "par" } else { "impar" };
    estilo::info(ctx, "🔢 Par o impar", format!("{numero} es **{paridad}**.")).await?;
    Ok(())
}

/// Interpreta `NdM`. Sin N, asume 1 dado.
fn parsear_dado(texto: &str) -> Option<(u32, u32)> {
    let t = texto.trim().to_ascii_lowercase();
    let (n, caras) = t.split_once('d')?;
    let solo_digitos = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_digit());
    if !n.is_empty() && !solo_digitos(n) {
        return None;
    }
    if !solo_digitos(caras) {
        return None;
    }
    let n = if n.is_empty() { 1 } else { n.parse().ok()? };
    Some((n, caras.parse().ok()?))
}

pub fn commands() -> Vec<poise::Command<crate::Data, Error>> {
    vec![
        bola_magica(),
        dice(),
        coin(),
        piedra_papel_tijera(),
        even(),
    ]
}

#[cfg(test)]
mod tests {
    use super::parsear_dado;

    #[test]
    fn parsea_formatos_de_dados() {
        assert_eq!(parsear_dado("2d6"), Some((2, 6)));
        assert_eq!(parsear_dado("d20"), Some((1, 20)));
        assert_eq!(parsear_dado("2D6"), Some((2, 6)));
        assert_eq!(parsear_dado("+2d6"), None);
        assert_eq!(parsear_dado("2x6"), None);
        assert_eq!(parsear_dado("hola"), None);
    }
}
