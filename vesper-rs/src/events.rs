//! Eventos de Discord: AutoMod, XP, bienvenidas y despedidas.

use poise::serenity_prelude as serenity;
use rand::Rng;
use tracing::{debug, error};

use crate::{automod::motor, bienvenidas, xp, Data, Error};

pub async fn manejar(
    ctx: &serenity::Context,
    event: &serenity::FullEvent,
    _framework: poise::FrameworkContext<'_, Data, Error>,
    data: &Data,
) -> Result<(), Error> {
    match event {
        serenity::FullEvent::Message { new_message } => {
            // Si el mensaje era un comando, AutoMod ya se ejecutó antes en `command_check`.
            let sancionado = match data.automod.tomar_resultado(new_message.id) {
                Some(s) => s,
                None => match motor::run_automod(ctx, new_message, data, false).await {
                    Ok(s) => s,
                    Err(e) => {
                        error!("Error en AutoMod: {e}");
                        false
                    }
                },
            };
            if sancionado {
                return Ok(());
            }
            if let Err(e) = ganar_xp(ctx, new_message, data).await {
                error!("Error al conceder XP: {e}");
            }
            if let Err(e) = charlar(ctx, new_message, data).await {
                error!("Error en la charla: {e}");
            }
        }
        serenity::FullEvent::MessageUpdate { old_if_available, new, event: actualizacion } => {
            if let Some(nuevo) = new {
                if let Err(e) = crate::extras::mensaje_editado(ctx, data, old_if_available.as_ref(), nuevo).await {
                    error!("Error al registrar la edición: {e}");
                }
            }
            if data.automod.tomar_resultado(actualizacion.id).is_none() {
                match actualizacion.channel_id.message(ctx, actualizacion.id).await {
                    Ok(msg) => {
                        if let Err(e) = motor::run_automod(ctx, &msg, data, true).await {
                            error!("Error en AutoMod (edición): {e}");
                        }
                    }
                    // Puede fallar si el mensaje ya se borró; no es un error del bot.
                    Err(e) => debug!("No pude leer la edición: {e}"),
                }
            }
        }
        serenity::FullEvent::MessageDelete { channel_id, deleted_message_id, guild_id } => {
            if let Err(e) = crate::extras::mensaje_borrado(ctx, data, *channel_id, *deleted_message_id, *guild_id).await {
                error!("Error al registrar el borrado: {e}");
            }
        }
        serenity::FullEvent::ReactionAdd { add_reaction } => {
            if let Err(e) = crate::extras::reaccion_rol(ctx, data, add_reaction, true).await {
                error!("Error en rol por reacción: {e}");
            }
            if let Err(e) = crate::extras::starboard(ctx, data, add_reaction).await {
                error!("Error en el starboard: {e}");
            }
        }
        serenity::FullEvent::ReactionRemove { removed_reaction } => {
            if let Err(e) = crate::extras::reaccion_rol(ctx, data, removed_reaction, false).await {
                error!("Error en rol por reacción: {e}");
            }
        }
        serenity::FullEvent::GuildMemberAddition { new_member } => {
            if let Err(e) = bienvenidas::al_entrar(ctx, data, new_member).await {
                error!("Error en la bienvenida: {e}");
            }
        }
        serenity::FullEvent::GuildMemberRemoval {
            guild_id,
            user,
            member_data_if_available,
        } => {
            if let Err(e) =
                bienvenidas::al_salir(ctx, data, *guild_id, user, member_data_if_available.as_ref()).await
            {
                error!("Error en la despedida: {e}");
            }
        }
        serenity::FullEvent::InteractionCreate { interaction } => {
            if let serenity::Interaction::Component(boton) = interaction {
                let resultado = if boton.data.custom_id == "gw_join" {
                    crate::sorteos::manejar_boton(ctx, data, boton).await
                } else {
                    crate::tickets::manejar_boton(ctx, data, boton).await
                };
                if let Err(e) = resultado {
                    error!("Error en un botón: {e}");
                }
            }
        }
        _ => {}
    }
    Ok(())
}

async fn ganar_xp(ctx: &serenity::Context, msg: &serenity::Message, data: &Data) -> Result<(), Error> {
    if msg.author.bot {
        return Ok(());
    }
    let Some(guild) = msg.guild_id else {
        return Ok(());
    };
    let (g, u) = (guild.get(), msg.author.id.get());
    if !data.xp_cooldown.listo((g, u)) {
        return Ok(());
    }

    // El generador no se mantiene vivo a través de un `await`.
    let cantidad = rand::thread_rng().gen_range(xp::XP_MIN..=xp::XP_MAX);

    if let Some(nivel) = data.db.add_xp(g, u, cantidad).await? {
        use serenity::Mentionable;
        msg.channel_id
            .say(&ctx.http, format!("🎉 {} subió a nivel **{nivel}**!", msg.author.mention()))
            .await?;
    }
    Ok(())
}

/// Si mencionan al bot (y no es un comando), responde con la charla offline.
async fn charlar(ctx: &serenity::Context, msg: &serenity::Message, data: &Data) -> Result<(), Error> {
    let yo = ctx.cache.current_user().id;
    if msg.author.bot || !msg.mentions_user_id(yo) {
        return Ok(());
    }
    let texto = msg
        .content
        .replace(&format!("<@{yo}>"), "")
        .replace(&format!("<@!{yo}>"), "");
    let texto = texto.trim();
    if texto.is_empty() {
        msg.reply(&ctx.http, "¿Sí? Dime algo y charlamos.").await?;
        return Ok(());
    }
    let nombre = msg.author.global_name.as_deref().unwrap_or(&msg.author.name);
    let respuesta = data.charla.responder(msg.author.id.get(), nombre, texto);
    msg.reply(&ctx.http, respuesta).await?;
    Ok(())
}
