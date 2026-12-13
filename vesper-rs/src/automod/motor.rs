//! Motor del AutoMod: detecta la infracción y aplica el castigo.
//! Orden igual que en Python: spam, palabras, invitaciones, enlaces, menciones y mayúsculas.

use std::{collections::{HashMap, HashSet}, sync::Mutex, time::Duration};

use poise::serenity_prelude::{
    self as serenity, ChannelId, CreateMessage, Mentionable, Message, MessageId, PartialGuild,
    Permissions, Timestamp, UserId, Member,
};
use tracing::error;

use crate::{
    automod::{config::AutomodConfig, reglas},
    db::Warn,
    economia::ahora_ms,
    estilo, permisos, registro, Data, Error,
};

/// Estado en memoria del anti-spam: mensajes recientes por (servidor, usuario).
#[derive(Default)]
pub struct Estado {
    spam: Mutex<HashMap<(u64, u64), Vec<Entrada>>>,
    /// Resultado del AutoMod para mensajes de comando, para no revisarlos dos veces.
    revisados: Mutex<HashMap<MessageId, bool>>,
}

impl Estado {
    pub fn guardar_resultado(&self, id: MessageId, sancionado: bool) {
        let mut mapa = match self.revisados.lock() {
            Ok(m) => m,
            Err(p) => p.into_inner(),
        };
        mapa.insert(id, sancionado);
    }

    /// Saca el resultado guardado (si lo hay) para ese mensaje.
    pub fn tomar_resultado(&self, id: MessageId) -> Option<bool> {
        let mut mapa = match self.revisados.lock() {
            Ok(m) => m,
            Err(p) => p.into_inner(),
        };
        mapa.remove(&id)
    }
}

#[derive(Clone)]
struct Entrada {
    ts: i64,
    id: MessageId,
    canal: ChannelId,
    contenido: String,
}

enum Infraccion {
    Spam(Vec<Entrada>),
    Palabra(reglas::Coincidencia),
    Invitacion,
    Enlace,
    Menciones,
    Mayusculas,
}

impl Infraccion {
    /// Título del log y motivo que se muestra en el canal.
    fn descripcion(&self) -> (&'static str, &'static str) {
        match self {
            Self::Spam(_) => ("spam", "detecté spam."),
            Self::Palabra(_) => ("palabra prohibida (lista)", "ese lenguaje no está permitido aquí."),
            Self::Invitacion => ("invitación", "no se permiten invitaciones a otros servidores."),
            Self::Enlace => ("link no permitido", "no se permiten links en este servidor."),
            Self::Menciones => ("menciones masivas", "no hagas menciones masivas."),
            Self::Mayusculas => ("exceso de mayúsculas", "baja el volumen, demasiadas mayúsculas."),
        }
    }
}

/// Revisa un mensaje. Devuelve `true` si el AutoMod lo sancionó (y no debe seguir procesándose).
pub async fn run_automod(
    ctx: &serenity::Context,
    msg: &Message,
    data: &Data,
    es_edicion: bool,
) -> Result<bool, Error> {
    if msg.author.bot {
        return Ok(false);
    }
    let Some(guild) = msg.guild_id else {
        return Ok(false);
    };
    let cfg = data.db.automod_config(guild.get()).await?;
    if !cfg.enabled || ignorado_sin_consultas(msg, &cfg) {
        return Ok(false);
    }

    // Primero se detecta (sin llamadas a la API) y solo después se comprueban permisos.
    let Some(infraccion) = detectar(msg, &cfg, data, es_edicion) else {
        return Ok(false);
    };

    let parcial = guild.to_partial_guild(&ctx.http).await?;
    let autor = match guild.member(ctx, msg.author.id).await {
        Ok(m) => m,
        Err(_) => return Ok(false),
    };
    // Quien puede gestionar mensajes queda fuera del AutoMod.
    if parcial.member_permissions(&autor).contains(Permissions::MANAGE_MESSAGES) {
        return Ok(false);
    }
    // Sin permiso para borrar, el bot no puede hacer nada útil.
    let bot_id = ctx.cache.current_user().id;
    let bot = match guild.member(ctx, bot_id).await {
        Ok(m) => m,
        Err(_) => return Ok(false),
    };
    if !parcial.member_permissions(&bot).contains(Permissions::MANAGE_MESSAGES) {
        return Ok(false);
    }

    match infraccion {
        Infraccion::Spam(entradas) => sancionar_spam(ctx, data, msg, &cfg, &parcial, entradas).await?,
        otra => castigar(ctx, data, msg, &cfg, &parcial, otra).await?,
    }
    Ok(true)
}

