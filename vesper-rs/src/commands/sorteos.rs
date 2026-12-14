//! Comandos de sorteos (portados de `bot/slash/giveaways.py`).
//! En modo prefijo el premio es una sola palabra: `!giveaway start 1h Nitro`.
//! Con `/giveaway start` el premio puede tener espacios.

use poise::serenity_prelude as serenity;

use crate::{errores::aviso, estilo, sorteos, Context, Error};

fn servidor(ctx: Context<'_>) -> Result<serenity::GuildId, Error> {
    ctx.guild_id()
        .ok_or_else(|| aviso("Este comando solo funciona dentro de un servidor"))
}

fn id_de_mensaje(texto: &str) -> Result<u64, Error> {
    texto
        .trim()
        .parse::<u64>()
        .map_err(|_| aviso("Pon el ID del mensaje del sorteo."))
}

/// Grupo de comandos de sorteos.
#[poise::command(
    slash_command,
    prefix_command,
    guild_only,
    subcommands("start", "end", "reroll"),
    subcommand_required,
    required_permissions = "MANAGE_GUILD",
    default_member_permissions = "MANAGE_GUILD"
)]
pub async fn giveaway(_ctx: Context<'_>) -> Result<(), Error> {
    Ok(())
}

/// Crea un sorteo en este canal.
#[poise::command(
    slash_command,
    prefix_command,
    guild_only,
    required_permissions = "MANAGE_GUILD",
    default_member_permissions = "MANAGE_GUILD"
)]
pub async fn start(
    ctx: Context<'_>,
    #[description = "Duración, ej. 30m, 2h, 1d"] tiempo: String,
    #[description = "Premio"] premio: String,
    #[description = "Número de ganadores (1 a 10)"]
    #[min = 1]
    #[max = 10]
    ganadores: Option<i64>,
) -> Result<(), Error> {
    let g = servidor(ctx)?;
    let premio = premio.trim();
    if premio.is_empty() || premio.chars().count() > 200 {
        return Err(aviso("El premio debe tener entre 1 y 200 caracteres."));
    }
    let resultado = sorteos::crear(
        ctx.serenity_context(),
        &ctx.data().db,
        sorteos::NuevoSorteo {
            guild: g,
            canal: ctx.channel_id(),
            host: ctx.author().id,
            tiempo: &tiempo,
            premio,
            ganadores: ganadores.unwrap_or(1),
        },
    )
    .await?;
    match resultado {
        Ok(()) => {
            if let poise::Context::Application(_) = ctx {
                estilo::ok(ctx, "Sorteo creado", "El sorteo ya está en marcha.").await?;
            }
            Ok(())
        }
        Err(motivo) => Err(aviso(motivo)),
    }
}

/// Termina un sorteo ahora.
#[poise::command(
    slash_command,
    prefix_command,
    guild_only,
    required_permissions = "MANAGE_GUILD",
    default_member_permissions = "MANAGE_GUILD"
)]
pub async fn end(
    ctx: Context<'_>,
    #[description = "ID del mensaje del sorteo"] mensaje_id: String,
) -> Result<(), Error> {
    let g = servidor(ctx)?;
    let sorteo = ctx
        .data()
        .db
        .sorteo_por_mensaje(id_de_mensaje(&mensaje_id)?)
        .await?
        .filter(|s| s.guild == g.get())
        .ok_or_else(|| aviso("No encontré un sorteo con ese ID."))?;
    if sorteo.terminado {
        return Err(aviso("Ese sorteo ya terminó."));
    }
    sorteos::finalizar(ctx.serenity_context(), &ctx.data().db, &sorteo, crate::economia::ahora_ms()).await?;
    estilo::ok(ctx, "Sorteo terminado", "Se ha cerrado el sorteo.").await?;
    Ok(())
}

/// Elige otro ganador entre los participantes.
#[poise::command(
    slash_command,
    prefix_command,
    guild_only,
    required_permissions = "MANAGE_GUILD",
    default_member_permissions = "MANAGE_GUILD"
)]
pub async fn reroll(
    ctx: Context<'_>,
    #[description = "ID del mensaje del sorteo"] mensaje_id: String,
) -> Result<(), Error> {
    let g = servidor(ctx)?;
    let sorteo = ctx
        .data()
        .db
        .sorteo_por_mensaje(id_de_mensaje(&mensaje_id)?)
        .await?
        .filter(|s| s.guild == g.get())
        .ok_or_else(|| aviso("No encontré un sorteo con ese ID."))?;
    if !sorteo.terminado {
        return Err(aviso("Ese sorteo sigue activo."));
    }
    sorteos::reroll(ctx.serenity_context(), &ctx.data().db, &sorteo)
        .await?
        .map_err(aviso)?;
    if let poise::Context::Application(_) = ctx {
        estilo::ok(ctx, "Nuevo ganador", "Se ha elegido otro ganador.").await?;
    }
    Ok(())
}

pub fn commands() -> Vec<poise::Command<crate::Data, Error>> {
    vec![giveaway()]
}
