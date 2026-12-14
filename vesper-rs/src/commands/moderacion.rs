//! Comandos de moderación (portados de `bot/prefix/moderation.py` y `bot/slash/moderation.py`).
//! Incluye la jerarquía de roles, los avisos y la purga. AutoMod y escalado de avisos no están aún.
//!
//! `unreachable_code` se silencia aquí: poise lo genera en los comandos con `#[rest]`.
#![allow(unreachable_code)]

use poise::serenity_prelude::{
    self as serenity, CreateMessage, GetMessages, GuildId, Member, MessageId,
    PartialGuild, Timestamp, UserId,
};

use crate::{economia::ahora_ms, errores::aviso, estilo, permisos::posicion, Context, Error};

/// Límite de Discord: solo se pueden borrar en bloque mensajes de menos de 14 días.
const ANTIGUEDAD_BORRADO: i64 = 14 * 24 * 3600;
const AVISOS_MOSTRADOS: usize = 15;

fn servidor(ctx: Context<'_>) -> Result<GuildId, Error> {
    ctx.guild_id()
        .ok_or_else(|| aviso("Este comando solo funciona dentro de un servidor"))
}

fn recortar(texto: &str, maximo: usize) -> String {
    if texto.chars().count() <= maximo {
        texto.to_string()
    } else {
        let corto: String = texto.chars().take(maximo.saturating_sub(1)).collect();
        format!("{corto}…")
    }
}

/// Comprueba si el autor puede sancionar al objetivo. Devuelve el servidor para reutilizarlo.
async fn validar_jerarquia(
    ctx: Context<'_>,
    guild: GuildId,
    objetivo: UserId,
    miembro: Option<&Member>,
    solo_autor: bool,
) -> Result<PartialGuild, Error> {
    let autor = ctx.author().id;
    let bot = ctx.serenity_context().cache.current_user().id;
    if objetivo == autor {
        return Err(aviso("No puedes hacerte eso a ti mismo."));
    }
    let parcial = guild.to_partial_guild(ctx.http()).await?;
    if objetivo == parcial.owner_id {
        return Err(aviso("No puedes sancionar al dueño del servidor."));
    }
    if objetivo == bot {
        return Err(aviso("No puedo sancionarme a mí mismo."));
    }
    if let Some(m) = miembro {
        if autor != parcial.owner_id {
            let del_autor = guild.member(ctx.serenity_context(), autor).await?;
            if posicion(&parcial, m) >= posicion(&parcial, &del_autor) {
                return Err(aviso(
                    "Ese usuario tiene un rol igual o superior al tuyo. Pide a un admin que lo haga o que te suba de rango.",
                ));
            }
        }
        if !solo_autor {
            let del_bot = guild.member(ctx.serenity_context(), bot).await?;
            if posicion(&parcial, m) >= posicion(&parcial, &del_bot) {
                return Err(aviso(
                    "No puedo sancionar a ese usuario: mi rol está por debajo del suyo. Sube mi rol por encima del suyo en Configuración del servidor → Roles.",
                ));
            }
        }
    }
    Ok(parcial)
}

/// Envía el log de moderación al canal configurado. Un fallo de envío no afecta al comando.
async fn registrar(
    ctx: Context<'_>,
    guild: GuildId,
    color: u32,
    titulo: &str,
    objetivo: UserId,
    nombre: &str,
    razon: &str,
) -> Result<(), Error> {
    let descripcion = format!(
        "**Usuario:** {nombre} (`{objetivo}`)\n**Mod:** {}\n**Canal:** <#{}>\n**Razón:** {}",
        ctx.author().name,
        ctx.channel_id().get(),
        recortar(razon, 500),
    );
    crate::registro::moderacion(ctx.serenity_context(), ctx.data(), guild, color, titulo, &descripcion).await
}

/// Mensaje directo al sancionado. Si tiene los MD cerrados, se ignora.
async fn avisar(ctx: Context<'_>, usuario: &serenity::User, texto: String) {
    let _ = usuario
        .direct_message(ctx.serenity_context(), CreateMessage::new().content(texto))
        .await;
}

fn razon_o_defecto(razon: Option<String>) -> String {
    razon
        .map(|r| r.trim().to_string())
        .filter(|r| !r.is_empty())
        .unwrap_or_else(|| "Sin razón".to_string())
}

