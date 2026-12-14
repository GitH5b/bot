//! Generador de código offline de Dusk: reconoce qué programa pides (por palabras clave)
//! y devuelve una plantilla probada en el lenguaje elegido. No usa API ni red.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    Python,
    JavaScript,
    Rust,
    Go,
}

impl Lang {
    /// Etiqueta para el bloque de código de Discord.
    pub fn etiqueta(self) -> &'static str {
        match self {
            Lang::Python => "python",
            Lang::JavaScript => "js",
            Lang::Rust => "rust",
            Lang::Go => "go",
        }
    }
}

pub struct Tarea {
    pub nombre: &'static str,
    claves: &'static [&'static str],
    py: &'static str,
    js: &'static str,
    rs: &'static str,
    go: &'static str,
}

impl Tarea {
    pub fn codigo(&self, lang: Lang) -> &'static str {
        match lang {
            Lang::Python => self.py,
            Lang::JavaScript => self.js,
            Lang::Rust => self.rs,
            Lang::Go => self.go,
        }
    }
}

pub const TAREAS: &[Tarea] = &[
    Tarea {
        nombre: "Hola mundo",
        claves: &["hola mundo", "hello world", "hola", "saludo", "imprimir", "print"],
        py: "print(\"¡Hola, mundo!\")",
        js: "console.log(\"¡Hola, mundo!\");",
        rs: "fn main() {\n    println!(\"¡Hola, mundo!\");\n}",
        go: "package main\n\nimport \"fmt\"\n\nfunc main() {\n\tfmt.Println(\"¡Hola, mundo!\")\n}",
    },
    Tarea {
        nombre: "FizzBuzz",
        claves: &["fizzbuzz", "fizz buzz", "fizz"],
        py: "for i in range(1, 101):\n    if i % 15 == 0:\n        print(\"FizzBuzz\")\n    elif i % 3 == 0:\n        print(\"Fizz\")\n    elif i % 5 == 0:\n        print(\"Buzz\")\n    else:\n        print(i)",
        js: "for (let i = 1; i <= 100; i++) {\n  if (i % 15 === 0) console.log(\"FizzBuzz\");\n  else if (i % 3 === 0) console.log(\"Fizz\");\n  else if (i % 5 === 0) console.log(\"Buzz\");\n  else console.log(i);\n}",
        rs: "fn main() {\n    for i in 1..=100 {\n        match (i % 3, i % 5) {\n            (0, 0) => println!(\"FizzBuzz\"),\n            (0, _) => println!(\"Fizz\"),\n            (_, 0) => println!(\"Buzz\"),\n            _ => println!(\"{i}\"),\n        }\n    }\n}",
        go: "package main\n\nimport \"fmt\"\n\nfunc main() {\n\tfor i := 1; i <= 100; i++ {\n\t\tswitch {\n\t\tcase i%15 == 0:\n\t\t\tfmt.Println(\"FizzBuzz\")\n\t\tcase i%3 == 0:\n\t\t\tfmt.Println(\"Fizz\")\n\t\tcase i%5 == 0:\n\t\t\tfmt.Println(\"Buzz\")\n\t\tdefault:\n\t\t\tfmt.Println(i)\n\t\t}\n\t}\n}",
    },
    Tarea {
        nombre: "Factorial",
        claves: &["factorial"],
        py: "def factorial(n: int) -> int:\n    resultado = 1\n    for i in range(2, n + 1):\n        resultado *= i\n    return resultado\n\nprint(factorial(5))  # 120",
        js: "function factorial(n) {\n  let resultado = 1;\n  for (let i = 2; i <= n; i++) resultado *= i;\n  return resultado;\n}\n\nconsole.log(factorial(5)); // 120",
        rs: "fn factorial(n: u64) -> u64 {\n    (1..=n).product()\n}\n\nfn main() {\n    println!(\"{}\", factorial(5)); // 120\n}",
        go: "package main\n\nimport \"fmt\"\n\nfunc factorial(n int) int {\n\tr := 1\n\tfor i := 2; i <= n; i++ {\n\t\tr *= i\n\t}\n\treturn r\n}\n\nfunc main() {\n\tfmt.Println(factorial(5)) // 120\n}",
    },
    Tarea {
        nombre: "Fibonacci",
        claves: &["fibonacci", "fibo"],
        py: "def fibonacci(n: int) -> list[int]:\n    serie = [0, 1]\n    while len(serie) < n:\n        serie.append(serie[-1] + serie[-2])\n    return serie[:n]\n\nprint(fibonacci(10))",
        js: "function fibonacci(n) {\n  const serie = [0, 1];\n  while (serie.length < n) serie.push(serie.at(-1) + serie.at(-2));\n  return serie.slice(0, n);\n}\n\nconsole.log(fibonacci(10));",
        rs: "fn fibonacci(n: usize) -> Vec<u64> {\n    let mut serie = vec![0u64, 1];\n    while serie.len() < n {\n        let k = serie.len();\n        serie.push(serie[k - 1] + serie[k - 2]);\n    }\n    serie.truncate(n);\n    serie\n}\n\nfn main() {\n    println!(\"{:?}\", fibonacci(10));\n}",
        go: "package main\n\nimport \"fmt\"\n\nfunc fibonacci(n int) []int {\n\tserie := []int{0, 1}\n\tfor len(serie) < n {\n\t\tk := len(serie)\n\t\tserie = append(serie, serie[k-1]+serie[k-2])\n\t}\n\treturn serie[:n]\n}\n\nfunc main() {\n\tfmt.Println(fibonacci(10))\n}",
    },
    Tarea {
        nombre: "Número primo",
        claves: &["primo", "primos", "prime"],
        py: "def es_primo(n: int) -> bool:\n    if n < 2:\n        return False\n    i = 2\n    while i * i <= n:\n        if n % i == 0:\n            return False\n        i += 1\n    return True\n\nprint(es_primo(17))  # True",
        js: "function esPrimo(n) {\n  if (n < 2) return false;\n  for (let i = 2; i * i <= n; i++) {\n    if (n % i === 0) return false;\n  }\n  return true;\n}\n\nconsole.log(esPrimo(17)); // true",
        rs: "fn es_primo(n: u64) -> bool {\n    if n < 2 {\n        return false;\n    }\n    let mut i = 2;\n    while i * i <= n {\n        if n % i == 0 {\n            return false;\n        }\n        i += 1;\n    }\n    true\n}\n\nfn main() {\n    println!(\"{}\", es_primo(17)); // true\n}",
        go: "package main\n\nimport \"fmt\"\n\nfunc esPrimo(n int) bool {\n\tif n < 2 {\n\t\treturn false\n\t}\n\tfor i := 2; i*i <= n; i++ {\n\t\tif n%i == 0 {\n\t\t\treturn false\n\t\t}\n\t}\n\treturn true\n}\n\nfunc main() {\n\tfmt.Println(esPrimo(17)) // true\n}",
    },
    Tarea {
        nombre: "Invertir un texto",
        claves: &["invertir", "reverso", "reverse", "al reves", "revertir"],
        py: "def invertir(texto: str) -> str:\n    return texto[::-1]\n\nprint(invertir(\"Dusk\"))  # ksuD",
        js: "const invertir = (texto) => [...texto].reverse().join(\"\");\n\nconsole.log(invertir(\"Dusk\")); // ksuD",
        rs: "fn invertir(texto: &str) -> String {\n    texto.chars().rev().collect()\n}\n\nfn main() {\n    println!(\"{}\", invertir(\"Dusk\")); // ksuD\n}",
        go: "package main\n\nimport \"fmt\"\n\nfunc invertir(texto string) string {\n\tr := []rune(texto)\n\tfor i, j := 0, len(r)-1; i < j; i, j = i+1, j-1 {\n\t\tr[i], r[j] = r[j], r[i]\n\t}\n\treturn string(r)\n}\n\nfunc main() {\n\tfmt.Println(invertir(\"Dusk\")) // ksuD\n}",
    },
    Tarea {
        nombre: "Ordenar una lista",
        claves: &["ordenar", "sort", "ordena", "ordenamiento"],
        py: "numeros = [5, 2, 9, 1]\nprint(sorted(numeros))  # [1, 2, 5, 9]",
        js: "const numeros = [5, 2, 9, 1];\nconsole.log([...numeros].sort((a, b) => a - b)); // [1, 2, 5, 9]",
        rs: "fn main() {\n    let mut numeros = vec![5, 2, 9, 1];\n    numeros.sort();\n    println!(\"{:?}\", numeros); // [1, 2, 5, 9]\n}",
        go: "package main\n\nimport (\n\t\"fmt\"\n\t\"sort\"\n)\n\nfunc main() {\n\tnumeros := []int{5, 2, 9, 1}\n\tsort.Ints(numeros)\n\tfmt.Println(numeros) // [1 2 5 9]\n}",
    },
    Tarea {
        nombre: "Sumar una lista",
        claves: &["sumar", "suma", "sum", "total"],
        py: "numeros = [1, 2, 3, 4]\nprint(sum(numeros))  # 10",
        js: "const numeros = [1, 2, 3, 4];\nconsole.log(numeros.reduce((a, b) => a + b, 0)); // 10",
        rs: "fn main() {\n    let numeros = [1, 2, 3, 4];\n    let total: i32 = numeros.iter().sum();\n    println!(\"{total}\"); // 10\n}",
        go: "package main\n\nimport \"fmt\"\n\nfunc main() {\n\ttotal := 0\n\tfor _, n := range []int{1, 2, 3, 4} {\n\t\ttotal += n\n\t}\n\tfmt.Println(total) // 10\n}",
    },
    Tarea {
        nombre: "Leer un archivo",
        claves: &["leer archivo", "leer fichero", "abrir archivo", "read file", "archivo", "fichero"],
        py: "with open(\"datos.txt\", encoding=\"utf-8\") as f:\n    print(f.read())",
        js: "import { readFileSync } from \"node:fs\";\n\nconsole.log(readFileSync(\"datos.txt\", \"utf-8\"));",
        rs: "use std::fs;\n\nfn main() -> std::io::Result<()> {\n    let texto = fs::read_to_string(\"datos.txt\")?;\n    println!(\"{texto}\");\n    Ok(())\n}",
        go: "package main\n\nimport (\n\t\"fmt\"\n\t\"os\"\n)\n\nfunc main() {\n\tdatos, err := os.ReadFile(\"datos.txt\")\n\tif err != nil {\n\t\tpanic(err)\n\t}\n\tfmt.Println(string(datos))\n}",
    },
    Tarea {
        nombre: "Servidor web básico",
        claves: &["servidor", "server", "http", "web", "api"],
        py: "from http.server import BaseHTTPRequestHandler, HTTPServer\n\nclass Manejador(BaseHTTPRequestHandler):\n    def do_GET(self):\n        self.send_response(200)\n        self.end_headers()\n        self.wfile.write(\"Hola desde Dusk\".encode())\n\nHTTPServer((\"0.0.0.0\", 8080), Manejador).serve_forever()",
        js: "import { createServer } from \"node:http\";\n\ncreateServer((req, res) => {\n  res.end(\"Hola desde Dusk\");\n}).listen(8080, \"0.0.0.0\");",
        rs: "use std::{io::Write, net::TcpListener};\n\nfn main() -> std::io::Result<()> {\n    let escucha = TcpListener::bind(\"0.0.0.0:8080\")?;\n    for conexion in escucha.incoming() {\n        let mut c = conexion?;\n        let cuerpo = \"Hola desde Dusk\";\n        write!(c, \"HTTP/1.1 200 OK\\r\\nContent-Length: {}\\r\\n\\r\\n{cuerpo}\", cuerpo.len())?;\n    }\n    Ok(())\n}",
        go: "package main\n\nimport (\n\t\"fmt\"\n\t\"net/http\"\n)\n\nfunc main() {\n\thttp.HandleFunc(\"/\", func(w http.ResponseWriter, r *http.Request) {\n\t\tfmt.Fprint(w, \"Hola desde Dusk\")\n\t})\n\thttp.ListenAndServe(\"0.0.0.0:8080\", nil)\n}",
    },
];

