//! Música en canales de voz: reproduce desde un enlace o una búsqueda (requiere `yt-dlp` y `ffmpeg`).

use poise::serenity_prelude as serenity;
use songbird::input::{Input, YoutubeDl};

use crate::{errores::aviso, estilo, Context, Error};

/// Cliente HTTP compartido para yt-dlp.
fn http() -> reqwest::Client {
    static CLIENTE: std::sync::OnceLock<reqwest::Client> = std::sync::OnceLock::new();
    CLIENTE.get_or_init(reqwest::Client::new).clone()
}

fn servidor(ctx: Context<'_>) -> Result<serenity::GuildId, Error> {
    ctx.guild_id()
        .ok_or_else(|| aviso("Este comando solo funciona dentro de un servidor"))
}

async fn manager(ctx: Context<'_>) -> Result<std::sync::Arc<songbird::Songbird>, Error> {
    songbird::get(ctx.serenity_context())
        .await
        .ok_or_else(|| aviso("El sistema de voz no está disponible"))
}

/// Canal de voz en el que está el autor.
fn canal_del_autor(ctx: Context<'_>, guild: serenity::GuildId) -> Option<serenity::ChannelId> {
    ctx.cache()
        .guild(guild)
        .and_then(|g| g.voice_states.get(&ctx.author().id).and_then(|v| v.channel_id))
}

/// Reproduce una canción (enlace o búsqueda); si ya suena otra, la pone en cola.
#[poise::command(slash_command, prefix_command, guild_only)]
pub async fn play(
    ctx: Context<'_>,
    #[description = "Enlace o texto a buscar"]
    #[rest]
    consulta: String,
) -> Result<(), Error> {
    let guild = servidor(ctx)?;
    let Some(canal) = canal_del_autor(ctx, guild) else {
        return Err(aviso("Entra primero a un canal de voz"));
    };
    ctx.defer().await?;
    let m = manager(ctx).await?;
    let llamada = m
        .join(guild, canal)
        .await
        .map_err(|_| aviso("No pude unirme al canal de voz (¿permisos?)"))?;

    let consulta = consulta.trim().to_string();
    let fuente = if consulta.starts_with("http://") || consulta.starts_with("https://") {
        YoutubeDl::new(http(), consulta)
    } else {
        YoutubeDl::new_search(http(), consulta)
    };
    let mut entrada: Input = fuente.into();
    let titulo = match entrada.aux_metadata().await {
        Ok(meta) => meta.title.unwrap_or_else(|| "Canción".into()),
        Err(_) => return Err(aviso("No encontré nada para reproducir")),
    };
    let posicion = {
        let mut l = llamada.lock().await;
        l.enqueue_input(entrada).await;
        l.queue().len()
    };
    if posicion > 1 {
        estilo::ok(ctx, "En cola", format!("**{titulo}** · posición {}", posicion - 1)).await
    } else {
        estilo::ok(ctx, "🎶 Reproduciendo", format!("**{titulo}**")).await
    }
}

async fn con_cola<F>(ctx: Context<'_>, f: F) -> Result<(), Error>
where
    F: FnOnce(&songbird::tracks::TrackQueue) -> Result<String, Error>,
{
    let guild = servidor(ctx)?;
    let m = manager(ctx).await?;
    let llamada = m.get(guild).ok_or_else(|| aviso("No estoy en un canal de voz"))?;
    let l = llamada.lock().await;
    let texto = f(l.queue())?;
    drop(l);
    estilo::ok(ctx, "🎶 Música", texto).await
}

/// Salta la canción actual.
#[poise::command(slash_command, prefix_command, guild_only)]
pub async fn skip(ctx: Context<'_>) -> Result<(), Error> {
    con_cola(ctx, |q| {
        if q.is_empty() {
            return Err(aviso("No hay nada sonando"));
        }
        let _ = q.skip();
        Ok("Canción saltada".into())
    })
    .await
}

/// Pausa la reproducción.
#[poise::command(slash_command, prefix_command, guild_only)]
pub async fn pause(ctx: Context<'_>) -> Result<(), Error> {
    con_cola(ctx, |q| {
        q.pause().map_err(|_| aviso("No hay nada sonando"))?;
        Ok("Pausado".into())
    })
    .await
}

/// Reanuda la reproducción.
#[poise::command(slash_command, prefix_command, guild_only)]
pub async fn resume(ctx: Context<'_>) -> Result<(), Error> {
    con_cola(ctx, |q| {
        q.resume().map_err(|_| aviso("No hay nada pausado"))?;
        Ok("Reanudado".into())
    })
    .await
}

/// Detiene la música y vacía la cola.
#[poise::command(slash_command, prefix_command, guild_only)]
pub async fn stop(ctx: Context<'_>) -> Result<(), Error> {
    con_cola(ctx, |q| {
        q.stop();
        Ok("Cola vaciada".into())
    })
    .await
}

/// Muestra cuántas canciones hay en la cola.
#[poise::command(slash_command, prefix_command, guild_only)]
pub async fn queue(ctx: Context<'_>) -> Result<(), Error> {
    con_cola(ctx, |q| Ok(format!("Canciones en la cola (incluida la actual): **{}**", q.len()))).await
}

/// Hace que el bot salga del canal de voz.
#[poise::command(slash_command, prefix_command, guild_only)]
pub async fn leave(ctx: Context<'_>) -> Result<(), Error> {
    let guild = servidor(ctx)?;
    let m = manager(ctx).await?;
    if m.get(guild).is_none() {
        return Err(aviso("No estoy en un canal de voz"));
    }
    m.remove(guild).await.map_err(|_| aviso("No pude salir del canal"))?;
    estilo::ok(ctx, "👋 Hasta luego", "Salí del canal de voz").await
}

pub fn commands() -> Vec<poise::Command<crate::Data, Error>> {
    vec![play(), skip(), pause(), resume(), stop(), queue(), leave()]
}
