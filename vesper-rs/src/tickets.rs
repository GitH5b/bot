//! Tickets: paneles, creación de canales privados, botones y cierre con transcripción.
//! Portado de `bot/tickets.py`.

use std::{collections::HashSet, sync::Mutex, time::Duration};

use poise::serenity_prelude::{
    self as serenity, ButtonStyle, ChannelId, ChannelType, Context, CreateActionRow, CreateAttachment,
    CreateButton, CreateChannel, CreateEmbed, CreateInteractionResponse, CreateInteractionResponseFollowup,
    CreateInteractionResponseMessage, CreateMessage, GetMessages, GuildId, Mentionable, Message, MessageId,
    Permissions, PermissionOverwrite, PermissionOverwriteType, ReactionType, RoleId, User, UserId,
};
use tracing::{error, warn};

use crate::{db::tickets::ConfigTickets, estilo, Data, Error};

pub const MAX_TICKETS_POR_SERVIDOR: i64 = 50;
const LIMITE_TRANSCRIPCION: usize = 500;

/// Creaciones en curso, para que un doble clic no abra dos tickets.
#[derive(Default)]
pub struct Estado {
    en_curso: Mutex<HashSet<(u64, u64)>>,
}

impl Estado {
    fn iniciar(&self, clave: (u64, u64)) -> bool {
        let mut set = match self.en_curso.lock() {
            Ok(s) => s,
            Err(p) => p.into_inner(),
        };
        set.insert(clave)
    }

    fn terminar(&self, clave: (u64, u64)) {
        let mut set = match self.en_curso.lock() {
            Ok(s) => s,
            Err(p) => p.into_inner(),
        };
        set.remove(&clave);
    }
}

pub fn boton_abrir() -> CreateButton {
    CreateButton::new("open_ticket")
        .label("Abrir ticket")
        .style(ButtonStyle::Primary)
        .emoji(ReactionType::Unicode("🎫".into()))
}

fn botones_control() -> Vec<CreateButton> {
    vec![
        CreateButton::new("close_ticket")
            .label("Cerrar ticket")
            .style(ButtonStyle::Danger)
            .emoji(ReactionType::Unicode("🔒".into())),
        CreateButton::new("claim_ticket")
            .label("Reclamar")
            .style(ButtonStyle::Success)
            .emoji(ReactionType::Unicode("✋".into())),
    ]
}

/// Panel público con el botón para abrir un ticket.
pub fn panel() -> CreateEmbed {
    estilo::embed(
        estilo::MELOCOTON,
        "Soporte y tickets",
        "Pulsa **🎫 Abrir ticket** y se creará un canal privado solo para ti y el staff.",
    )
}

/// Es staff si puede gestionar canales o tiene el rol de staff configurado.
pub async fn es_staff(
    ctx: &Context,
    data: &Data,
    guild: GuildId,
    usuario: UserId,
) -> Result<bool, Error> {
    let cfg = data.db.config_tickets(guild.get()).await?;
    let parcial = guild.to_partial_guild(&ctx.http).await?;
    let miembro = guild.member(ctx, usuario).await?;
    if parcial.member_permissions(&miembro).contains(Permissions::MANAGE_CHANNELS) {
        return Ok(true);
    }
    Ok(match cfg.rol_staff {
        Some(rol) => miembro.roles.contains(&RoleId::new(rol)),
        None => false,
    })
}

/// Crea un ticket para el usuario. Devuelve el canal creado o el motivo por el que no se pudo.
pub async fn crear(
    ctx: &Context,
    data: &Data,
    guild: GuildId,
    usuario: &User,
) -> Result<Result<ChannelId, String>, Error> {
    let clave = (guild.get(), usuario.id.get());
    if !data.tickets.iniciar(clave) {
        return Ok(Err("⏳ Ya estoy creando tu ticket...".into()));
    }
    let resultado = crear_interno(ctx, data, guild, usuario).await;
    data.tickets.terminar(clave);
    resultado
}

