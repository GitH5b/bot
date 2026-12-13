use std::{env, fs, path::{Path, PathBuf}};

/// Configuración leída del entorno o de `token.txt`.
pub struct Config {
    pub token: String,
    pub dev_guild_id: Option<u64>,
    pub prefix: String,
    /// Base SQLite de Vesper (Rust).
    pub db_path: PathBuf,
    /// Base SQLite de la versión Python, solo para la importación inicial.
    pub legacy_db_path: PathBuf,
}

impl Config {
    pub fn load() -> Result<Self, String> {
        let token = env_no_vacia("DISCORD_TOKEN")
            .or_else(|| read_token_file("token.txt"))
            .ok_or("Falta el token: define DISCORD_TOKEN o crea token.txt")?;

        let dev_guild_id = match env_no_vacia("DEV_GUILD_ID") {
            Some(v) => Some(
                v.parse::<u64>()
                    .map_err(|_| "DEV_GUILD_ID debe ser un número")?,
            ),
            None => None,
        };

        Ok(Self {
            token,
            dev_guild_id,
            prefix: env_no_vacia("PREFIX").unwrap_or_else(|| "!".to_string()),
            db_path: PathBuf::from(env_no_vacia("DB_PATH").unwrap_or_else(|| "vesper.sqlite3".into())),
            legacy_db_path: PathBuf::from(
                env_no_vacia("LEGACY_DB_PATH").unwrap_or_else(|| "database.sqlite3".into()),
            ),
        })
    }
}

fn env_no_vacia(nombre: &str) -> Option<String> {
    env::var(nombre).ok().map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
}

fn read_token_file(path: &str) -> Option<String> {
    if !Path::new(path).exists() {
        return None;
    }
    fs::read_to_string(path)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}