/// Banea a un usuario del servidor.
#[poise::command(slash_command, prefix_command, guild_only, required_permissions = "BAN_MEMBERS", default_member_permissions = "BAN_MEMBERS")]
pub async fn ban(
    ctx: Context<'_>,
    #[description = "Usuario a banear"] usuario: serenity::User,
    #[description = "Razón"]
    #[rest]
    razon: Option<String>,
) -> Result<(), Error> {
    let guild = servidor(ctx)?;
    let miembro = guild.member(ctx.serenity_context(), usuario.id).await.ok();
    let parcial = validar_jerarquia(ctx, guild, usuario.id, miembro.as_ref(), false).await?;
    let razon = razon_o_defecto(razon);

    if miembro.is_some() {
        avisar(
            ctx,
            &usuario,
            format!("Fuiste baneado de **{}**. Razón: {razon}", parcial.name),
        )
        .await;
    }
    guild
        .ban_with_reason(
            ctx.http(),
            usuario.id,
            0,
            format!("{razon} | Mod: {}", ctx.author().name),
        )
        .await?;
    registrar(ctx, guild, estilo::ROJO, "🔨 Ban", usuario.id, &usuario.name, &razon).await?;
    estilo::mod_(ctx, "🔨 Usuario baneado", format!("**{}**\n**Razón:** {razon}", usuario.name)).await?;
    Ok(())
}

/// Desbanea a un usuario por su ID.
#[poise::command(slash_command, prefix_command, guild_only, required_permissions = "BAN_MEMBERS", default_member_permissions = "BAN_MEMBERS")]
pub async fn unban(
    ctx: Context<'_>,
    #[description = "ID del usuario"] id: String,
) -> Result<(), Error> {
    let guild = servidor(ctx)?;
    let objetivo = id
        .trim()
        .parse::<u64>()
        .map(UserId::new)
        .map_err(|_| aviso("Pon un ID de usuario válido."))?;
    guild.unban(ctx.http(), objetivo).await?;
    registrar(ctx, guild, estilo::VERDE, "✅ Unban", objetivo, &objetivo.to_string(), "Desbaneado").await?;
    estilo::ok(ctx, "Usuario desbaneado", format!("`{objetivo}`")).await?;
    Ok(())
}

/// Expulsa a un miembro del servidor.
#[poise::command(slash_command, prefix_command, guild_only, required_permissions = "KICK_MEMBERS", default_member_permissions = "KICK_MEMBERS")]
pub async fn kick(
    ctx: Context<'_>,
    #[description = "Miembro a expulsar"] usuario: serenity::User,
    #[description = "Razón"]
    #[rest]
    razon: Option<String>,
) -> Result<(), Error> {
    let guild = servidor(ctx)?;
    let miembro = guild
        .member(ctx.serenity_context(), usuario.id)
        .await
        .map_err(|_| aviso("Menciona a un usuario que esté en el servidor."))?;
    let parcial = validar_jerarquia(ctx, guild, usuario.id, Some(&miembro), false).await?;
    let razon = razon_o_defecto(razon);

    avisar(
        ctx,
        &usuario,
        format!("Fuiste expulsado de **{}**. Razón: {razon}", parcial.name),
    )
    .await;
    guild
        .kick_with_reason(ctx.http(), usuario.id, &format!("{razon} | Mod: {}", ctx.author().name))
        .await?;
    registrar(ctx, guild, estilo::ROJO, "👢 Kick", usuario.id, &usuario.name, &razon).await?;
    estilo::mod_(ctx, "👢 Usuario expulsado", format!("**{}**\n**Razón:** {razon}", usuario.name)).await?;
    Ok(())
}

/// Silencia (timeout) a un miembro durante unos minutos.
#[poise::command(slash_command, prefix_command, guild_only, aliases("timeout"), required_permissions = "MODERATE_MEMBERS", default_member_permissions = "MODERATE_MEMBERS")]
pub async fn mute(
    ctx: Context<'_>,
    #[description = "Miembro a silenciar"] usuario: serenity::User,
    #[description = "Minutos (1 a 40320)"]
    #[min = 1]
    #[max = 40320]
    minutos: i64,
    #[description = "Razón"]
    #[rest]
    razon: Option<String>,
) -> Result<(), Error> {
    let guild = servidor(ctx)?;
    let mut miembro = guild
        .member(ctx.serenity_context(), usuario.id)
        .await
        .map_err(|_| aviso("Menciona a un usuario que esté en el servidor."))?;
    validar_jerarquia(ctx, guild, usuario.id, Some(&miembro), false).await?;
    let razon = razon_o_defecto(razon);

    let hasta = Timestamp::from_unix_timestamp(Timestamp::now().unix_timestamp() + minutos * 60)
        .map_err(|_| aviso("No pude calcular la duración del silencio."))?;
    miembro
        .disable_communication_until_datetime(ctx.serenity_context(), hasta)
        .await?;
    registrar(
        ctx,
        guild,
        estilo::MIEL,
        "🔇 Timeout",
        usuario.id,
        &usuario.name,
        &format!("{minutos} min · {razon}"),
    )
    .await?;
    estilo::mod_(ctx, "🔇 Usuario silenciado", format!("**{}** · {minutos} min\n**Razón:** {razon}", usuario.name)).await?;
    Ok(())
}