async fn crear_interno(
    ctx: &Context,
    data: &Data,
    guild: GuildId,
    usuario: &User,
) -> Result<Result<ChannelId, String>, Error> {
    if let Some(existente) = data.db.ticket_de_usuario(guild.get(), usuario.id.get()).await? {
        // Si alguien borró el canal a mano, el registro está obsoleto: se limpia y se sigue.
        if ChannelId::new(existente).to_channel(ctx).await.is_ok() {
            return Ok(Err(format!("❌ Ya tienes un ticket abierto: <#{existente}>")));
        }
        data.db.borrar_ticket(existente).await?;
    }
    if data.db.contar_tickets(guild.get()).await? >= MAX_TICKETS_POR_SERVIDOR {
        return Ok(Err("❌ Hay demasiados tickets abiertos ahora mismo. Inténtalo más tarde.".into()));
    }

    let cfg: ConfigTickets = data.db.config_tickets(guild.get()).await?;
    let bot_id = ctx.cache.current_user().id;

    let mut permisos_canal = vec![
        PermissionOverwrite {
            allow: Permissions::empty(),
            deny: Permissions::VIEW_CHANNEL,
            kind: PermissionOverwriteType::Role(RoleId::new(guild.get())),
        },
        PermissionOverwrite {
            allow: Permissions::VIEW_CHANNEL
                | Permissions::SEND_MESSAGES
                | Permissions::READ_MESSAGE_HISTORY
                | Permissions::ATTACH_FILES,
            deny: Permissions::empty(),
            kind: PermissionOverwriteType::Member(usuario.id),
        },
        PermissionOverwrite {
            allow: Permissions::VIEW_CHANNEL | Permissions::SEND_MESSAGES | Permissions::MANAGE_CHANNELS,
            deny: Permissions::empty(),
            kind: PermissionOverwriteType::Member(bot_id),
        },
    ];
    if let Some(rol) = cfg.rol_staff {
        permisos_canal.push(PermissionOverwrite {
            allow: Permissions::VIEW_CHANNEL | Permissions::SEND_MESSAGES | Permissions::READ_MESSAGE_HISTORY,
            deny: Permissions::empty(),
            kind: PermissionOverwriteType::Role(RoleId::new(rol)),
        });
    }

    let nombre = nombre_canal(usuario);
    let mut crear = CreateChannel::new(nombre)
        .kind(ChannelType::Text)
        .topic(format!("Ticket de {} ({})", usuario.name, usuario.id))
        .permissions(permisos_canal);
    if let Some(cat) = cfg.categoria {
        crear = crear.category(ChannelId::new(cat));
    }

    let canal = match guild.create_channel(ctx, crear).await {
        Ok(c) => c,
        Err(e) => {
            warn!("No pude crear el ticket: {e}");
            return Ok(Err(
                "❌ No pude crear el ticket. Avisa al staff (necesito «Gestionar canales»).".into(),
            ));
        }
    };
    data.db.registrar_ticket(guild.get(), canal.id.get(), usuario.id.get()).await?;

    let mut aviso = format!("Hola {}, cuéntanos tu problema con el mayor detalle posible.", usuario.mention());
    if let Some(rol) = cfg.rol_staff {
        aviso = format!("{} <@&{rol}>", aviso.trim_end());
    }
    let embed = estilo::embed(
        estilo::MELOCOTON,
        "Ticket abierto",
        &format!(
            "{aviso}\n\n📌 **Siguiente paso:** el staff te responderá en este canal.\n\
             🔒 **Al terminar:** pulsa **Cerrar ticket** y guardamos una transcripción."
        ),
    );
    canal
        .send_message(
            ctx,
            CreateMessage::new()
                .content(format!("{}", usuario.mention()))
                .embed(embed)
                .components(vec![CreateActionRow::Buttons(botones_control())]),
        )
        .await?;

    Ok(Ok(canal.id))
}

fn nombre_canal(usuario: &User) -> String {
    let limpio: String = usuario
        .name
        .to_lowercase()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect();
    let base = if limpio.is_empty() { usuario.id.to_string() } else { limpio };
    format!("ticket-{base}").chars().take(90).collect()
}

/// Despacha los botones de tickets. Otros botones se ignoran.
pub async fn manejar_boton(
    ctx: &Context,
    data: &Data,
    boton: &serenity::ComponentInteraction,
) -> Result<(), Error> {
    match boton.data.custom_id.as_str() {
        "open_ticket" => abrir_desde_boton(ctx, data, boton).await,
        "close_ticket" => cerrar(ctx, data, boton).await,
        "claim_ticket" => reclamar(ctx, data, boton).await,
        _ => Ok(()),
    }
}

async fn abrir_desde_boton(
    ctx: &Context,
    data: &Data,
    boton: &serenity::ComponentInteraction,
) -> Result<(), Error> {
    diferir(ctx, boton).await?;
    let Some(guild) = boton.guild_id else {
        return seguimiento(ctx, boton, "Los tickets solo funcionan dentro de un servidor.").await;
    };
    let texto = match crear(ctx, data, guild, &boton.user).await? {
        Ok(canal) => format!("✅ Ticket creado: <#{}>", canal.get()),
        Err(motivo) => motivo,
    };
    seguimiento(ctx, boton, &texto).await
}

