//! Comandos de configuración del AutoMod (portados de `bot/prefix/moderation.py`).
//!
//! `unreachable_code` se silencia aquí: poise lo genera en los comandos con `#[rest]`.
#![allow(unreachable_code)]

use crate::{
    automod::config::{aplicar_preset, AutomodConfig, Modulos, Nivel},
    errores::aviso,
    estilo, Context, Error,
};

const MODULOS: [&str; 7] = ["badwords", "spam", "invites", "links", "caps", "mentions", "raid"];

fn servidor(ctx: Context<'_>) -> Result<u64, Error> {
    Ok(ctx
        .guild_id()
        .ok_or_else(|| aviso("Este comando solo funciona dentro de un servidor"))?
        .get())
}

fn marca(encendido: bool) -> &'static str {
    if encendido { "🟢 on" } else { "🔴 off" }
}

fn set_modulo(m: &mut Modulos, clave: &str, valor: bool) {
    match clave {
        "badwords" => m.badwords = valor,
        "spam" => m.spam = valor,
        "invites" => m.invites = valor,
        "links" => m.links = valor,
        "caps" => m.caps = valor,
        "mentions" => m.mentions = valor,
        "raid" => m.raid = valor,
        _ => {}
    }
}

fn resumen(cfg: &AutomodConfig) -> String {
    let m = &cfg.modules;
    format!(
        "**Estado:** {}\n\n**Módulos**\n\
         • badwords (palabras prohibidas): {}\n• spam: {}\n• invites (invitaciones): {}\n\
         • links: {}\n• caps (mayúsculas): {}\n• mentions (menciones): {}\n• raid: {}\n\n\
         **Palabras prohibidas:** {}\n**Dominios permitidos:** {}\n**Canales ignorados:** {}",
        if cfg.enabled { "🟢 activado" } else { "🔴 desactivado" },
        marca(m.badwords),
        marca(m.spam),
        marca(m.invites),
        marca(m.links),
        marca(m.caps),
        marca(m.mentions),
        marca(m.raid),
        cfg.bad_words.len(),
        cfg.allowed_domains.len(),
        cfg.ignored_channels.len(),
    )
}

/// Muestra el estado del AutoMod o lo enciende/apaga.
#[poise::command(
    slash_command,
    prefix_command,
    guild_only,
    required_permissions = "MANAGE_GUILD",
    default_member_permissions = "MANAGE_GUILD"
)]
pub async fn automod(
    ctx: Context<'_>,
    #[description = "on, off, o vacío para ver el estado"] accion: Option<String>,
) -> Result<(), Error> {
    let g = servidor(ctx)?;
    let mut cfg = ctx.data().db.automod_config(g).await?;
    match accion.unwrap_or_default().trim().to_lowercase().as_str() {
        "" => {
            let embed = estilo::embed(estilo::MELOCOTON, "🛡️ AutoMod", &resumen(&cfg));
            ctx.send(poise::CreateReply::default().embed(embed)).await?;
        }
        "on" => {
            cfg.enabled = true;
            ctx.data().db.guardar_automod(g, cfg).await?;
            estilo::ok(ctx, "AutoMod", "AutoMod **encendido**.").await?;
        }
        "off" => {
            cfg.enabled = false;
            ctx.data().db.guardar_automod(g, cfg).await?;
            estilo::responder(ctx, estilo::CORAL, "🔴 AutoMod", "AutoMod **apagado**.").await?;
        }
        _ => return Err(aviso("Usa `on` u `off`, o déjalo vacío para ver el estado.")),
    }
    Ok(())
}

/// Enciende o apaga un módulo del AutoMod.
#[poise::command(
    slash_command,
    prefix_command,
    guild_only,
    required_permissions = "MANAGE_GUILD",
    default_member_permissions = "MANAGE_GUILD"
)]
pub async fn modulo(
    ctx: Context<'_>,
    #[description = "Módulo: badwords, spam, invites, links, caps, mentions, raid"] clave: String,
    #[description = "on u off"] estado: String,
) -> Result<(), Error> {
    let g = servidor(ctx)?;
    let clave = clave.trim().to_lowercase();
    if !MODULOS.contains(&clave.as_str()) {
        return Err(aviso(format!("Módulos válidos: {}", MODULOS.join(", "))));
    }
    let encendido = match estado.trim().to_lowercase().as_str() {
        "on" => true,
        "off" => false,
        _ => return Err(aviso("Usa `on` u `off`.")),
    };
    let mut cfg = ctx.data().db.automod_config(g).await?;
    set_modulo(&mut cfg.modules, &clave, encendido);
    ctx.data().db.guardar_automod(g, cfg).await?;
    estilo::ok(ctx, "AutoMod", format!("**{clave}** → {}", marca(encendido))).await?;
    Ok(())
}

