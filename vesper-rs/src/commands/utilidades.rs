//! Utilidades: encuestas, recordatorios, roles por reacción, starboard y canales de log.

use poise::serenity_prelude as serenity;

use crate::{
    economia::ahora_ms,
    errores::aviso,
    estilo,
    sorteos::parsear_duracion,
    Context, Error,
};

const NUMEROS: [&str; 10] = ["1️⃣", "2️⃣", "3️⃣", "4️⃣", "5️⃣", "6️⃣", "7️⃣", "8️⃣", "9️⃣", "🔟"];
const MAX_RECORDATORIOS: i64 = 20;
const MAX_RECORDATORIO_MS: i64 = 365 * 86_400_000;

fn servidor(ctx: Context<'_>) -> Result<serenity::GuildId, Error> {
    ctx.guild_id()
        .ok_or_else(|| aviso("Este comando solo funciona dentro de un servidor"))
}

/// Crea una encuesta con reacciones. Sin opciones es de sí/no.
#[poise::command(slash_command, prefix_command, guild_only)]
pub async fn poll(
    ctx: Context<'_>,
    #[description = "Pregunta"] pregunta: String,
    #[description = "Opciones separadas por | (máximo 10)"] opciones: Option<String>,
) -> Result<(), Error> {
    let lista: Vec<String> = opciones
        .as_deref()
        .unwrap_or("")
        .split('|')
        .map(|o| o.trim().to_string())
        .filter(|o| !o.is_empty())
        .collect();
    if lista.len() == 1 || lista.len() > NUMEROS.len() {
        return Err(aviso("Pon entre 2 y 10 opciones separadas por |, o ninguna para sí/no"));
    }
    let (descripcion, emojis): (String, Vec<&str>) = if lista.is_empty() {
        ("Reacciona con ✅ o ❌".into(), vec!["✅", "❌"])
    } else {
        let texto = lista
            .iter()
            .enumerate()
            .map(|(i, o)| format!("{} {o}", NUMEROS[i]))
            .collect::<Vec<_>>()
            .join("\n");
        (texto, NUMEROS[..lista.len()].to_vec())
    };
    let embed = estilo::embed(estilo::AMBAR, &format!("📊 {pregunta}"), &descripcion);
    let respuesta = ctx.send(poise::CreateReply::default().embed(embed)).await?;
    let mensaje = respuesta.message().await?;
    for e in emojis {
        mensaje.react(ctx, serenity::ReactionType::Unicode(e.to_string())).await?;
    }
    Ok(())
}

/// Te recuerda algo pasado un tiempo (30m, 2h, 1d, 1h30m).
#[poise::command(slash_command, prefix_command)]
pub async fn remind(
    ctx: Context<'_>,
    #[description = "Dentro de cuánto, p. ej. 30m, 2h, 1d"] tiempo: String,
    #[description = "Qué quieres recordar"] #[rest] texto: String,
) -> Result<(), Error> {
    let ms = parsear_duracion(&tiempo);
    if ms < 10_000 || ms > MAX_RECORDATORIO_MS {
        return Err(aviso("Usa un tiempo entre 10s y 1 año, por ejemplo 30m, 2h o 1d"));
    }
    if texto.chars().count() > 500 {
        return Err(aviso("El recordatorio es demasiado largo (máximo 500 caracteres)"));
    }
    let db = &ctx.data().db;
    if db.contar_recordatorios(ctx.author().id.get()).await? >= MAX_RECORDATORIOS {
        return Err(aviso("Ya tienes 20 recordatorios pendientes"));
    }
    let due = ahora_ms() + ms;
    let id = db
        .crear_recordatorio(ctx.author().id.get(), ctx.channel_id().get(), texto, due)
        .await?;
    estilo::ok(ctx, "Recordatorio creado", format!("Te avisaré <t:{}:R>. (id `{id}`)", due / 1000)).await
}

/// Lista tus recordatorios pendientes.
#[poise::command(slash_command, prefix_command)]
pub async fn reminders(ctx: Context<'_>) -> Result<(), Error> {
    let lista = ctx.data().db.recordatorios_de(ctx.author().id.get()).await?;
    if lista.is_empty() {
        return estilo::info(ctx, "⏰ Recordatorios", "No tienes recordatorios pendientes.").await;
    }
    let texto = lista
        .iter()
        .map(|r| format!("`{}` · <t:{}:R> · {}", r.id, r.due_ms / 1000, r.texto))
        .collect::<Vec<_>>()
        .join("\n");
    estilo::info(ctx, "⏰ Recordatorios", texto).await
}

/// Cancela uno de tus recordatorios.
#[poise::command(slash_command, prefix_command, rename = "remind-cancel")]
pub async fn remind_cancel(
    ctx: Context<'_>,
    #[description = "Id del recordatorio"] id: i64,
) -> Result<(), Error> {
    if ctx.data().db.borrar_recordatorio(id, Some(ctx.author().id.get())).await? {
        estilo::ok(ctx, "Recordatorio cancelado", format!("`{id}`")).await
    } else {
        Err(aviso("No encontré un recordatorio tuyo con ese id"))
    }
}

