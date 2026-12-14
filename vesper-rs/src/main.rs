mod automod;
mod bienvenidas;
mod charla;
mod codigo;
mod commands;
mod config;
mod db;
mod economia;
mod errores;
mod estilo;
mod extras;
mod events;
mod permisos;
mod registro;
mod sorteos;
mod tickets;
mod xp;

use anyhow::Result;
use poise::serenity_prelude as serenity;
use songbird::SerenityInit;
use tracing::{error, info};

/// Estado compartido entre comandos.
pub struct Data {
    pub db: db::Database,
    pub xp_cooldown: xp::Cooldown,
    pub automod: automod::motor::Estado,
    pub tickets: tickets::Estado,
    pub charla: charla::Estado,
}

pub type Error = Box<dyn std::error::Error + Send + Sync>;
pub type Context<'a> = poise::Context<'a, Data, Error>;

#[tokio::main]
async fn main() {
    cargar_env_file();

    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info".into()),
        )
        .init();

    if let Err(e) = run().await {
        error!("{e:#}");
        std::process::exit(1);
    }
}

async fn run() -> Result<()> {
    let cfg = config::Config::load().map_err(anyhow::Error::msg)?;

    let db = db::Database::open(cfg.db_path.clone(), Some(cfg.legacy_db_path.clone())).await?;
    info!("base de datos lista en {}", cfg.db_path.display());

    let intents = serenity::GatewayIntents::non_privileged()
        | serenity::GatewayIntents::MESSAGE_CONTENT;
    let dev_guild = cfg.dev_guild_id.map(serenity::GuildId::new);

    let framework = poise::Framework::builder()
        .options(poise::FrameworkOptions {
            commands: commands::all(),
            command_check: Some(|ctx| Box::pin(automod::motor::comprobar_comando(ctx))),
            event_handler: |ctx, event, framework, data| {
                Box::pin(events::manejar(ctx, event, framework, data))
            },
            prefix_options: poise::PrefixFrameworkOptions {
                prefix: Some(cfg.prefix.clone()),
                ..Default::default()
            },
            on_error: |error| Box::pin(manejar_error(error)),
            ..Default::default()
        })
        .setup(move |ctx, ready, framework| {
            let db = db.clone();
            Box::pin(async move {
                info!("Conectado como {}", ready.user.name);
                match dev_guild {
                    Some(guild) => {
                        poise::builtins::register_in_guild(
                            ctx,
                            &framework.options().commands,
                            guild,
                        )
                        .await?;
                        info!("Comandos registrados en el servidor de desarrollo");
                    }
                    None => {
                        poise::builtins::register_globally(ctx, &framework.options().commands)
                            .await?;
                        info!("Comandos registrados globalmente");
                    }
                }
                sorteos::iniciar_bucle(ctx.clone(), db.clone());
                extras::iniciar_bucle_recordatorios(ctx.clone(), db.clone());
                Ok(Data {
                    db,
                    xp_cooldown: xp::Cooldown::new(xp::XP_COOLDOWN),
                    automod: automod::motor::Estado::default(),
                    tickets: tickets::Estado::default(),
                    charla: charla::Estado::default(),
                })
            })
        })
        .build();

    let mut client = serenity::ClientBuilder::new(&cfg.token, intents)
        .framework(framework)
        .register_songbird()
        .cache_settings({
            let mut c = serenity::cache::Settings::default();
            c.max_messages = 500;
            c
        })
        .await?;
    client.start().await?;
    Ok(())
}

/// Errores de comandos: los avisos de usuario se muestran tal cual; el resto se registra.
async fn manejar_error(error: poise::FrameworkError<'_, Data, Error>) {
    match error {
        poise::FrameworkError::Command { error, ctx, .. } => {
            let texto = match error.downcast_ref::<errores::Aviso>() {
                Some(aviso) => aviso.to_string(),
                None => {
                    error!("Error interno en un comando: {error}");
                    "Algo salió mal al ejecutar el comando. Inténtalo de nuevo.".to_string()
                }
            };
            let _ = ctx
                .send(
                    poise::CreateReply::default()
                        .embed(estilo::embed(estilo::CORAL, "❌ Error", &texto))
                        .ephemeral(true),
                )
                .await;
        }
        otro => {
            if let Err(e) = poise::builtins::on_error(otro).await {
                error!("Error al responder a un error de comando: {e}");
            }
        }
    }
}

/// Carga `.env` si existe. Las variables ya definidas en el entorno tienen prioridad.
fn cargar_env_file() {
    let Ok(contenido) = std::fs::read_to_string(".env") else {
        return;
    };
    for linea in contenido.lines() {
        let linea = linea.trim();
        if linea.is_empty() || linea.starts_with('#') {
            continue;
        }
        if let Some((k, v)) = linea.split_once('=') {
            if std::env::var_os(k.trim()).is_none() {
                std::env::set_var(k.trim(), v.trim());
            }
        }
    }
}
