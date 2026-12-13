//! Comandos de economía (portados de `bot/slash/economy.py` y `bot/prefix/economy.py`).

use poise::serenity_prelude as serenity;

use crate::{economia as reglas, errores::aviso, estilo, Context, Error};

fn servidor(ctx: Context<'_>) -> Result<u64, Error> {
    Ok(ctx
        .guild_id()
        .ok_or_else(|| aviso("Este comando solo funciona dentro de un servidor"))?
        .get())
}

/// Convierte el resultado de la lógica en texto o en un aviso al usuario.
fn exigir(r: reglas::Resultado) -> Result<String, Error> {
    r.map_err(|motivo| aviso(motivo))
}

async fn responder(ctx: Context<'_>, titulo: &str, texto: &str) -> Result<(), Error> {
    let embed = estilo::embed(estilo::AMBAR, titulo, texto);
    ctx.send(poise::CreateReply::default().embed(embed)).await?;
    Ok(())
}

/// Ver tus monedas o las de otra persona.
#[poise::command(slash_command, prefix_command, guild_only, aliases("bal", "monedas"))]
pub async fn balance(
    ctx: Context<'_>,
    #[description = "Usuario"] usuario: Option<serenity::User>,
) -> Result<(), Error> {
    let g = servidor(ctx)?;
    let t = usuario.unwrap_or_else(|| ctx.author().clone());
    let saldo = ctx.data().db.saldo(g, t.id.get()).await?;
    let embed = estilo::embed(
        estilo::AMBAR,
        &format!("Saldo de {}", t.name),
        &format!("**{saldo}** monedas"),
    )
    .thumbnail(t.face());
    ctx.send(poise::CreateReply::default().embed(embed)).await?;
    Ok(())
}

/// Recompensa diaria con bono por racha.
#[poise::command(slash_command, prefix_command, guild_only)]
pub async fn daily(ctx: Context<'_>) -> Result<(), Error> {
    let g = servidor(ctx)?;
    let r = ctx
        .data()
        .db
        .daily(g, ctx.author().id.get(), reglas::ahora_ms())
        .await?;
    responder(ctx, "Recompensa diaria", &exigir(r)?).await
}

/// Trabajar por monedas (cada hora).
#[poise::command(slash_command, prefix_command, guild_only)]
pub async fn work(ctx: Context<'_>) -> Result<(), Error> {
    let g = servidor(ctx)?;
    let r = ctx
        .data()
        .db
        .work(g, ctx.author().id.get(), reglas::ahora_ms())
        .await?;
    responder(ctx, "Trabajo", &exigir(r)?).await
}

/// Transferir monedas a alguien.
#[poise::command(slash_command, prefix_command, guild_only, aliases("pagar"))]
pub async fn pay(
    ctx: Context<'_>,
    #[description = "Usuario"] usuario: serenity::User,
    #[description = "Cantidad"]
    #[min = 1]
    #[max = 1_000_000_000]
    cantidad: i64,
) -> Result<(), Error> {
    let g = servidor(ctx)?;
    if usuario.bot {
        return Err(aviso("Los bots no usan monedas."));
    }
    let nombre = usuario.name.clone();
    let r = ctx
        .data()
        .db
        .pay(g, ctx.author().id.get(), usuario.id.get(), cantidad, nombre)
        .await?;
    responder(ctx, "Transferencia", &exigir(r)?).await
}

/// Intentar robar monedas a alguien.
#[poise::command(slash_command, prefix_command, guild_only, aliases("robar"))]
pub async fn rob(
    ctx: Context<'_>,
    #[description = "Usuario"] usuario: serenity::User,
) -> Result<(), Error> {
    let g = servidor(ctx)?;
    if usuario.bot {
        return Err(aviso("No puedes robar a un bot."));
    }
    let nombre = usuario.name.clone();
    let r = ctx
        .data()
        .db
        .rob(g, ctx.author().id.get(), usuario.id.get(), nombre, reglas::ahora_ms())
        .await?;
    responder(ctx, "Robo", &exigir(r)?).await
}

/// Máquina tragamonedas (apuesta entre 10 y 10000).
#[poise::command(slash_command, prefix_command, guild_only, aliases("tragamonedas"))]
pub async fn slots(
    ctx: Context<'_>,
    #[description = "Apuesta"]
    #[min = 10]
    #[max = 10000]
    apuesta: i64,
) -> Result<(), Error> {
    let g = servidor(ctx)?;
    let r = ctx
        .data()
        .db
        .slots(g, ctx.author().id.get(), apuesta)
        .await?;
    responder(ctx, "Tragamonedas", &exigir(r)?).await
}

/// Top 10 de economía del servidor.
#[poise::command(slash_command, prefix_command, guild_only, aliases("ranking"))]
pub async fn top(ctx: Context<'_>) -> Result<(), Error> {
    let g = servidor(ctx)?;
    let filas = ctx.data().db.top(g, 10).await?;
    let descripcion = if filas.is_empty() {
        "Nadie tiene monedas todavía.".to_string()
    } else {
        const MEDALLAS: [&str; 3] = ["🥇", "🥈", "🥉"];
        filas
            .iter()
            .enumerate()
            .map(|(i, (usuario, saldo))| {
                let puesto = MEDALLAS
                    .get(i)
                    .map(|m| m.to_string())
                    .unwrap_or_else(|| format!("**{}.**", i + 1));
                format!("{puesto} <@{usuario}> — {saldo} 💰")
            })
            .collect::<Vec<_>>()
            .join("\n")
    };
    let embed = estilo::embed(estilo::AMBAR, "🏆 Top 10 Economía", &descripcion);
    ctx.send(poise::CreateReply::default().embed(embed)).await?;
    Ok(())
}

pub fn commands() -> Vec<poise::Command<crate::Data, Error>> {
    vec![balance(), daily(), work(), pay(), rob(), slots(), top()]
}
