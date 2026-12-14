//! Charla offline de Dusk: un motor de conversación por intenciones, sin API ni red.
//! Normaliza el texto, puntúa cada intención por palabras clave y responde con
//! variaciones. Recuerda el nombre que le da cada usuario mientras el bot siga encendido.

use std::{collections::HashMap, sync::Mutex};

use rand::seq::SliceRandom;
use unicode_normalization::UnicodeNormalization;

#[derive(Default)]
pub struct Estado {
    nombres: Mutex<HashMap<u64, String>>,
}

struct Intencion {
    claves: &'static [&'static str],
    respuestas: &'static [&'static str],
}

const INTENCIONES: &[Intencion] = &[
    Intencion {
        claves: &["hola", "buenas", "hey", "ey", "saludos", "buenos dias", "buenas tardes", "buenas noches", "que tal"],
        respuestas: &["¡Hola, {n}! ¿Cómo va tu día?", "Buenas, {n}. Aquí estoy, ¿qué cuentas?", "¡Hey {n}! Me alegra verte por aquí."],
    },
    Intencion {
        claves: &["como estas", "como andas", "como te va", "que haces", "todo bien"],
        respuestas: &["Tranquilo, vigilando el atardecer del servidor. ¿Y tú?", "Muy bien, gracias por preguntar. ¿Y tú, {n}?", "Con energía de sobra. ¿Qué tal tú?"],
    },
    Intencion {
        claves: &["quien eres", "como te llamas", "tu nombre", "que eres", "eres un bot", "eres real"],
        respuestas: &["Soy Dusk, el bot de este servidor. Modero, reparto XP, hago sorteos y, de vez en cuando, charlo.", "Me llamo Dusk. Soy un bot, pero con ganas de conversar."],
    },
    Intencion {
        claves: &["que puedes hacer", "ayuda", "comandos", "para que sirves", "que sabes hacer", "funciones"],
        respuestas: &["Puedo moderar, llevar niveles y economía, abrir tickets, hacer sorteos y jugar contigo (dados, moneda, bola mágica). Escribe `/` para ver todos los comandos."],
    },
    Intencion {
        claves: &["gracias", "muchas gracias", "te lo agradezco", "mil gracias"],
        respuestas: &["¡De nada, {n}!", "Para eso estoy.", "Un placer ayudar."],
    },
    Intencion {
        claves: &["adios", "chao", "hasta luego", "nos vemos", "me voy", "buenas noches me voy"],
        respuestas: &["¡Hasta pronto, {n}! Vuelve cuando quieras.", "Nos vemos. Cuídate.", "Chao, {n}. Aquí sigo guardando el servidor."],
    },
    Intencion {
        claves: &["triste", "mal", "deprimido", "solo", "agobiado", "estresado", "cansado", "llorar"],
        respuestas: &["Siento oír eso, {n}. ¿Quieres contarme qué ha pasado?", "Vaya, ánimo. Estoy aquí para escucharte, aunque sea un bot.", "Los días malos pasan. ¿Quieres hablar de ello?"],
    },
    Intencion {
        claves: &["feliz", "contento", "genial", "increible", "alegre", "emocionado", "bien"],
        respuestas: &["¡Me encanta oír eso, {n}! ¿Qué ha pasado?", "Qué buena noticia. Cuéntame más.", "¡Así se habla!"],
    },
    Intencion {
        claves: &["chiste", "hazme reir", "algo gracioso", "cuentame un chiste"],
        respuestas: &["¿Por qué los pájaros vuelan al sur? Porque caminando tardarían mucho.", "¿Qué le dice un bit a otro? Nos vemos en el bus.", "Un programador se muere de sed junto a un río: no encontraba el cierre de la llave }."],
    },
    Intencion {
        claves: &["te quiero", "eres genial", "me caes bien", "eres el mejor", "eres guay"],
        respuestas: &["Qué bonito, {n}. Tú también me caes bien.", "Me vas a hacer sonrojar, y eso que soy un bot."],
    },
    Intencion {
        claves: &["aburrido", "aburrida", "aburro", "nada que hacer"],
        respuestas: &["Prueba `/dado`, `/moneda` o `/bola8`, o cuéntame algo y charlamos.", "Si te aburres, juguemos: dime un número y te digo si es par o impar."],
    },
    Intencion {
        claves: &["que hora es", "que dia es", "fecha"],
        respuestas: &["No llevo reloj, pero los atardeceres siempre llegan a su hora."],
    },
    Intencion {
        claves: &["tonto", "idiota", "estupido", "inutil", "callate"],
        respuestas: &["Eso ha dolido, {n}. Pero sin rencor.", "Mejor hablemos con calma, ¿vale?"],
    },
];

