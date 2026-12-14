use crate::{estilo, Context, Error};

/// Comprueba que el bot responde.
#[poise::command(slash_command, prefix_command)]
pub async fn ping(ctx: Context<'_>) -> Result<(), Error> {
    let latencia = ctx.ping().await;
    estilo::info(ctx, "🏓 Pong", format!("Latencia: **{} ms**", latencia.as_millis())).await?;
    Ok(())
}

pub fn commands() -> Vec<poise::Command<crate::Data, Error>> {
    vec![ping()]
}
