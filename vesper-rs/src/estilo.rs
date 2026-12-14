//! Paleta y firma visual compartidas por los embeds (mismos valores que `bot/estilo.py`).

use poise::serenity_prelude as serenity;

/// Color de economía y niveles (`AMBAR` en bot/estilo.py).
pub const AMBAR: u32 = 0xE9C46A;
pub const SALVIA: u32 = 0x9CC5A1;
/// Color de los logs de AutoMod y avisos de moderación automática (`MANDARINA`).
pub const MANDARINA: u32 = 0xEE9F6B;
pub const MELOCOTON: u32 = 0xE8A87C;
pub const MIEL: u32 = 0xF2C078;
pub const VERDE: u32 = 0x9CC5A1;
pub const ROJO: u32 = 0xE57F73;
/// Mismo color que `CORAL` en bot/estilo.py: peligro, salidas, moderación.
pub const CORAL: u32 = 0xE57F73;

pub const SELLO: &str = "✦ Vesper Guard";

pub fn pie() -> serenity::CreateEmbedFooter {
    serenity::CreateEmbedFooter::new(SELLO)
}

/// Embed con el estilo común de Vesper: color, título, descripción y firma.
pub fn embed(color: u32, titulo: &str, descripcion: &str) -> serenity::CreateEmbed {
    serenity::CreateEmbed::new()
        .title(titulo)
        .description(descripcion)
        .color(color)
        .footer(pie())
}

/// Responde con un embed de estilo común (sustituye a `ctx.say` en texto plano).
pub async fn responder(
    ctx: crate::Context<'_>,
    color: u32,
    titulo: &str,
    descripcion: impl AsRef<str>,
) -> Result<(), crate::Error> {
    ctx.send(poise::CreateReply::default().embed(embed(color, titulo, descripcion.as_ref())))
        .await?;
    Ok(())
}

/// Confirmación (verde).
pub async fn ok(ctx: crate::Context<'_>, titulo: &str, desc: impl AsRef<str>) -> Result<(), crate::Error> {
    responder(ctx, SALVIA, &format!("✅ {titulo}"), desc).await
}

/// Acción de moderación (coral).
pub async fn mod_(ctx: crate::Context<'_>, titulo: &str, desc: impl AsRef<str>) -> Result<(), crate::Error> {
    responder(ctx, CORAL, titulo, desc).await
}

/// Mensaje neutro o divertido (ámbar).
pub async fn info(ctx: crate::Context<'_>, titulo: &str, desc: impl AsRef<str>) -> Result<(), crate::Error> {
    responder(ctx, AMBAR, titulo, desc).await
}
