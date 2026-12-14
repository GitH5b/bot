use crate::{estilo, Context, Error};

/// Charla con Dusk.
#[poise::command(slash_command, prefix_command)]
pub async fn hablar(
    ctx: Context<'_>,
    #[description = "Lo que quieres decirle a Dusk"] mensaje: String,
) -> Result<(), Error> {
    let autor = ctx.author();
    let nombre = autor.global_name.as_deref().unwrap_or(&autor.name);
    let respuesta = ctx.data().charla.responder(autor.id.get(), nombre, &mensaje);
    estilo::info(ctx, "💬 Dusk", respuesta).await
}

pub fn commands() -> Vec<poise::Command<crate::Data, Error>> {
    vec![hablar()]
}
