//! Sorteos: creación, participación con botón, cierre automático y reroll.
//! Portado de `bot/slash/giveaways.py`.

use std::time::Duration;

use poise::serenity_prelude::{
    self as serenity, ButtonStyle, ChannelId, Context, CreateActionRow, CreateAllowedMentions,
    CreateButton, CreateEmbed, CreateInteractionResponse, CreateInteractionResponseMessage, CreateMessage,
    EditMessage, MessageId, ReactionType, UserId,
};
use rand::seq::SliceRandom;
use tracing::error;

use crate::{
    db::{sorteos::Sorteo, Database},
    economia::ahora_ms,
    estilo, Data, Error,
};

pub const MIN_MS: i64 = 10_000;
pub const MAX_MS: i64 = 30 * 86_400_000;
pub const MAX_ACTIVOS: i64 = 10;
const SEPARADOR: &str = "✦ ─────────────── ✦";

/// Duración como en Python: `30m`, `2h`, `1d`, `1w`, combinables (`1h30m`). 0 si no es válida.
pub fn parsear_duracion(texto: &str) -> i64 {
    let limpio: String = texto.to_lowercase().chars().filter(|c| !c.is_whitespace()).collect();
    if limpio.is_empty() {
        return 0;
    }
    let mut total: i64 = 0;
    let mut numero = String::new();
    for c in limpio.chars() {
        if c.is_ascii_digit() {
            numero.push(c);
            continue;
        }
        let Ok(n) = numero.parse::<i64>() else {
            return 0;
        };
        let mult = match c {
            's' => 1_000,
            'm' => 60_000,
            'h' => 3_600_000,
            'd' => 86_400_000,
            'w' => 604_800_000,
            _ => return 0,
        };
        total += n * mult;
        numero.clear();
    }
    if numero.is_empty() { total } else { 0 }
}

fn boton_participar(deshabilitado: bool) -> CreateButton {
    CreateButton::new("gw_join")
        .label("Participar")
        .style(ButtonStyle::Success)
        .emoji(ReactionType::Unicode("🎉".into()))
        .disabled(deshabilitado)
}

fn embed_sorteo(s: &Sorteo, participantes: usize, ganadores: &[u64]) -> CreateEmbed {
    let n_part = format!("`{participantes}`");
    if s.terminado {
        let quien = if ganadores.is_empty() {
            "Nadie participó 😢".to_string()
        } else {
            ganadores.iter().map(|u| format!("<@{u}>")).collect::<Vec<_>>().join(", ")
        };
        let plural = if ganadores.len() == 1 { "" } else { "es" };
        let descripcion = format!("🏁 **Sorteo finalizado**\n🏆 **Ganador{plural}:** {quien}");
        estilo::embed(estilo::ROJO, &s.premio, &descripcion)
            .field("👥 Participantes", n_part, true)
            .field("🎩 Organizó", format!("<@{}>", s.host), true)
    } else {
        let descripcion = format!(
            "Pulsa **🎉 Participar** para entrar. ¿Cambiaste de idea? Vuelve a pulsar para salir.\n{SEPARADOR}"
        );
        estilo::embed(estilo::AMBAR, &s.premio, &descripcion)
            .field("⏳ Termina", format!("<t:{}:R>", s.termina / 1000), true)
            .field("🏆 Ganadores", format!("`{}`", s.ganadores), true)
            .field("👥 Participantes", n_part, true)
            .field("🎩 Organiza", format!("<@{}>", s.host), true)
    }
}

/// Crea el sorteo y publica su mensaje. Devuelve el mensaje de error si no se puede.
pub async fn crear(
    ctx: &Context,
    db: &Database,
    s: NuevoSorteo<'_>,
) -> Result<Result<(), String>, Error> {
    let ms = parsear_duracion(s.tiempo);
    if ms == 0 {
        return Ok(Err("Formato inválido. Usa ej: `30m`, `2h`, `1d`.".into()));
    }
    if !(MIN_MS..=MAX_MS).contains(&ms) {
        return Ok(Err("La duración debe estar entre 10 segundos y 30 días.".into()));
    }
    if !(1..=10).contains(&s.ganadores) {
        return Ok(Err("Los ganadores deben ser entre 1 y 10.".into()));
    }
    if db.sorteos_activos(s.guild.get()).await? >= MAX_ACTIVOS {
        return Ok(Err("Ya hay 10 sorteos activos.".into()));
    }

    let termina = ahora_ms() + ms;
    // Primero se publica el mensaje; así un fallo no deja un sorteo fantasma ocupando un hueco.
    let borrador = Sorteo {
        id: 0,
        guild: s.guild.get(),
        canal: s.canal.get(),
        mensaje: None,
        host: s.host.get(),
        premio: s.premio.to_string(),
        ganadores: s.ganadores,
        termina,
        terminado: false,
    };
    let mensaje = s
        .canal
        .send_message(
            ctx,
            CreateMessage::new()
                .embed(embed_sorteo(&borrador, 0, &[]))
                .components(vec![CreateActionRow::Buttons(vec![boton_participar(false)])]),
        )
        .await?;
    db.crear_sorteo(
        s.guild.get(),
        s.canal.get(),
        s.host.get(),
        s.premio.to_string(),
        s.ganadores,
        termina,
        mensaje.id.get(),
    )
    .await?;
    Ok(Ok(()))
}

