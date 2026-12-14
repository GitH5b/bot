use crate::{codigo, estilo, Context, Error};

#[derive(Debug, poise::ChoiceParameter)]
pub enum Lenguaje {
    #[name = "Python"]
    Python,
    #[name = "JavaScript"]
    JavaScript,
    #[name = "Rust"]
    Rust,
    #[name = "Go"]
    Go,
}

impl From<Lenguaje> for codigo::Lang {
    fn from(l: Lenguaje) -> Self {
        match l {
            Lenguaje::Python => codigo::Lang::Python,
            Lenguaje::JavaScript => codigo::Lang::JavaScript,
            Lenguaje::Rust => codigo::Lang::Rust,
            Lenguaje::Go => codigo::Lang::Go,
        }
    }
}

/// Dusk escribe código: dile qué programa quieres y en qué lenguaje.
#[poise::command(slash_command, prefix_command)]
pub async fn codigo(
    ctx: Context<'_>,
    #[description = "Lenguaje"] lenguaje: Lenguaje,
    #[description = "Qué quieres (p. ej. fizzbuzz, factorial, servidor web)"] pedido: String,
) -> Result<(), Error> {
    let lang: codigo::Lang = lenguaje.into();
    match codigo::buscar(&pedido) {
        Some(tarea) => {
            let texto = format!("```{}\n{}\n```", lang.etiqueta(), tarea.codigo(lang));
            estilo::info(ctx, &format!("💻 {}", tarea.nombre), texto).await
        }
        None => {
            let lista = codigo::TAREAS.iter().map(|t| format!("• {}", t.nombre)).collect::<Vec<_>>().join("\n");
            estilo::responder(
                ctx,
                estilo::CORAL,
                "💻 No sé escribir eso todavía",
                format!("Puedo generar:\n{lista}"),
            )
            .await
        }
    }
}

pub fn commands() -> Vec<poise::Command<crate::Data, Error>> {
    vec![codigo()]
}
