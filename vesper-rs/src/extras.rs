//! Lógica de eventos: recordatorios, roles por reacción, starboard y logs de mensajes.

use std::time::Duration;

use poise::serenity_prelude::{
    self as serenity, ChannelId, Context, CreateEmbed, CreateEmbedAuthor, CreateMessage, EditMessage,
    GuildId, MessageId, Reaction, ReactionType, RoleId, UserId,
};
use tracing::error;

use crate::{db::Database, economia::ahora_ms, estilo, registro, Data, Error};

pub const ESTRELLA: &str = "⭐";

// ---------- recordatorios ----------

pub fn iniciar_bucle_recordatorios(ctx: Context, db: Database) {
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_secs(10)).await;
            let vencidos = match db.recordatorios_vencidos(ahora_ms()).await {
                Ok(v) => v,
                Err(e) => {
                    error!("Recordatorios: no pude leer los vencidos: {e}");
                    continue;
                }
            };
            for r in vencidos {
                let texto = format!("<@{}> ⏰ Recordatorio: {}", r.user_id, r.texto);
                let msg = CreateMessage::new()
                    .content(texto.clone())
                    .allowed_mentions(serenity::CreateAllowedMentions::new().users([UserId::new(r.user_id)]));
                let enviado = ChannelId::new(r.channel_id).send_message(&ctx, msg).await;
                if enviado.is_err() {
                    // El canal ya no existe o no hay permisos: intenta por mensaje privado.
                    if let Ok(dm) = UserId::new(r.user_id).create_dm_channel(&ctx).await {
                        let _ = dm.say(&ctx, format!("⏰ Recordatorio: {}", r.texto)).await;
                    }
                }
                if let Err(e) = db.borrar_recordatorio(r.id, None).await {
                    error!("Recordatorio {}: no pude borrarlo: {e}", r.id);
                }
            }
        }
    });
}

// ---------- roles por reacción ----------

pub async fn reaccion_rol(ctx: &Context, data: &Data, r: &Reaction, anadir: bool) -> Result<(), Error> {
    let (Some(guild), Some(user)) = (r.guild_id, r.user_id) else {
        return Ok(());
    };
    if user == ctx.cache.current_user().id {
        return Ok(());
    }
    let Some(rol) = data.db.rol_reaccion(r.message_id.get(), r.emoji.to_string()).await? else {
        return Ok(());
    };
    let rol = RoleId::new(rol);
    if anadir {
        ctx.http.add_member_role(guild, user, rol, Some("Rol por reacción")).await?;
    } else {
        ctx.http.remove_member_role(guild, user, rol, Some("Rol por reacción")).await?;
    }
    Ok(())
}

// ---------- starboard ----------

pub async fn starboard(ctx: &Context, data: &Data, r: &Reaction) -> Result<(), Error> {
    let Some(guild) = r.guild_id else {
        return Ok(());
    };
    if !matches!(&r.emoji, ReactionType::Unicode(e) if e == ESTRELLA) {
        return Ok(());
    }
    let Some(cfg) = data.db.config_starboard(guild.get()).await? else {
        return Ok(());
    };
    // No se admiten estrellas dentro del propio starboard.
    if r.channel_id.get() == cfg.canal {
        return Ok(());
    }
    let msg = r.channel_id.message(ctx, r.message_id).await?;
    let estrellas = msg
        .reactions
        .iter()
        .find(|x| matches!(&x.reaction_type, ReactionType::Unicode(e) if e == ESTRELLA))
        .map(|x| x.count as i64)
        .unwrap_or(0);
    if estrellas < cfg.minimo {
        return Ok(());
    }

    let contenido = format!("{ESTRELLA} **{estrellas}** · <#{}>", r.channel_id.get());
    let canal = ChannelId::new(cfg.canal);
    if let Some(post) = data.db.post_starboard(msg.id.get()).await? {
        canal
            .edit_message(ctx, MessageId::new(post), EditMessage::new().content(contenido))
            .await?;
        return Ok(());
    }

    let mut embed = CreateEmbed::new()
        .color(estilo::AMBAR)
        .author(CreateEmbedAuthor::new(&msg.author.name).icon_url(msg.author.face()))
        .description(format!(
            "{}\n\n[Ir al mensaje]({})",
            msg.content,
            msg.link()
        ))
        .timestamp(msg.timestamp);
    if let Some(img) = msg.attachments.iter().find(|a| a.content_type.as_deref().is_some_and(|t| t.starts_with("image/"))) {
        embed = embed.image(&img.url);
    }
    let enviado = canal
        .send_message(ctx, CreateMessage::new().content(contenido).embed(embed))
        .await?;
    data.db.guardar_post_starboard(msg.id.get(), enviado.id.get()).await?;
    Ok(())
}

// ---------- logs de mensajes ----------

fn recortar(texto: &str, max: usize) -> String {
    if texto.chars().count() <= max {
        return texto.to_string();
    }
    let corto: String = texto.chars().take(max).collect();
    format!("{corto}…")
}

pub async fn mensaje_borrado(
    ctx: &Context,
    data: &Data,
    canal: ChannelId,
    id: MessageId,
    guild: Option<GuildId>,
) -> Result<(), Error> {
    let Some(guild) = guild else {
        return Ok(());
    };
    let previo = ctx.cache.message(canal, id).map(|m| (m.author.id, m.author.bot, m.content.clone()));
    let desc = match previo {
        Some((_, true, _)) => return Ok(()),
        Some((autor, _, contenido)) => format!(
            "**Autor:** <@{autor}>\n**Canal:** <#{canal}>\n**Contenido:** {}",
            recortar(&contenido, 1500)
        ),
        None => format!("**Canal:** <#{canal}>\n(el contenido no estaba en caché)"),
    };
    registro::categoria(ctx, data, guild, "mensajes", estilo::CORAL, "🗑️ Mensaje borrado", &desc).await
}

pub async fn mensaje_editado(
    ctx: &Context,
    data: &Data,
    antes: Option<&serenity::Message>,
    despues: &serenity::Message,
) -> Result<(), Error> {
    let (Some(guild), Some(antes)) = (despues.guild_id, antes) else {
        return Ok(());
    };
    if despues.author.bot || antes.content == despues.content {
        return Ok(());
    }
    let desc = format!(
        "**Autor:** <@{}>\n**Canal:** <#{}> · [ir al mensaje]({})\n**Antes:** {}\n**Después:** {}",
        despues.author.id,
        despues.channel_id,
        despues.link(),
        recortar(&antes.content, 900),
        recortar(&despues.content, 900),
    );
    registro::categoria(ctx, data, guild, "mensajes", estilo::MIEL, "✏️ Mensaje editado", &desc).await
}
