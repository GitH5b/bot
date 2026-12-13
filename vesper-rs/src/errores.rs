//! Errores que se muestran tal cual al usuario. Cualquier otro error se registra
//! en consola y el usuario recibe un mensaje genérico.

use std::fmt;

#[derive(Debug)]
pub struct Aviso(pub String);

impl fmt::Display for Aviso {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Aviso {}

/// Crea un error que se mostrará al usuario.
pub fn aviso(texto: impl Into<String>) -> crate::Error {
    Box::new(Aviso(texto.into()))
}
