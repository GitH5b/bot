//! Configuración del AutoMod. Usa la misma forma JSON que la versión Python
//! (claves en camelCase), así la configuración importada se lee tal cual.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct AutomodConfig {
    pub enabled: bool,
    pub modules: Modulos,
    pub settings: Ajustes,
    pub bad_words: Vec<String>,
    pub allowed_domains: Vec<String>,
    /// IDs de canal como texto, igual que en Python.
    pub ignored_channels: Vec<String>,
    pub ignored_roles: Vec<String>,
    pub preset_words: Vec<String>,
    pub preset_applied: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Modulos {
    pub badwords: bool,
    pub spam: bool,
    pub invites: bool,
    pub links: bool,
    pub caps: bool,
    pub mentions: bool,
    pub raid: bool,
    /// Omega (IA) no está portada en Rust: estas claves se conservan pero no hacen nada.
    pub aiinsults: bool,
    pub aishadow: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Ajustes {
    pub spam_messages: i64,
    pub spam_seconds: i64,
    pub spam_timeout_minutes: i64,
    pub caps_percent: i64,
    pub caps_min_length: i64,
    pub max_mentions: i64,
    pub raid_joins: i64,
    pub raid_seconds: i64,
    pub min_account_days: i64,
    pub strike_timeout_at: i64,
    pub strike_timeout_minutes: i64,
    pub strike_kick_at: i64,
    pub ai_threshold: f64,
}

impl Default for AutomodConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            modules: Modulos::default(),
            settings: Ajustes::default(),
            bad_words: vec![],
            allowed_domains: vec![],
            ignored_channels: vec![],
            ignored_roles: vec![],
            preset_words: vec![],
            preset_applied: false,
        }
    }
}

impl Default for Modulos {
    fn default() -> Self {
        Self {
            badwords: true,
            spam: true,
            invites: true,
            links: false,
            caps: false,
            mentions: true,
            raid: false,
            aiinsults: true,
            aishadow: true,
        }
    }
}

impl Default for Ajustes {
    fn default() -> Self {
        Self {
            spam_messages: 5,
            spam_seconds: 6,
            spam_timeout_minutes: 5,
            caps_percent: 96,
            caps_min_length: 12,
            max_mentions: 5,
            raid_joins: 6,
            raid_seconds: 10,
            min_account_days: 0,
            strike_timeout_at: 7,
            strike_timeout_minutes: 10,
            strike_kick_at: 10,
            ai_threshold: 0.90,
        }
    }
}