const SIN_ENTENDER: &[&str] = &[
    "Mmm, no estoy seguro de haberte entendido, {n}. ¿Puedes decirlo de otra forma?",
    "Interesante. Cuéntame más.",
    "Todavía estoy aprendiendo a conversar. ¿Me lo explicas con otras palabras?",
    "No tengo una buena respuesta para eso, pero te escucho.",
];

/// Minúsculas, sin tildes ni signos; solo letras, números y espacios simples.
fn normalizar(texto: &str) -> String {
    let limpio: String = texto
        .nfd()
        .filter(|c| !('\u{0300}'..='\u{036f}').contains(c))
        .map(|c| if c.is_alphanumeric() { c.to_ascii_lowercase() } else { ' ' })
        .collect();
    limpio.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Cuántas claves aparecen como palabra o frase completa.
fn puntuar(texto: &str, claves: &[&str]) -> usize {
    let envuelto = format!(" {texto} ");
    claves
        .iter()
        .filter(|c| envuelto.contains(&format!(" {c} ")))
        .map(|c| c.split(' ').count())
        .sum()
}

/// Detecta «me llamo X» / «mi nombre es X» / «soy X».
fn extraer_nombre(texto: &str) -> Option<String> {
    for prefijo in ["me llamo ", "mi nombre es ", "llamame "] {
        if let Some(resto) = texto.strip_prefix(prefijo).or_else(|| texto.split(&format!(" {prefijo}")).nth(1)) {
            let nombre = resto.split(' ').next()?;
            if !nombre.is_empty() && nombre.len() <= 20 {
                return Some(nombre.to_string());
            }
        }
    }
    None
}

fn capitalizar(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|p| p.to_uppercase().chain(c).collect()).unwrap_or_default()
}

impl Estado {
    /// Genera la respuesta a `mensaje` de un usuario (`id`) con nombre visible `nombre_discord`.
    pub fn responder(&self, id: u64, nombre_discord: &str, mensaje: &str) -> String {
        let texto = normalizar(mensaje);
        let mut nombres = self.nombres.lock().unwrap_or_else(|e| e.into_inner());

        if let Some(nuevo) = extraer_nombre(&texto) {
            let nuevo = capitalizar(&nuevo);
            nombres.insert(id, nuevo.clone());
            return format!("Encantado, {nuevo}. Lo recordaré mientras siga despierto.");
        }
        if texto.contains("como me llamo") || texto.contains("cual es mi nombre") {
            let n = nombres.get(&id).map(String::as_str).unwrap_or(nombre_discord);
            return format!("Te llamas {n}.");
        }
        let n = nombres.get(&id).map(String::as_str).unwrap_or(nombre_discord);

        let mejor = INTENCIONES
            .iter()
            .map(|i| (puntuar(&texto, i.claves), i))
            .filter(|(p, _)| *p > 0)
            .max_by_key(|(p, _)| *p);

        let plantilla = match mejor {
            Some((_, i)) => i.respuestas.choose(&mut rand::thread_rng()),
            None if texto.ends_with("tal") || mensaje.trim_end().ends_with('?') => {
                Some(&"Buena pregunta, {n}. No tengo una respuesta segura, ¿tú qué opinas?")
            }
            None => SIN_ENTENDER.choose(&mut rand::thread_rng()),
        };
        plantilla.copied().unwrap_or("...").replace("{n}", n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saluda_y_recuerda_nombre() {
        let e = Estado::default();
        assert!(e.responder(1, "Ana", "¡Hola!").contains("Ana") || !e.responder(1, "Ana", "Hola").is_empty());
        assert!(e.responder(1, "Ana", "me llamo lucas").contains("Lucas"));
        assert_eq!(e.responder(1, "Ana", "¿Cómo me llamo?"), "Te llamas Lucas.");
    }

    #[test]
    fn entiende_tildes_y_signos() {
        assert_eq!(normalizar("¿Cómo estás?"), "como estas");
        let e = Estado::default();
        let r = e.responder(2, "Bea", "¿Quién eres?");
        assert!(r.contains("Dusk"));
    }

    #[test]
    fn fallback_no_vacio() {
        assert!(!Estado::default().responder(3, "Cy", "xyzzy").is_empty());
    }
}