/// Datos para crear un sorteo, para que el comando y el botón compartan la misma función.
pub struct NuevoSorteo<'a> {
    pub guild: serenity::GuildId,
    pub canal: ChannelId,
    pub host: UserId,
    pub tiempo: &'a str,
    pub premio: &'a str,
    pub ganadores: i64,
}

/// Botón «Participar»: alterna la entrada del usuario.
pub async fn manejar_boton(
    ctx: &Context,
    data: &Data,
    boton: &serenity::ComponentInteraction,
) -> Result<(), Error> {
    let texto = match data.db.sorteo_por_mensaje(boton.message.id.get()).await? {
        Some(s) if !s.terminado => {
            if data.db.alternar_participacion(s.id, boton.user.id.get()).await? {
                "🎉 ¡Estás participando! Suerte."
            } else {
                "🚪 Saliste del sorteo."
            }
        }
        _ => "❌ Este sorteo ya terminó.",
    };
    boton
        .create_response(
            ctx,
            CreateInteractionResponse::Message(
                CreateInteractionResponseMessage::new().content(texto).ephemeral(true),
            ),
        )
        .await?;
    Ok(())
}

/// Elige hasta `n` personas al azar, sin repetir.
fn elegir(entradas: &[u64], n: usize) -> Vec<u64> {
    let mut rng = rand::thread_rng();
    entradas.choose_multiple(&mut rng, n).copied().collect()
}

/// Cierra el sorteo: elige ganadores, edita el mensaje y anuncia. Seguro de llamar dos veces.
pub async fn finalizar(ctx: &Context, db: &Database, s: &Sorteo, ahora: i64) -> Result<(), Error> {
    if !db.marcar_terminado(s.id, ahora).await? {
        return Ok(());
    }
    let participantes = db.participantes(s.id).await?;
    let ganadores = elegir(&participantes, s.ganadores as usize);
    db.guardar_ganadores(s.id, ganadores.clone()).await?;

    let cerrado = Sorteo { terminado: true, ..s.clone() };
    if let Some(mensaje) = s.mensaje {
        let fila = CreateActionRow::Buttons(vec![boton_participar(true)]);
        let edicion = EditMessage::new()
            .embed(embed_sorteo(&cerrado, participantes.len(), &ganadores))
            .components(vec![fila]);
        if let Err(e) = ChannelId::new(s.canal)
            .edit_message(ctx, MessageId::new(mensaje), edicion)
            .await
        {
            error!("Sorteo {}: no se pudo cerrar el mensaje: {e}", s.id);
        }
    }

    let texto = if ganadores.is_empty() {
        format!("😢 Nadie participó en el sorteo de **{}**.", s.premio)
    } else {
        let menciones: Vec<String> = ganadores.iter().map(|u| format!("<@{u}>")).collect();
        format!(
            "🎊 ¡Felicidades {}! Ganaron **{}**.",
            menciones.join(", "),
            s.premio
        )
    };
    let permitidas = CreateAllowedMentions::new().users(ganadores.iter().map(|u| UserId::new(*u)).collect::<Vec<_>>());
    ChannelId::new(s.canal)
        .send_message(ctx, CreateMessage::new().content(texto).allowed_mentions(permitidas))
        .await?;
    Ok(())
}

/// Nuevo ganador entre los participantes que aún no han ganado.
pub async fn reroll(ctx: &Context, db: &Database, s: &Sorteo) -> Result<Result<u64, String>, Error> {
    let participantes = db.participantes(s.id).await?;
    let previos = db.ganadores(s.id).await?;
    let pool: Vec<u64> = participantes.into_iter().filter(|u| !previos.contains(u)).collect();
    let Some(nuevo) = elegir(&pool, 1).first().copied() else {
        return Ok(Err("No quedan más participantes.".into()));
    };
    db.anadir_ganador(s.id, nuevo).await?;
    let permitidas = CreateAllowedMentions::new().users(vec![UserId::new(nuevo)]);
    ChannelId::new(s.canal)
        .send_message(
            ctx,
            CreateMessage::new()
                .content(format!("🔁 Nuevo ganador de **{}**: <@{nuevo}> 🎉", s.premio))
                .allowed_mentions(permitidas),
        )
        .await?;
    Ok(Ok(nuevo))
}

/// Tarea de fondo: cierra los sorteos vencidos cada 10 segundos.
pub fn iniciar_bucle(ctx: Context, db: Database) {
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_secs(10)).await;
            let ahora = ahora_ms();
            match db.sorteos_vencidos(ahora).await {
                Ok(vencidos) => {
                    for s in vencidos {
                        if let Err(e) = finalizar(&ctx, &db, &s, ahora).await {
                            error!("Sorteo {}: error al cerrar: {e}", s.id);
                        }
                    }
                }
                Err(e) => error!("Sorteos: no pude leer los vencidos: {e}"),
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::parsear_duracion;

    #[test]
    fn parsea_duraciones() {
        assert_eq!(parsear_duracion("30m"), 30 * 60_000);
        assert_eq!(parsear_duracion("2h"), 2 * 3_600_000);
        assert_eq!(parsear_duracion("1h 30m"), 90 * 60_000);
        assert_eq!(parsear_duracion("1d"), 86_400_000);
        assert_eq!(parsear_duracion(""), 0);
        assert_eq!(parsear_duracion("30"), 0);
        assert_eq!(parsear_duracion("abc"), 0);
        assert_eq!(parsear_duracion("5x"), 0);
    }
}