/// Palabras de la lista por defecto (igual que `SLURS` en Python).
pub const SLURS: [&str; 33] = [
    "puta*", "puto*", "mierda*", "pendejo*", "pendeja*", "cabron*", "cabrona*", "verga", "vergas",
    "chinga*", "imbecil*", "idiota*", "estupido*", "estupida*", "hijueputa*", "malparido*",
    "gonorrea", "culero*", "maricon*", "sudaca*", "negrata*", "fuck*", "shit*", "bitch*",
    "asshole*", "bastard*", "cunt*", "nigger*", "nigga*", "faggot*", "retard", "retards",
    "retarded",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Nivel {
    Basico,
    Estricto,
}

impl Nivel {
    pub fn desde(texto: &str) -> Option<Self> {
        match texto {
            "basico" => Some(Self::Basico),
            "estricto" => Some(Self::Estricto),
            _ => None,
        }
    }

    fn datos(self) -> (Modulos, Ajustes, Vec<String>, Vec<String>) {
        let slurs: Vec<String> = SLURS.iter().map(|w| w.to_string()).collect();
        match self {
            Self::Basico => (
                Modulos {
                    links: false,
                    caps: true,
                    raid: true,
                    ..Modulos::default()
                },
                Ajustes {
                    caps_percent: 75,
                    caps_min_length: 15,
                    strike_kick_at: 8,
                    ..Ajustes::default()
                },
                slurs,
                vec![],
            ),
            Self::Estricto => {
                let extra = [
                    "pinche*", "joder*", "jodido*", "gilipollas", "marica*", "cojudo*", "huevon*",
                    "mamaguevo*", "hdp", "ctm", "zorra*", "tarado*", "subnormal*", "mongolico*", "carajo",
                ];
                let mut palabras = slurs;
                palabras.extend(extra.iter().map(|w| w.to_string()));
                let dominios = [
                    "youtube.com", "youtu.be", "tenor.com", "giphy.com", "imgur.com", "discord.com",
                    "discordapp.com", "twitch.tv", "twitter.com", "x.com", "github.com", "spotify.com",
                    "wikipedia.org",
                ];
                (
                    Modulos {
                        links: true,
                        caps: true,
                        raid: true,
                        ..Modulos::default()
                    },
                    Ajustes {
                        spam_messages: 4,
                        spam_seconds: 5,
                        spam_timeout_minutes: 10,
                        caps_percent: 60,
                        caps_min_length: 10,
                        max_mentions: 4,
                        raid_joins: 5,
                        min_account_days: 3,
                        strike_timeout_at: 2,
                        strike_timeout_minutes: 120,
                        strike_kick_at: 4,
                        ..Ajustes::default()
                    },
                    palabras,
                    dominios.iter().map(|d| d.to_string()).collect(),
                )
            }
        }
    }
}

/// Aplica un preset sin borrar las palabras ni dominios que el servidor añadió a mano.
pub fn aplicar_preset(c: &mut AutomodConfig, nivel: Nivel) {
    let (mut modulos, ajustes, palabras, dominios) = nivel.datos();
    // Un preset no debe reactivar el modo sombra si se apagó a propósito.
    modulos.aiinsults = c.modules.aiinsults;
    modulos.aishadow = c.modules.aishadow;

    let previas: HashSet<&String> = c.preset_words.iter().collect();
    let mut palabras_nuevas: Vec<String> = c
        .bad_words
        .iter()
        .filter(|w| !previas.contains(w))
        .cloned()
        .chain(palabras.iter().cloned())
        .collect();
    palabras_nuevas = uniq(palabras_nuevas);

    let mut dominios_nuevos = c.allowed_domains.clone();
    dominios_nuevos.extend(dominios);

    c.enabled = true;
    c.modules = modulos;
    c.settings = ajustes;
    c.bad_words = palabras_nuevas;
    c.allowed_domains = uniq(dominios_nuevos);
    c.preset_words = palabras;
    c.preset_applied = true;
}

fn uniq(v: Vec<String>) -> Vec<String> {
    let mut vistos = HashSet::new();
    v.into_iter().filter(|x| vistos.insert(x.clone())).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_json_usa_las_mismas_claves_que_python() {
        let json = r#"{"enabled":true,"modules":{"spam":false},"settings":{"spamMessages":3},
                       "badWords":["tonto*"],"allowedDomains":["github.com"],"presetApplied":true}"#;
        let cfg: AutomodConfig = serde_json::from_str(json).unwrap();
        assert!(!cfg.modules.spam);
        assert!(cfg.modules.invites); // valor por defecto
        assert_eq!(cfg.settings.spam_messages, 3);
        assert_eq!(cfg.settings.spam_seconds, 6); // valor por defecto
        assert_eq!(cfg.bad_words, vec!["tonto*".to_string()]);
        let vuelta = serde_json::to_value(&cfg).unwrap();
        assert_eq!(vuelta["badWords"][0], "tonto*");
        assert_eq!(vuelta["settings"]["strikeKickAt"], 10);
    }

    #[test]
    fn preset_basico_no_pierde_palabras_propias() {
        let mut cfg = AutomodConfig::default();
        cfg.bad_words = vec!["mi-palabra".into()];
        aplicar_preset(&mut cfg, Nivel::Basico);
        assert!(cfg.bad_words.contains(&"mi-palabra".to_string()));
        assert!(cfg.bad_words.contains(&"idiota*".to_string()));
        assert!(!cfg.modules.links);
        assert!(cfg.modules.caps);
        // Aplicar otra vez no duplica nada.
        let antes = cfg.bad_words.len();
        aplicar_preset(&mut cfg, Nivel::Basico);
        assert_eq!(cfg.bad_words.len(), antes);
    }

    #[test]
    fn preset_estricto_anade_dominios_y_enlaces() {
        let mut cfg = AutomodConfig::default();
        aplicar_preset(&mut cfg, Nivel::Estricto);
        assert!(cfg.modules.links);
        assert!(cfg.allowed_domains.contains(&"github.com".to_string()));
        assert_eq!(cfg.settings.strike_kick_at, 4);
    }
}