/// Quita el silencio a un miembro.
#[poise::command(slash_command, prefix_command, guild_only, aliases("untimeout"), required_permissions = "MODERATE_MEMBERS", default_member_permissions = "MODERATE_MEMBERS")]
pub async fn unmute(
    ctx: Context<'_>,
    #[description = "Miembro"] usuario: serenity::User,
) -> Result<(), Error> {
    let guild = servidor(ctx)?;
    let mut miembro = guild
        .member(ctx.serenity_context(), usuario.id)
        .await
        .map_err(|_| aviso("Menciona a un usuario que esté en el servidor."))?;
    validar_jerarquia(ctx, guild, usuario.id, Some(&miembro), false).await?;
    miembro.enable_communication(ctx.serenity_context()).await?;
    estilo::ok(ctx, "Silencio quitado", format!("**{}** ya puede hablar.", usuario.name)).await?;
    Ok(())
}

/// Advierte a un usuario. El aviso queda en su historial.
#[poise::command(slash_command, prefix_command, guild_only, required_permissions = "MANAGE_MESSAGES", default_member_permissions = "MANAGE_MESSAGES")]
pub async fn warn(
    ctx: Context<'_>,
    #[description = "Usuario"] usuario: serenity::User,
    #[description = "Razón"]
    #[rest]
    razon: Option<String>,
) -> Result<(), Error> {
    let guild = servidor(ctx)?;
    let miembro = guild.member(ctx.serenity_context(), usuario.id).await.ok();
    let parcial = validar_jerarquia(ctx, guild, usuario.id, miembro.as_ref(), true).await?;
    let razon = razon_o_defecto(razon);

    let ahora = ahora_ms();
    ctx.data()
        .db
        .add_warn(
            guild.get(),
            usuario.id.get(),
            crate::db::Warn {
                reason: Some(razon.clone()),
                issued_by: Some(ctx.author().name.clone()),
                created_ms: Some(ahora),
            },
        )
        .await?;
    let total = ctx.data().db.warns(guild.get(), usuario.id.get()).await?.len();

    if miembro.is_some() {
        avisar(
            ctx,
            &usuario,
            format!("⚠️ Recibiste una advertencia en **{}**: {razon}", parcial.name),
        )
        .await;
    }
    registrar(ctx, guild, estilo::MIEL, "⚠️ Warn", usuario.id, &usuario.name, &razon).await?;
    estilo::responder(
        ctx,
        estilo::MIEL,
        "⚠️ Advertencia",
        format!("**{}** · {total} en total\n**Razón:** {razon}", usuario.name),
    )
    .await?;
    Ok(())
}

/// Muestra las últimas advertencias de un usuario.
#[poise::command(slash_command, prefix_command, guild_only, required_permissions = "MANAGE_MESSAGES", default_member_permissions = "MANAGE_MESSAGES")]
pub async fn warns(
    ctx: Context<'_>,
    #[description = "Usuario"] usuario: serenity::User,
) -> Result<(), Error> {
    let guild = servidor(ctx)?;
    let lista = ctx.data().db.warns(guild.get(), usuario.id.get()).await?;
    if lista.is_empty() {
        estilo::ok(ctx, "Sin advertencias", "Este usuario tiene el historial limpio.").await?;
        return Ok(());
    }
    let inicio = lista.len().saturating_sub(AVISOS_MOSTRADOS);
    let lineas: Vec<String> = lista
        .iter()
        .enumerate()
        .skip(inicio)
        .map(|(n, w)| {
            let cuando = w.created_ms.map(|ms| format!("<t:{}:f>", ms / 1000)).unwrap_or_else(|| "—".into());
            format!(
                "`{}.` {cuando} · {} (por {})",
                n + 1,
                recortar(w.reason.as_deref().unwrap_or("—"), 120),
                w.issued_by.as_deref().unwrap_or("?"),
            )
        })
        .collect();
    let embed = estilo::embed(
        estilo::MIEL,
        &format!("⚠️ Advertencias de {} ({})", usuario.name, lista.len()),
        &recortar(&lineas.join("\n"), 4000),
    );
    ctx.send(poise::CreateReply::default().embed(embed)).await?;
    Ok(())
}

