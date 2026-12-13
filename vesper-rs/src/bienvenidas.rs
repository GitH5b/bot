//! Bienvenida, despedida, autorol y log de entradas/salidas.
//! Portado de `bot/events/members.py`. Sin tarjetas con imagen (Pillow no está portado).

use poise::serenity_prelude::{
    self as serenity, ChannelId, CreateMessage, GuildId, Mentionable, Member, RoleId, User,
};
use tracing::warn;

use crate::{estilo, registro, Data, Error};

pub async fn al_entrar(ctx: &serenity::Context, data: &Data, nuevo: &Member) -> Result<(), Error> {
    let guild = nuevo.guild_id;

    if !nuevo.user.bot {
        if let Some(rol) = data.db.canal_de(guild.get(), "autorole").await? {
            if let Err(e) = nuevo.add_role(ctx, RoleId::new(rol)).await {
                warn!("No pude dar el autorol en {}: {e}", guild.get());
            }
        }
    }

    let descripcion = format!(
        "**Usuario:** {} (`{}`)\n**ID:** `{}`\n**Cuenta creada:** <t:{}:F> (<t:{}:R>)",
        nuevo.user.mention(),
        nuevo.user.name,
        nuevo.user.id,
        nuevo.user.created_at().unix_timestamp(),
        nuevo.user.created_at().unix_timestamp(),
    );
    registro::categoria(ctx, data, guild, "miembros", estilo::SALVIA, "📥 Miembro entró", &descripcion).await?;

    let parcial = guild.to_partial_guild(&ctx.http).await?;
    let canal = match data.db.canal_de(guild.get(), "welcome").await? {
        Some(id) => Some(id),
        None => parcial.system_channel_id.map(|c| c.get()),
    };
    if let Some(canal) = canal {
        let texto = format!(
            "Acaba de unirse al servidor el pequeño {}! Denle la bienvenida a **< {} >**!",
            nuevo.user.mention(),
            parcial.name
        );
        let descripcion = format!(
            "Acabas de entrar al servidor **{}**!\nPor favor lee las reglas antes de empezar a chatear 📜",
            parcial.name
        );
        let mut embed = estilo::embed(estilo::MELOCOTON, "🎉 ¡Bienvenido Al Servidor!", &descripcion)
            .thumbnail(nuevo.user.face());
        if let Some(icono) = parcial.icon_url() {
            embed = embed.thumbnail(icono);
        }
        let _ = ChannelId::new(canal)
            .send_message(ctx, CreateMessage::new().content(texto).embed(embed))
            .await;
    }
    Ok(())
}

/// `miembro` solo viene si el bot lo tenía en caché cuando salió.
pub async fn al_salir(
    ctx: &serenity::Context,
    data: &Data,
    guild: GuildId,
    usuario: &User,
    miembro: Option<&Member>,
) -> Result<(), Error> {
    let roles = miembro
        .map(|m| {
            let lista: Vec<String> = m.roles.iter().map(|r| format!("<@&{}>", r.get())).collect();
            if lista.is_empty() { "Ninguno".to_string() } else { lista.join(", ") }
        })
        .unwrap_or_else(|| "Desconocidos".to_string());
    let descripcion = format!(
        "**Usuario:** {} (`{}`)\n**ID:** `{}`\n**Roles:** {roles}",
        usuario.mention(),
        usuario.name,
        usuario.id,
    );
    registro::categoria(ctx, data, guild, "miembros", estilo::CORAL, "📤 Miembro salió", &descripcion).await?;

    let parcial = guild.to_partial_guild(&ctx.http).await?;
    let canal = match data.db.canal_de(guild.get(), "goodbye").await? {
        Some(id) => Some(id),
        None => match data.db.canal_de(guild.get(), "welcome").await? {
            Some(id) => Some(id),
            None => parcial.system_channel_id.map(|c| c.get()),
        },
    };
    if let Some(canal) = canal {
        let texto = format!("{} Decidió irse del servidor :( < {} >", usuario.mention(), parcial.name);
        let embed = estilo::embed(
            estilo::CORAL,
            "Adiós! 👋",
            "Sea cual haya sido la razón esperamos vuelvas pronto.",
        )
        .thumbnail(usuario.face());
        let _ = ChannelId::new(canal)
            .send_message(ctx, CreateMessage::new().content(texto).embed(embed))
            .await;
    }
    Ok(())
}