/// Minúsculas, sin tildes ni signos.
fn normalizar(texto: &str) -> String {
    use unicode_normalization::UnicodeNormalization;
    let limpio: String = texto
        .nfd()
        .filter(|c| !('\u{0300}'..='\u{036f}').contains(c))
        .map(|c| if c.is_alphanumeric() { c.to_ascii_lowercase() } else { ' ' })
        .collect();
    limpio.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// La tarea cuyas palabras clave coinciden mejor con el pedido.
pub fn buscar(pedido: &str) -> Option<&'static Tarea> {
    let texto = format!(" {} ", normalizar(pedido));
    TAREAS
        .iter()
        .map(|t| {
            let p: usize = t
                .claves
                .iter()
                .filter(|c| texto.contains(&format!(" {c} ")))
                .map(|c| c.split(' ').count())
                .sum();
            (p, t)
        })
        .filter(|(p, _)| *p > 0)
        .max_by_key(|(p, _)| *p)
        .map(|(_, t)| t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reconoce_pedidos() {
        assert_eq!(buscar("un FizzBuzz porfa").unwrap().nombre, "FizzBuzz");
        assert_eq!(buscar("¿Es primo un número?").unwrap().nombre, "Número primo");
        assert_eq!(buscar("quiero invertir un texto").unwrap().nombre, "Invertir un texto");
        assert!(buscar("zzz qqq").is_none());
    }

    #[test]
    fn toda_tarea_tiene_los_cuatro_lenguajes() {
        for t in TAREAS {
            for l in [Lang::Python, Lang::JavaScript, Lang::Rust, Lang::Go] {
                assert!(!t.codigo(l).is_empty(), "{} sin {:?}", t.nombre, l);
                // Cabe en un embed junto al bloque de código.
                assert!(t.codigo(l).len() < 3500);
            }
        }
    }
}