/// Canales y roles ignorados. Se comprueba antes de cualquier otra cosa, sin llamadas a la API.
/// (Python también ignora categorías de canal; esa comprobación requiere consultar el canal y no está aún.)
fn ignorado_sin_consultas(msg: &Message, cfg: &AutomodConfig) -> bool {
    if cfg.ignored_channels.contains(&msg.channel_id.get().to_string()) {
        return true;
    }
    msg.member.as_ref().map_or(false, |m| {
        m.roles
            .iter()
            .any(|r| cfg.ignored_roles.contains(&r.get().to_string()))
    })
}

fn detectar(msg: &Message, cfg: &AutomodConfig, data: &Data, es_edicion: bool) -> Option<Infraccion> {
    let texto = msg.content.as_str();
    let m = &cfg.modules;
    let s = &cfg.settings;

    // Como en Python, las ediciones no cuentan para el anti-spam.
    if m.spam && !es_edicion {
        if let Some(entradas) = registrar_spam(msg, s.spam_seconds, s.spam_messages, data) {
            return Some(Infraccion::Spam(entradas));
        }
    }
    if m.badwords && !cfg.bad_words.is_empty() {
        if let Some(c) = reglas::buscar_palabra(&reglas::normalizar(texto), &cfg.bad_words) {
            return Some(Infraccion::Palabra(c));
        }
    }
    if m.invites && reglas::es_invitacion(texto) {
        return Some(Infraccion::Invitacion);
    }
    if m.links && reglas::enlace_no_permitido(texto, &cfg.allowed_domains) {
        return Some(Infraccion::Enlace);
    }
    if m.mentions {
        let usuarios: HashSet<UserId> = msg.mentions.iter().map(|u| u.id).collect();
        let total = usuarios.len() as i64 + msg.mention_roles.len() as i64;
        if total >= s.max_mentions {
            return Some(Infraccion::Menciones);
        }
    }
    if m.caps && reglas::gritando(texto, s.caps_percent, s.caps_min_length) {
        return Some(Infraccion::Mayusculas);
    }
    None
}

/// Anti-spam: devuelve los mensajes implicados cuando hay demasiados en la ventana
/// o el mismo texto tres veces.
fn registrar_spam(msg: &Message, segundos: i64, maximo: i64, data: &Data) -> Option<Vec<Entrada>> {
    let clave = (msg.guild_id?.get(), msg.author.id.get());
    let ahora = ahora_ms();
    let texto = msg.content.clone();

    let mut mapa = match data.automod.spam.lock() {
        Ok(m) => m,
        Err(p) => p.into_inner(),
    };
    let mut arr: Vec<Entrada> = mapa
        .get(&clave)
        .map(|v| {
            v.iter()
                .filter(|x| ahora - x.ts < segundos * 1000)
                .cloned()
                .collect()
        })
        .unwrap_or_default();
    arr.push(Entrada {
        ts: ahora,
        id: msg.id,
        canal: msg.channel_id,
        contenido: texto.clone(),
    });
    let repetidos = if texto.is_empty() {
        0
    } else {
        arr.iter().filter(|x| x.contenido == texto).count()
    };
    if arr.len() as i64 >= maximo || repetidos >= 3 {
        mapa.remove(&clave);
        return Some(arr);
    }
    mapa.insert(clave, arr);
    None
}

