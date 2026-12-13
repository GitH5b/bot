//! Envío de logs al canal configurado de cada categoría (`moderacion`, `miembros`...).

use poise::serenity_prelude::{ChannelId, Context, CreateMessage, GuildId};

use crate::{estilo, Data, Error};

/// Envía un embed a la categoría indicada. Si no hay canal configurado, no hace nada.
/// Un fallo al enviar nunca debe interrumpir el comando o el evento que lo produjo.
pub async fn categoria(
    ctx: &Context,
    data: &Data,
    guild: GuildId,
    categoria: &str,
    color: u32,
    titulo: &str,
    descripcion: &str,
) -> Result<(), Error> {
    let Some(canal) = data.db.canal_log(guild.get(), categoria).await? else {
        return Ok(());
    };
    let embed = estilo::embed(color, titulo, descripcion);
    let _ = ChannelId::new(canal)
        .send_message(ctx, CreateMessage::new().embed(embed))
        .await;
    Ok(())
}

pub async fn moderacion(
    ctx: &Context,
    data: &Data,
    guild: GuildId,
    color: u32,
    titulo: &str,
    descripcion: &str,
) -> Result<(), Error> {
    categoria(ctx, data, guild, "moderacion", color, titulo, descripcion).await
}
