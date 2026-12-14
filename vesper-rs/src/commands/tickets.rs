//! Comandos de tickets (portados de `bot/slash/tickets_roles.py`).

use poise::serenity_prelude::{self as serenity, Mentionable};

use crate::{errores::aviso, estilo, tickets, Context, Error};

fn servidor(ctx: Context<'_>) -> Result<serenity::GuildId, Error> {
    ctx.guild_id()
        .ok_or_else(|| aviso("Este comando solo funciona dentro de un servidor"))
}

/// Publica el panel de tickets y guarda el rol de staff y la categoría si se indican.
#[poise::command(
    slash_command,
    prefix_command,
    guild_only,
    rename = "create-panel",
    required_permissions = "ADMINISTRATOR",
    default_member_permissions = "ADMINISTRATOR"
)]
pub async fn create_panel(
    ctx: Context<'_>,
    #[description = "Canal del panel"] canal: serenity::ChannelId,
    #[description = "Rol que verá los tickets"] staff: Option<serenity::Role>,
    #[description = "Categoría donde crear los tickets"] categoria: Option<serenity::ChannelId>,
) -> Result<(), Error> {
    let g = servidor(ctx)?;
    ctx.data()
        .db
        .fijar_config_tickets(g.get(), staff.map(|r| r.id.get()), categoria.map(|c| c.get()))
        .await?;
    canal
        .send_message(
            ctx.serenity_context(),
            serenity::CreateMessage::new()
                .embed(tickets::panel())
                .components(vec![serenity::CreateActionRow::Buttons(vec![tickets::boton_abrir()])]),
        )
        .await?;
    estilo::ok(ctx, "Panel enviado", format!("<#{}>", canal.get())).await?;
    Ok(())
}

/// Abre un ticket privado con el staff.
#[poise::command(slash_command, prefix_command, guild_only, rename = "open-ticket")]
pub async fn open_ticket(ctx: Context<'_>) -> Result<(), Error> {
    let g = servidor(ctx)?;
    let texto = match tickets::crear(ctx.serenity_context(), ctx.data(), g, ctx.author()).await? {
        Ok(canal) => return estilo::ok(ctx, "Ticket creado", format!("<#{}>", canal.get())).await,
        Err(motivo) => motivo,
    };
    estilo::responder(ctx, estilo::CORAL, "❌ No se pudo abrir el ticket", texto).await?;
    Ok(())
}

/// Añade a un usuario al ticket actual.
#[poise::command(slash_command, prefix_command, guild_only, rename = "add-user")]
pub async fn add_user(
    ctx: Context<'_>,
    #[description = "Usuario a añadir"] usuario: serenity::User,
) -> Result<(), Error> {
    let g = servidor(ctx)?;
    let canal = ctx.channel_id();
    let dueno = ctx
        .data()
        .db
        .ticket_owner(canal.get())
        .await?
        .ok_or_else(|| aviso("Este canal no es un ticket."))?;
    if ctx.author().id.get() != dueno && !tickets::es_staff(ctx.serenity_context(), ctx.data(), g, ctx.author().id).await? {
        return Err(aviso("Solo el dueño o el staff pueden añadir usuarios."));
    }
    canal
        .create_permission(
            ctx.serenity_context(),
            serenity::PermissionOverwrite {
                allow: serenity::Permissions::VIEW_CHANNEL
                    | serenity::Permissions::SEND_MESSAGES
                    | serenity::Permissions::READ_MESSAGE_HISTORY,
                deny: serenity::Permissions::empty(),
                kind: serenity::PermissionOverwriteType::Member(usuario.id),
            },
        )
        .await?;
    estilo::ok(ctx, "Añadido al ticket", usuario.mention().to_string()).await?;
    Ok(())
}

/// Quita a un usuario del ticket actual (solo staff).
#[poise::command(slash_command, prefix_command, guild_only, rename = "remove-user")]
pub async fn remove_user(
    ctx: Context<'_>,
    #[description = "Usuario a quitar"] usuario: serenity::User,
) -> Result<(), Error> {
    let g = servidor(ctx)?;
    let canal = ctx.channel_id();
    let dueno = ctx
        .data()
        .db
        .ticket_owner(canal.get())
        .await?
        .ok_or_else(|| aviso("Este canal no es un ticket."))?;
    if !tickets::es_staff(ctx.serenity_context(), ctx.data(), g, ctx.author().id).await? {
        return Err(aviso("Solo el staff puede quitar usuarios."));
    }
    if usuario.id.get() == dueno {
        return Err(aviso("No puedes quitar al dueño del ticket."));
    }
    canal
        .delete_permission(
            ctx.serenity_context(),
            serenity::PermissionOverwriteType::Member(usuario.id),
        )
        .await?;
    estilo::ok(ctx, "Quitado del ticket", format!("**{}**", usuario.name)).await?;
    Ok(())
}

pub fn commands() -> Vec<poise::Command<crate::Data, Error>> {
    vec![create_panel(), open_ticket(), add_user(), remove_user()]
}