async fn sancionar_spam(
    ctx: &serenity::Context,
    data: &Data,
    msg: &Message,
    cfg: &AutomodConfig,
    parcial: &PartialGuild,
    entradas: Vec<Entrada>,
) -> Result<(), Error> {
    let total = entradas.len();
    let mut por_canal: HashMap<ChannelId, Vec<MessageId>> = HashMap::new();
    for e in &entradas {
        por_canal.entry(e.canal).or_default().push(e.id);
    }
    for (canal, ids) in por_canal {
        for trozo in ids.chunks(100) {
            if let Err(e) = borrar_mensajes(ctx, canal, trozo).await {
                error!("AutoMod: no se pudieron borrar mensajes de spam: {e}");
            }
        }
    }

    let mins = cfg.settings.spam_timeout_minutes;
    let autor = msg.author.clone();
    let mut timed_out = false;
    if let Ok(mut miembro) = parcial.id.member(ctx, autor.id).await {
        if puede_moderar(ctx, parcial, &miembro).await {
            if let Ok(hasta) = hasta_en(mins) {
                timed_out = miembro
                    .disable_communication_until_datetime(ctx, hasta)
                    .await
                    .is_ok();
            }
        }
    }

    let sufijo = if timed_out { format!(" Timeout de {mins}m.") } else { String::new() };
    enviar_temporal(
        ctx,
        msg.channel_id,
        format!("🚫 {}, detecté spam.{sufijo}", autor.mention()),
        6,
    )
    .await;

    let descripcion = format!(
        "**Usuario:** {} ({})\n**Mensajes borrados:** {total}\n**Timeout:** {}",
        autor.name,
        autor.id,
        if timed_out { format!("{mins}m") } else { "no aplicado".into() },
    );
    registro::moderacion(ctx, data, parcial.id, estilo::MANDARINA, "🛡️ AutoMod: spam", &descripcion).await
}

async fn castigar(
    ctx: &serenity::Context,
    data: &Data,
    msg: &Message,
    cfg: &AutomodConfig,
    parcial: &PartialGuild,
    infraccion: Infraccion,
) -> Result<(), Error> {
    let (titulo, motivo) = infraccion.descripcion();
    let autor = msg.author.clone();
    let guild = parcial.id;

    let _ = msg.delete(ctx).await;
    enviar_temporal(ctx, msg.channel_id, format!("⚠️ {}, {motivo}", autor.mention()), 2).await;

    data.db
        .add_warn(
            guild.get(),
            autor.id.get(),
            Warn {
                reason: Some(format!("[AutoMod] {titulo}")),
                issued_by: Some("AutoMod".into()),
                created_ms: Some(ahora_ms()),
            },
        )
        .await?;
    let total = data.db.warns(guild.get(), autor.id.get()).await?.len() as i64;

    let sancion = escalar(ctx, parcial, cfg, autor.id, total).await?;

    let mut descripcion = format!(
        "**Usuario:** {} ({})\n**Canal:** <#{}>\n**Mensaje:** {}\n**Advertencias:** {total}",
        autor.name,
        autor.id,
        msg.channel_id.get(),
        recortar(&msg.content, 800),
    );
    if let Some(s) = sancion {
        descripcion.push_str(&format!("\n**Sanción:** {s}"));
    }
    if let Infraccion::Palabra(coincidencia) = &infraccion {
        descripcion.push_str(&format!("\n**Coincidencia:** `{}`", coincidencia.texto));
    }
    registro::moderacion(
        ctx,
        data,
        guild,
        estilo::MANDARINA,
        &format!("🛡️ AutoMod: {titulo}"),
        &descripcion,
    )
    .await
}