/// Da un rol a quien reaccione con un emoji a un mensaje.
#[poise::command(
    slash_command,
    prefix_command,
    guild_only,
    rename = "reactionrole-add",
    required_permissions = "MANAGE_ROLES",
    default_member_permissions = "MANAGE_ROLES"
)]
pub async fn reactionrole_add(
    ctx: Context<'_>,
    #[description = "Mensaje (id) en este canal"] mensaje: serenity::MessageId,
    #[description = "Emoji"] emoji: String,
    #[description = "Rol que se entrega"] rol: serenity::Role,
) -> Result<(), Error> {
    let guild = servidor(ctx)?;
    let emoji = emoji.trim().to_string();
    let reaccion = serenity::ReactionType::try_from(emoji.as_str())
        .map_err(|_| aviso("No reconozco ese emoji"))?;
    // El bot no puede dar un rol que está por encima del suyo.
    let yo = ctx.cache().current_user().id;
    let bot = guild.member(ctx, yo).await?;
    let pg = guild.to_partial_guild(ctx).await?;
    let mi_pos = bot.roles.iter().filter_map(|r| pg.roles.get(r)).map(|r| r.position).max().unwrap_or(0);
    if rol.position >= mi_pos || rol.managed {
        return Err(aviso("No puedo entregar ese rol: está por encima del mío o lo gestiona una integración"));
    }
    let msg = ctx
        .channel_id()
        .message(ctx, mensaje)
        .await
        .map_err(|_| aviso("No encontré ese mensaje en este canal"))?;
    msg.react(ctx, reaccion.clone())
        .await
        .map_err(|_| aviso("No pude reaccionar con ese emoji"))?;
    ctx.data()
        .db
        .fijar_rol_reaccion(guild.get(), mensaje.get(), reaccion.to_string(), rol.id.get())
        .await?;
    estilo::ok(ctx, "Rol por reacción", format!("{reaccion} entrega <@&{}>", rol.id)).await
}

/// Quita un rol por reacción.
#[poise::command(
    slash_command,
    prefix_command,
    guild_only,
    rename = "reactionrole-remove",
    required_permissions = "MANAGE_ROLES",
    default_member_permissions = "MANAGE_ROLES"
)]
pub async fn reactionrole_remove(
    ctx: Context<'_>,
    #[description = "Mensaje (id)"] mensaje: serenity::MessageId,
    #[description = "Emoji"] emoji: String,
) -> Result<(), Error> {
    let reaccion = serenity::ReactionType::try_from(emoji.trim())
        .map_err(|_| aviso("No reconozco ese emoji"))?;
    if ctx.data().db.borrar_rol_reaccion(mensaje.get(), reaccion.to_string()).await? {
        estilo::ok(ctx, "Rol por reacción quitado", reaccion.to_string()).await
    } else {
        Err(aviso("Ese mensaje no tenía un rol con ese emoji"))
    }
}

/// Lista los roles por reacción del servidor.
#[poise::command(slash_command, prefix_command, guild_only, rename = "reactionrole-list")]
pub async fn reactionrole_list(ctx: Context<'_>) -> Result<(), Error> {
    let guild = servidor(ctx)?;
    let lista = ctx.data().db.roles_reaccion_de(guild.get()).await?;
    if lista.is_empty() {
        return estilo::info(ctx, "🎭 Roles por reacción", "No hay ninguno configurado.").await;
    }
    let texto = lista
        .iter()
        .map(|(m, e, r)| format!("mensaje `{m}` · {e} → <@&{r}>"))
        .collect::<Vec<_>>()
        .join("\n");
    estilo::info(ctx, "🎭 Roles por reacción", texto).await
}

/// Configura el starboard: canal y estrellas mínimas.
#[poise::command(
    slash_command,
    prefix_command,
    guild_only,
    rename = "starboard-setup",
    required_permissions = "MANAGE_GUILD",
    default_member_permissions = "MANAGE_GUILD"
)]
pub async fn starboard_setup(
    ctx: Context<'_>,
    #[description = "Canal del starboard"] canal: serenity::ChannelId,
    #[description = "Estrellas mínimas (por defecto 3)"] minimo: Option<i64>,
) -> Result<(), Error> {
    let guild = servidor(ctx)?;
    let minimo = minimo.unwrap_or(3);
    if !(1..=50).contains(&minimo) {
        return Err(aviso("El mínimo debe estar entre 1 y 50"));
    }
    ctx.data().db.fijar_starboard(guild.get(), canal.get(), minimo).await?;
    estilo::ok(ctx, "Starboard", format!("<#{canal}> · mínimo {minimo} ⭐")).await
}

#[derive(poise::ChoiceParameter)]
pub enum CategoriaLog {
    #[name = "Mensajes (borrados y editados)"]
    Mensajes,
    #[name = "Miembros (entradas y salidas)"]
    Miembros,
    #[name = "Moderación"]
    Moderacion,
    #[name = "General (respaldo de todas)"]
    General,
}

/// Elige el canal donde se registran los eventos de una categoría.
#[poise::command(
    slash_command,
    prefix_command,
    guild_only,
    rename = "logs-channel",
    required_permissions = "MANAGE_GUILD",
    default_member_permissions = "MANAGE_GUILD"
)]
pub async fn logs_channel(
    ctx: Context<'_>,
    #[description = "Categoría de log"] categoria: CategoriaLog,
    #[description = "Canal"] canal: serenity::ChannelId,
) -> Result<(), Error> {
    let guild = servidor(ctx)?;
    let clave = match categoria {
        CategoriaLog::Mensajes => "mensajes",
        CategoriaLog::Miembros => "miembros",
        CategoriaLog::Moderacion => "moderacion",
        CategoriaLog::General => "*",
    };
    ctx.data().db.fijar_canal_log(guild.get(), clave, canal.get()).await?;
    estilo::ok(ctx, "Canal de logs", format!("`{clave}` → <#{canal}>")).await
}

pub fn commands() -> Vec<poise::Command<crate::Data, Error>> {
    vec![
        poll(),
        remind(),
        reminders(),
        remind_cancel(),
        reactionrole_add(),
        reactionrole_remove(),
        reactionrole_list(),
        starboard_setup(),
        logs_channel(),
    ]
}
