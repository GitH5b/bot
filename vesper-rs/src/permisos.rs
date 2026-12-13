//! Jerarquía de roles: quién puede sancionar a quién. Misma regla que `can_moderate` en Python.

use poise::serenity_prelude::{Member, PartialGuild};

/// Posición más alta de un miembro: (posición del rol, id). Sin roles, la más baja.
pub fn posicion(guild: &PartialGuild, miembro: &Member) -> (i64, u64) {
    miembro
        .roles
        .iter()
        .filter_map(|id| guild.roles.get(id))
        .map(|r| (i64::from(r.position), r.id.get()))
        .max()
        .unwrap_or((0, 0))
}

/// El bot puede sancionar al objetivo si no es el dueño, no es el propio bot
/// y su rol más alto está por encima del del objetivo.
pub fn puede_sancionar(guild: &PartialGuild, bot: &Member, objetivo: &Member) -> bool {
    if objetivo.user.id == guild.owner_id || objetivo.user.id == bot.user.id {
        return false;
    }
    posicion(guild, bot) > posicion(guild, objetivo)
}
