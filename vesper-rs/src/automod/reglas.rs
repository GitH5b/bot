//! Reglas puras del AutoMod: normalización, palabras prohibidas, invitaciones,
//! enlaces, mayúsculas y spam. No tocan Discord ni la base de datos.

use std::sync::OnceLock;

use regex::Regex;
use unicode_normalization::UnicodeNormalization;

/// Minúsculas, sin acentos ni caracteres invisibles, y con los leet más comunes deshechos
/// (`p7ta` -> `puta`). Igual que `normalize_text` en Python.
pub fn normalizar(texto: &str) -> String {
    texto
        .to_lowercase()
        .nfd()
        .filter_map(|c| {
            if ('\u{300}'..='\u{36f}').contains(&c) || matches!(c, '\u{200b}'..='\u{200d}' | '\u{feff}') {
                return None;
            }
            Some(match c {
                '0' => 'o',
                '1' => 'i',
                '3' => 'e',
                '4' => 'a',
                '5' => 's',
                '7' => 't',
                '@' => 'a',
                '$' => 's',
                otro => otro,
            })
        })
        .collect()
}

/// Caracteres de palabra: letras y dígitos (como `[^\W_]` en Python).
fn es_palabra(c: char) -> bool {
    c.is_alphanumeric()
}

#[derive(Debug, PartialEq, Eq)]
pub struct Coincidencia {
    /// El término exacto de la lista que coincidió (p. ej. `idiota*`).
    pub termino: String,
    /// El fragmento del texto que coincidió.
    pub texto: String,
}

/// Busca la primera palabra prohibida en un texto ya normalizado.
/// Un término sin `*` debe ser una palabra completa; con `*`, es un prefijo.
/// Esto reemplaza los lookbehind/lookahead de Python, que el crate `regex` no soporta.
pub fn buscar_palabra(texto_normalizado: &str, palabras: &[String]) -> Option<Coincidencia> {
    let mut mejor: Option<(usize, Coincidencia)> = None;

    for palabra in palabras {
        let comodin = palabra.ends_with('*');
        let base_cruda = if comodin { &palabra[..palabra.len() - 1] } else { palabra.as_str() };
        let base = normalizar(base_cruda);
        if base.is_empty() {
            continue;
        }
        for (pos, _) in texto_normalizado.match_indices(&base) {
            let antes_ok = texto_normalizado[..pos].chars().next_back().map_or(true, |c| !es_palabra(c));
            if !antes_ok {
                continue;
            }
            let fin = pos + base.len();
            let texto = if comodin {
                let sufijo: usize = texto_normalizado[fin..]
                    .chars()
                    .take_while(|c| es_palabra(*c))
                    .map(char::len_utf8)
                    .sum();
                &texto_normalizado[pos..fin + sufijo]
            } else {
                let despues_ok = texto_normalizado[fin..].chars().next().map_or(true, |c| !es_palabra(c));
                if !despues_ok {
                    continue;
                }
                &texto_normalizado[pos..fin]
            };
            let candidato = Coincidencia {
                termino: palabra.clone(),
                texto: texto.to_string(),
            };
            // Gana la coincidencia más a la izquierda; en empate, el término que aparece antes en la lista.
            if mejor.as_ref().map_or(true, |(p, _)| pos < *p) {
                mejor = Some((pos, candidato));
            }
        }
    }
    mejor.map(|(_, c)| c)
}

fn re_invitacion() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"(?i)(discord\.gg|discord(?:app)?\.com/invite|dsc\.gg)/[\w-]+").unwrap())
}

fn re_url() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"(?i)(?:https?://|www\.)([^\s/?#<>]+)").unwrap())
}

pub fn es_invitacion(texto: &str) -> bool {
    re_invitacion().is_match(texto)
}

/// Hay algún enlace cuyo dominio no está en la lista de permitidos (incluye subdominios).
pub fn enlace_no_permitido(texto: &str, permitidos: &[String]) -> bool {
    re_url().captures_iter(texto).any(|c| {
        let host = c[1].to_lowercase();
        let host = host.strip_prefix("www.").unwrap_or(&host);
        let host = host.split(':').next().unwrap_or(host);
        !permitidos
            .iter()
            .any(|d| host == d || host.ends_with(&format!(".{d}")))
    })
}

/// Demasiadas mayúsculas. Solo se evalúa si hay suficientes letras.
pub fn gritando(texto: &str, porcentaje: i64, minimo_letras: i64) -> bool {
    let letras: Vec<char> = texto.chars().filter(|c| c.is_alphabetic()).collect();
    if (letras.len() as i64) < minimo_letras || letras.is_empty() {
        return false;
    }
    let mayusculas = letras.iter().filter(|c| c.is_uppercase()).count();
    (mayusculas as f64 / letras.len() as f64) * 100.0 >= porcentaje as f64
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lista(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn normaliza_acentos_leet_y_mayusculas() {
        assert_eq!(normalizar("PÚTA"), "puta");
        assert_eq!(normalizar("pu7a"), "puta");
        assert_eq!(normalizar("id\u{200b}iota"), "idiota");
        assert_eq!(normalizar("h0la5"), "holas");
    }

    #[test]
    fn palabra_completa_y_prefijo() {
        let palabras = lista(&["idiota*", "tonto"]);
        assert!(buscar_palabra("eres un idiota.", &palabras).is_some());
        assert_eq!(buscar_palabra("eres idiotas", &palabras).unwrap().texto, "idiotas");
        assert_eq!(buscar_palabra("eres tonto", &palabras).unwrap().termino, "tonto");
        // "tonto" no debe coincidir dentro de otra palabra.
        assert!(buscar_palabra("tontorrón", &palabras).is_none());
        assert!(buscar_palabra("mi tiotas", &palabras).is_none());
    }

    #[test]
    fn gana_la_coincidencia_mas_a_la_izquierda() {
        let palabras = lista(&["tonto", "idiota*"]);
        let r = buscar_palabra("idiota y tonto", &palabras).unwrap();
        assert_eq!(r.termino, "idiota*");
    }

    #[test]
    fn detecta_invitaciones_y_enlaces() {
        assert!(es_invitacion("mira discord.gg/abc123"));
        assert!(es_invitacion("DISCORD.COM/INVITE/xyz"));
        assert!(!es_invitacion("hola discord"));

        let permitidos = lista(&["github.com"]);
        assert!(!enlace_no_permitido("https://github.com/a", &permitidos));
        assert!(!enlace_no_permitido("https://gist.github.com/a", &permitidos));
        assert!(enlace_no_permitido("https://evil.com", &permitidos));
        assert!(enlace_no_permitido("www.evil.com/x", &permitidos));
        assert!(!enlace_no_permitido("texto sin enlaces", &permitidos));
    }

    #[test]
    fn mayusculas_respetan_el_minimo() {
        assert!(gritando("HOLA AMIGOS QUE TAL", 75, 10));
        assert!(!gritando("HOLA", 75, 10)); // muy corto
        assert!(!gritando("Hola amigos que tal", 75, 10));
        assert!(!gritando("1234 !!!", 75, 0));
    }
}
