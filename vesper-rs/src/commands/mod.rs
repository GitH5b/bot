pub mod automod;
pub mod bienvenida;
pub mod charla;
pub mod core;
pub mod sorteos;
pub mod tickets;
pub mod diversion;
pub mod economia;
pub mod moderacion;
pub mod niveles;
pub mod codigo;
pub mod utilidades;
pub mod musica;

use crate::{Data, Error};

/// Todos los comandos del bot. Cada módulo nuevo se añade aquí.
pub fn all() -> Vec<poise::Command<Data, Error>> {
    let mut cmds = Vec::new();
    cmds.extend(core::commands());
    cmds.extend(charla::commands());
    cmds.extend(niveles::commands());
    cmds.extend(diversion::commands());
    cmds.extend(economia::commands());
    cmds.extend(moderacion::commands());
    cmds.extend(automod::commands());
    cmds.extend(bienvenida::commands());
    cmds.extend(tickets::commands());
    cmds.extend(sorteos::commands());
    cmds.extend(codigo::commands());
    cmds.extend(utilidades::commands());
    cmds.extend(musica::commands());
    cmds
}
