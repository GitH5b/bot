use poise::serenity_prelude as serenity;

use crate::{errores::aviso, estilo, xp, Context, Error};

/// Muestra tu nivel, tu XP y tu posición en el servidor.
#[poise::command(slash_command, prefix_command, guild_only)]
pub async fn rank(
    ctx: Context<'_>,
    #[description = "Miembro a consultar (por defecto, tú)"] usuario: Option<serenity::User>,
) -> Result<(), Error> {
    let guild = ctx
        .guild_id()
        .ok_or_else(|| aviso("Este comando solo funciona dentro de un servidor"))?;
    let objetivo = usuario.unwrap_or_else(|| ctx.author().clone());

    let r = ctx.data().db.rank(guild.get(), objetivo.id.get()).await?;
    let maximo = xp::xp_necesaria(r.level.level);

    let embed = serenity::CreateEmbed::new()
        .title(format!("📈 {}", objetivo.name))
        .description(format!(
            "**Nivel:** {}\n**XP:** {}/{}\n{}\n**Rank:** #{}",
            r.level.level,
            r.level.xp,
            maximo,
            xp::barra(r.level.xp, maximo, 10),
            r.position,
        ))
        .thumbnail(objetivo.face())
        .color(estilo::AMBAR)
        .footer(estilo::pie());

    ctx.send(poise::CreateReply::default().embed(embed)).await?;
    Ok(())
}

pub fn commands() -> Vec<poise::Command<crate::Data, Error>> {
    vec![rank()]
}