/// Quita una advertencia por su número (ver `warns`).
#[poise::command(slash_command, prefix_command, guild_only, required_permissions = "MANAGE_MESSAGES", default_member_permissions = "MANAGE_MESSAGES")]
pub async fn delwarn(
    ctx: Context<'_>,
    #[description = "Usuario"] usuario: serenity::User,
    #[description = "Número de la advertencia"]
    #[min = 1]
    numero: i64,
) -> Result<(), Error> {
    let guild = servidor(ctx)?;
    let total = ctx.data().db.warns(guild.get(), usuario.id.get()).await?.len();
    if total == 0 {
        return Err(aviso("Ese usuario no tiene advertencias."));
    }
    let quedan = ctx
        .data()
        .db
        .borrar_warn(guild.get(), usuario.id.get(), numero)
        .await?
        .ok_or_else(|| aviso(format!("El número debe estar entre 1 y {total}.")))?;
    registrar(
        ctx,
        guild,
        estilo::ROJO,
        "🧹 Warn quitado",
        usuario.id,
        &usuario.name,
        &format!("#{numero}"),
    )
    .await?;
    estilo::ok(ctx, "Advertencia quitada", format!("Advertencia {numero} eliminada. Quedan **{quedan}**.")).await?;
    Ok(())
}

/// Borra todas las advertencias de un usuario.
#[poise::command(slash_command, prefix_command, guild_only, required_permissions = "MANAGE_MESSAGES", default_member_permissions = "MANAGE_MESSAGES")]
pub async fn clearwarns(
    ctx: Context<'_>,
    #[description = "Usuario"] usuario: serenity::User,
) -> Result<(), Error> {
    let guild = servidor(ctx)?;
    let borradas = ctx.data().db.borrar_warns(guild.get(), usuario.id.get()).await?;
    registrar(
        ctx,
        guild,
        estilo::MELOCOTON,
        "🧹 Warns borrados",
        usuario.id,
        &usuario.name,
        &format!("{borradas} advertencias"),
    )
    .await?;
    estilo::ok(ctx, "Advertencias borradas", format!("**{borradas}** eliminadas.")).await?;
    Ok(())
}

/// Borra los últimos N mensajes del canal (1 a 100). Solo los de menos de 14 días.
#[poise::command(slash_command, prefix_command, guild_only, aliases("limpiar"), required_permissions = "MANAGE_MESSAGES", default_member_permissions = "MANAGE_MESSAGES")]
pub async fn purge(
    ctx: Context<'_>,
    #[description = "Cantidad (1 a 100)"]
    #[min = 1]
    #[max = 100]
    cantidad: i64,
) -> Result<(), Error> {
    let canal = ctx.channel_id();
    // En modo prefijo, el propio comando aparece como el mensaje más reciente y no se borra.
    let comando: Option<MessageId> = match ctx {
        poise::Context::Prefix(p) => Some(p.msg.id),
        _ => None,
    };
    let pedir = cantidad as u8 + u8::from(comando.is_some());
    let recientes = canal
        .messages(ctx.serenity_context(), GetMessages::new().limit(pedir))
        .await?;

    let limite = ahora_ms() / 1000 - ANTIGUEDAD_BORRADO;
    let ids: Vec<MessageId> = recientes
        .iter()
        .filter(|m| Some(m.id) != comando)
        .filter(|m| m.timestamp.unix_timestamp() >= limite)
        .take(cantidad as usize)
        .map(|m| m.id)
        .collect();

    match ids.len() {
        0 => {}
        1 => canal.delete_message(ctx.http(), ids[0]).await?,
        _ => canal.delete_messages(ctx.http(), &ids).await?,
    }
    estilo::ok(ctx, "Mensajes borrados", format!("**{}** mensajes eliminados.", ids.len())).await?;
    Ok(())
}

pub fn commands() -> Vec<poise::Command<crate::Data, Error>> {
    vec![ban(), unban(), kick(), mute(), unmute(), warn(), warns(), delwarn(), clearwarns(), purge()]
}