/// Expulsión o timeout automáticos según el número de advertencias.
async fn escalar(
    ctx: &serenity::Context,
    parcial: &PartialGuild,
    cfg: &AutomodConfig,
    autor: UserId,
    cuenta: i64,
) -> Result<Option<String>, Error> {
    let expulsar = cfg.settings.strike_kick_at > 0 && cuenta >= cfg.settings.strike_kick_at;
    let silenciar = cfg.settings.strike_timeout_at > 0 && cuenta >= cfg.settings.strike_timeout_at;
    if !expulsar && !silenciar {
        return Ok(None);
    }
    let Ok(mut miembro) = parcial.id.member(ctx, autor).await else {
        return Ok(None);
    };
    if !puede_moderar(ctx, parcial, &miembro).await {
        return Ok(None);
    }

    if expulsar {
        let _ = miembro
            .user
            .direct_message(
                ctx,
                CreateMessage::new().content(format!(
                    "Fuiste expulsado de **{}** por {cuenta} advertencias.",
                    parcial.name
                )),
            )
            .await;
        parcial
            .id
            .kick_with_reason(&ctx.http, autor, &format!("AutoMod: {cuenta} warns"))
            .await?;
        return Ok(Some(format!("👢 expulsado automáticamente ({cuenta} warns)")));
    }

    let mins = cfg.settings.strike_timeout_minutes;
    miembro
        .disable_communication_until_datetime(ctx, hasta_en(mins)?)
        .await?;
    Ok(Some(format!("🔇 timeout {mins}m ({cuenta} warns)")))
}

/// El bot puede sancionar a este miembro (la comprobación de jerarquía de `permisos`).
async fn puede_moderar(ctx: &serenity::Context, parcial: &PartialGuild, objetivo: &Member) -> bool {
    let bot_id = ctx.cache.current_user().id;
    match parcial.id.member(ctx, bot_id).await {
        Ok(bot) => permisos::puede_sancionar(parcial, &bot, objetivo),
        Err(_) => false,
    }
}

fn hasta_en(minutos: i64) -> Result<Timestamp, Error> {
    Timestamp::from_unix_timestamp(Timestamp::now().unix_timestamp() + minutos * 60)
        .map_err(|_| Error::from("no se pudo calcular la duración del silencio"))
}

async fn borrar_mensajes(ctx: &serenity::Context, canal: ChannelId, ids: &[MessageId]) -> Result<(), Error> {
    match ids {
        [] => Ok(()),
        [uno] => {
            canal.delete_message(&ctx.http, *uno).await?;
            Ok(())
        }
        varios => {
            canal.delete_messages(&ctx.http, varios).await?;
            Ok(())
        }
    }
}

/// Envía un aviso que se borra solo a los `segundos` indicados.
async fn enviar_temporal(ctx: &serenity::Context, canal: ChannelId, texto: String, segundos: u64) {
    if let Ok(enviado) = canal.send_message(ctx, CreateMessage::new().content(texto)).await {
        let http = ctx.http.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_secs(segundos)).await;
            let _ = enviado.delete(&http).await;
        });
    }
}

fn recortar(texto: &str, maximo: usize) -> String {
    if texto.chars().count() <= maximo {
        texto.to_string()
    } else {
        let corto: String = texto.chars().take(maximo.saturating_sub(1)).collect();
        format!("{corto}…")
    }
}

/// Revisión de un comando con prefijo, antes de ejecutarlo (`command_check` de poise).
/// Si el AutoMod sanciona el mensaje, el comando no se ejecuta.
pub async fn comprobar_comando(ctx: crate::Context<'_>) -> Result<bool, Error> {
    let poise::Context::Prefix(p) = ctx else {
        return Ok(true);
    };
    let msg = p.msg;
    let sancionado = match run_automod(ctx.serenity_context(), msg, ctx.data(), false).await {
        Ok(s) => s,
        Err(e) => {
            error!("Error en AutoMod (comando): {e}");
            false
        }
    };
    ctx.data().automod.guardar_resultado(msg.id, sancionado);
    Ok(!sancionado)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_resultado_de_un_comando_se_entrega_una_sola_vez() {
        let estado = Estado::default();
        let id = MessageId::new(42);
        assert_eq!(estado.tomar_resultado(id), None);
        estado.guardar_resultado(id, true);
        assert_eq!(estado.tomar_resultado(id), Some(true));
        assert_eq!(estado.tomar_resultado(id), None);
    }
}