async fn cerrar(ctx: &Context, data: &Data, boton: &serenity::ComponentInteraction) -> Result<(), Error> {
    let canal = boton.channel_id;
    let Some(guild) = boton.guild_id else {
        return Ok(());
    };
    let Some(dueno) = data.db.ticket_owner(canal.get()).await? else {
        return responder(ctx, boton, "❌ Este canal no es un ticket registrado.", true).await;
    };
    if boton.user.id.get() != dueno && !es_staff(ctx, data, guild, boton.user.id).await? {
        return responder(ctx, boton, "❌ Solo el dueño del ticket o el staff pueden cerrarlo.", true).await;
    }
    data.db.borrar_ticket(canal.get()).await?;
    responder(ctx, boton, "🔒 Cerrando ticket en 5s...", false).await?;

    // La transcripción y el borrado tardan: van en una tarea aparte para no bloquear los eventos.
    let ctx = ctx.clone();
    let db = data.db.clone();
    tokio::spawn(async move {
        if let Err(e) = transcribir_y_borrar(&ctx, &db, guild, canal).await {
            error!("Error al cerrar el ticket {}: {e}", canal.get());
        }
    });
    Ok(())
}

async fn transcribir_y_borrar(
    ctx: &Context,
    db: &crate::db::Database,
    guild: GuildId,
    canal: ChannelId,
) -> Result<(), Error> {
    match db.canal_log(guild.get(), "general").await? {
        Some(log) => {
            let mensajes = transcripcion(ctx, canal, LIMITE_TRANSCRIPCION).await.unwrap_or_default();
            if !mensajes.is_empty() {
                let nombre = canal
                    .name(ctx)
                    .await
                    .unwrap_or_else(|_| format!("ticket-{}", canal.get()));
                let texto = mensajes
                    .iter()
                    .map(linea_transcripcion)
                    .collect::<Vec<_>>()
                    .join("\n");
                let adjunto = CreateAttachment::bytes(texto.into_bytes(), format!("{nombre}.txt"));
                let _ = ChannelId::new(log)
                    .send_message(
                        ctx,
                        CreateMessage::new()
                            .content(format!("📄 Transcripción de **{nombre}**"))
                            .add_file(adjunto),
                    )
                    .await;
            }
        }
        None => {
            let _ = canal
                .send_message(
                    ctx,
                    CreateMessage::new().content(
                        "⚠️ No hay canal de logs configurado: este ticket se cierra sin transcripción.",
                    ),
                )
                .await;
        }
    }
    tokio::time::sleep(Duration::from_secs(5)).await;
    canal.delete(ctx).await?;
    Ok(())
}

/// Lee hasta `limite` mensajes, del más antiguo al más reciente.
async fn transcripcion(ctx: &Context, canal: ChannelId, limite: usize) -> Result<Vec<Message>, Error> {
    let mut todos: Vec<Message> = Vec::new();
    let mut antes: Option<MessageId> = None;
    while todos.len() < limite {
        let mut pedido = GetMessages::new().limit(100);
        if let Some(id) = antes {
            pedido = pedido.before(id);
        }
        let lote = canal.messages(ctx, pedido).await?;
        if lote.is_empty() {
            break;
        }
        antes = lote.last().map(|m| m.id);
        todos.extend(lote);
    }
    todos.truncate(limite);
    todos.reverse();
    Ok(todos)
}

fn linea_transcripcion(m: &Message) -> String {
    let contenido = if m.content.is_empty() {
        if m.embeds.is_empty() { String::new() } else { "[embed]".to_string() }
    } else {
        m.content.clone()
    };
    let adjuntos: String = m
        .attachments
        .iter()
        .map(|a| format!(" [adjunto: {}]", a.url))
        .collect();
    format!("[{}] {}: {contenido}{adjuntos}", m.timestamp, m.author.name)
}

async fn reclamar(ctx: &Context, data: &Data, boton: &serenity::ComponentInteraction) -> Result<(), Error> {
    let Some(guild) = boton.guild_id else {
        return Ok(());
    };
    if !es_staff(ctx, data, guild, boton.user.id).await? {
        return responder(ctx, boton, "❌ Solo el staff puede reclamar tickets.", true).await;
    }
    responder(
        ctx,
        boton,
        &format!("✋ {} ha tomado este ticket.", boton.user.mention()),
        false,
    )
    .await
}

async fn responder(
    ctx: &Context,
    boton: &serenity::ComponentInteraction,
    texto: &str,
    efimero: bool,
) -> Result<(), Error> {
    boton
        .create_response(
            ctx,
            CreateInteractionResponse::Message(
                CreateInteractionResponseMessage::new().content(texto).ephemeral(efimero),
            ),
        )
        .await?;
    Ok(())
}

async fn diferir(ctx: &Context, boton: &serenity::ComponentInteraction) -> Result<(), Error> {
    boton
        .create_response(
            ctx,
            CreateInteractionResponse::Defer(CreateInteractionResponseMessage::new().ephemeral(true)),
        )
        .await?;
    Ok(())
}

async fn seguimiento(ctx: &Context, boton: &serenity::ComponentInteraction, texto: &str) -> Result<(), Error> {
    boton
        .create_followup(
            ctx,
            CreateInteractionResponseFollowup::new().content(texto).ephemeral(true),
        )
        .await?;
    Ok(())
}