/// Añade una palabra prohibida. Un `*` al final la convierte en prefijo.
#[poise::command(
    slash_command,
    prefix_command,
    guild_only,
    rename = "add-word",
    required_permissions = "MANAGE_GUILD",
    default_member_permissions = "MANAGE_GUILD"
)]
pub async fn add_word(
    ctx: Context<'_>,
    #[description = "Palabra (* al final = prefijo)"]
    #[rest]
    palabra: String,
) -> Result<(), Error> {
    let g = servidor(ctx)?;
    let p = palabra.trim().to_lowercase();
    if p.is_empty() {
        return Err(aviso("Escribe la palabra."));
    }
    if p.chars().count() > 60 {
        return Err(aviso("La palabra no puede pasar de 60 caracteres."));
    }
    let mut cfg = ctx.data().db.automod_config(g).await?;
    if cfg.bad_words.contains(&p) {
        return Err(aviso("Esa palabra ya está en la lista."));
    }
    cfg.bad_words.push(p.clone());
    ctx.data().db.guardar_automod(g, cfg).await?;
    estilo::ok(ctx, "Palabra añadida", format!("`{p}`")).await?;
    Ok(())
}

/// Quita una palabra de la lista prohibida.
#[poise::command(
    slash_command,
    prefix_command,
    guild_only,
    rename = "remove-word",
    required_permissions = "MANAGE_GUILD",
    default_member_permissions = "MANAGE_GUILD"
)]
pub async fn remove_word(
    ctx: Context<'_>,
    #[description = "Palabra exacta, como aparece en list-words"]
    #[rest]
    palabra: String,
) -> Result<(), Error> {
    let g = servidor(ctx)?;
    let p = palabra.trim().to_lowercase();
    let mut cfg = ctx.data().db.automod_config(g).await?;
    let antes = cfg.bad_words.len();
    cfg.bad_words.retain(|w| *w != p);
    if cfg.bad_words.len() == antes {
        return Err(aviso("Esa palabra no está en la lista."));
    }
    ctx.data().db.guardar_automod(g, cfg).await?;
    estilo::responder(ctx, estilo::AMBAR, "🗑️ Palabra quitada", format!("`{p}`")).await?;
    Ok(())
}

/// Muestra las palabras prohibidas del servidor.
#[poise::command(
    slash_command,
    prefix_command,
    guild_only,
    rename = "list-words",
    required_permissions = "MANAGE_GUILD",
    default_member_permissions = "MANAGE_GUILD"
)]
pub async fn list_words(ctx: Context<'_>) -> Result<(), Error> {
    let g = servidor(ctx)?;
    let cfg = ctx.data().db.automod_config(g).await?;
    let texto = if cfg.bad_words.is_empty() {
        "Sin palabras prohibidas.".to_string()
    } else {
        let lista = cfg.bad_words.iter().map(|w| format!("`{w}`")).collect::<Vec<_>>().join(" · ");
        lista.chars().take(3900).collect()
    };
    let embed = estilo::embed(estilo::MELOCOTON, "🚫 Palabras prohibidas", &texto);
    ctx.send(poise::CreateReply::default().embed(embed)).await?;
    Ok(())
}

/// Hace que el AutoMod ignore (o vuelva a vigilar) el canal en el que escribes.
#[poise::command(
    slash_command,
    prefix_command,
    guild_only,
    rename = "ignorechannel",
    required_permissions = "MANAGE_GUILD",
    default_member_permissions = "MANAGE_GUILD"
)]
pub async fn ignorar_canal(ctx: Context<'_>) -> Result<(), Error> {
    let g = servidor(ctx)?;
    let canal = ctx.channel_id().get().to_string();
    let mut cfg = ctx.data().db.automod_config(g).await?;
    let mensaje = if let Some(pos) = cfg.ignored_channels.iter().position(|c| *c == canal) {
        cfg.ignored_channels.remove(pos);
        "👀 Vuelvo a vigilar este canal."
    } else {
        cfg.ignored_channels.push(canal);
        "🙈 Ignoro este canal."
    };
    ctx.data().db.guardar_automod(g, cfg).await?;
    estilo::info(ctx, "AutoMod", mensaje).await?;
    Ok(())
}

/// Aplica una configuración lista: `basico` o `estricto`.
#[poise::command(
    slash_command,
    prefix_command,
    guild_only,
    required_permissions = "MANAGE_GUILD",
    default_member_permissions = "MANAGE_GUILD"
)]
pub async fn preset(
    ctx: Context<'_>,
    #[description = "basico o estricto"] nivel: String,
) -> Result<(), Error> {
    let g = servidor(ctx)?;
    let nivel = Nivel::desde(&nivel.trim().to_lowercase())
        .ok_or_else(|| aviso("Usa `basico` o `estricto`."))?;
    let mut cfg = ctx.data().db.automod_config(g).await?;
    aplicar_preset(&mut cfg, nivel);
    ctx.data().db.guardar_automod(g, cfg).await?;
    let nombre = match nivel {
        Nivel::Basico => "básico",
        Nivel::Estricto => "estricto",
    };
    estilo::ok(ctx, "Preset aplicado", format!("Preset **{nombre}** activo.")).await?;
    Ok(())
}

pub fn commands() -> Vec<poise::Command<crate::Data, Error>> {
    vec![automod(), modulo(), preset(), add_word(), remove_word(), list_words(), ignorar_canal()]
}
