//! Comandos de configuración de bienvenida, despedida y autorol.

use poise::serenity_prelude as serenity;

use crate::{errores::aviso, estilo, permisos, Context, Error};

fn servidor(ctx: Context<'_>) -> Result<serenity::GuildId, Error> {
    ctx.guild_id()
        .ok_or_else(|| aviso("Este comando solo funciona dentro de un servidor"))
}

/// Canal donde se da la bienvenida a los miembros nuevos.
#[poise::command(
    slash_command,
    prefix_command,
    guild_only,
    rename = "welcome-channel",
    required_permissions = "ADMINISTRATOR",
    default_member_permissions = "ADMINISTRATOR"
)]
pub async fn welcome_channel(
    ctx: Context<'_>,
    #[description = "Canal de bienvenida"] canal: serenity::ChannelId,
) -> Result<(), Error> {
    let g = servidor(ctx)?;
    ctx.data().db.fijar_canal_de(g.get(), "welcome", canal.get()).await?;
    estilo::ok(ctx, "Canal de bienvenida", format!("<#{}>", canal.get())).await?;
    Ok(())
}

/// Canal donde se despide a los miembros que salen.
#[poise::command(
    slash_command,
    prefix_command,
    guild_only,
    rename = "goodbye-channel",
    required_permissions = "ADMINISTRATOR",
    default_member_permissions = "ADMINISTRATOR"
)]
pub async fn goodbye_channel(
    ctx: Context<'_>,
    #[description = "Canal de despedida"] canal: serenity::ChannelId,
) -> Result<(), Error> {
    let g = servidor(ctx)?;
    ctx.data().db.fijar_canal_de(g.get(), "goodbye", canal.get()).await?;
    estilo::ok(ctx, "Canal de despedida", format!("<#{}>", canal.get())).await?;
    Ok(())
}

/// Rol que se da automáticamente a los miembros nuevos (no a bots).
#[poise::command(
    slash_command,
    prefix_command,
    guild_only,
    rename = "auto-role",
    required_permissions = "MANAGE_ROLES",
    default_member_permissions = "MANAGE_ROLES"
)]
pub async fn auto_role(
    ctx: Context<'_>,
    #[description = "Rol para los miembros nuevos"] rol: serenity::Role,
) -> Result<(), Error> {
    let g = servidor(ctx)?;
    if rol.managed || rol.id.get() == g.get() {
        return Err(aviso("Ese rol no se puede asignar manualmente."));
    }

    let parcial = g.to_partial_guild(ctx.http()).await?;
    let bot_id = ctx.serenity_context().cache.current_user().id;
    let bot = g.member(ctx.serenity_context(), bot_id).await?;
    if i64::from(rol.position) >= permisos::posicion(&parcial, &bot).0 {
        return Err(aviso(
            "Ese rol está al nivel o por encima del mío. Sube mi rol en Configuración del servidor → Roles.",
        ));
    }
    if ctx.author().id != parcial.owner_id {
        let autor = g.member(ctx.serenity_context(), ctx.author().id).await?;
        if i64::from(rol.position) >= permisos::posicion(&parcial, &autor).0 {
            return Err(aviso("Ese rol está al nivel o por encima del tuyo."));
        }
    }

    ctx.data().db.fijar_canal_de(g.get(), "autorole", rol.id.get()).await?;
    estilo::ok(ctx, "Autorol", format!("<@&{}>", rol.id.get())).await?;
    Ok(())
}

pub fn commands() -> Vec<poise::Command<crate::Data, Error>> {
    vec![welcome_channel(), goodbye_channel(), auto_role()]
}
