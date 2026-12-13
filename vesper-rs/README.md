# Vesper Guard (Rust)

Bot de Discord en Rust. Fases 1 (base), 2 (persistencia), 3 (XP y diversión), 4 (economía), 5 (moderación) 6 (AutoMod sin IA), 7 (bienvenidas), 8 (tickets) y 9 (sorteos) completadas.

## Ejecutar
1. Pon el token en `token.txt` o define `DISCORD_TOKEN`.
2. (Opcional) `DEV_GUILD_ID` para registrar comandos al instante en un servidor de pruebas.
3. `cargo run`

Activa **Message Content Intent** en el Developer Portal (necesario para comandos con prefijo).

### Reinicios automáticos y GitHub Actions
`bash run-bot.sh` compila el bot y lo reinicia 5 segundos después de que termine o se cierre inesperadamente. Se detiene al recibir `Ctrl+C` o `SIGTERM`. En GitHub, configura el secreto `DISCORD_TOKEN` en **Settings → Secrets and variables → Actions** y ejecuta manualmente `Activate Discord bot` desde **Actions**. El runner es temporal y dura como máximo 6 horas; el script no puede reiniciar el bot después de que GitHub termine el runner. Para mantenerlo siempre activo, ejecútalo en un servidor con un supervisor de procesos.

## Variables de entorno
| Variable | Por defecto | Para qué |
|---|---|---|
| `DISCORD_TOKEN` | `token.txt` | Token del bot |
| `DEV_GUILD_ID` | (global) | Registra los comandos solo en ese servidor |
| `PREFIX` | `!` | Prefijo de los comandos con texto |
| `DB_PATH` | `vesper.sqlite3` | Base de datos de Vesper (Rust) |
| `LEGACY_DB_PATH` | `database.sqlite3` | Base de la versión Python, solo para importar la primera vez |

## Base de datos
- `vesper.sqlite3` es independiente de `database.sqlite3` del bot Python: ambos pueden convivir y el Python no se toca.
- Al crearse por primera vez, importa la base Python: tablas `economy`, `levels` y `warns`, y una copia íntegra de todas las secciones en `legacy_sections` (JSON), para no perder datos de módulos aún no portados.
- El esquema está versionado con `PRAGMA user_version`. La importación solo ocurre en una base nueva; para repetirla, borra `vesper.sqlite3` (y sus archivos `-wal`/`-shm`) con el bot apagado.
- Las operaciones de SQLite se ejecutan en `spawn_blocking` para no bloquear el runtime async.

## Comandos
- `/ping`, `!ping`: comprueba que el bot responde.
- `/rank [miembro]`, `!rank [miembro]`: nivel, XP, barra de progreso y posición en el servidor.
- Diversión: `/8ball`, `/dice [NdM]`, `/coin`, `/rps`, `/even` (y sus equivalentes `!8ball`, `!dice`, `!coin`, `!rps`, `!even`).
- Moderación: `/ban`, `/unban`, `/kick`, `/mute` (alias `!timeout`), `/unmute`, `/warn`, `/warns`, `/delwarn`, `/clearwarns`, `/purge` (alias `!limpiar`).
- Economía: `/balance`, `/daily`, `/work`, `/pay`, `/rob`, `/slots`, `/top` (con alias `!bal`, `!pagar`, `!robar`, `!tragamonedas`, `!ranking`).

## Sorteos
- `/giveaway start tiempo premio [ganadores]`: duración de 10 s a 30 días (`30m`, `2h`, `1d`, `1w`, combinables). Hasta 10 sorteos activos por servidor.
- Botón **Participar**: pulsar otra vez sale del sorteo. Los sorteos que terminan se cierran solos (revisión cada 10 s).
- `/giveaway end mensaje_id` cierra un sorteo ahora; `/giveaway reroll mensaje_id` elige otro ganador entre los participantes que aún no han ganado.
- Solo el comando con prefijo tiene una limitación: el premio es una sola palabra (`!giveaway start 1h Nitro 2`). Con `/giveaway start` el premio puede tener espacios.
- Los sorteos se guardan en la base de Rust. Los creados con la versión Python no están en ella: su botón responde «ya terminó».

## Tickets
- `/create-panel canal [staff] [categoria]` (administrador) publica el panel con el botón **Abrir ticket** y guarda el rol de staff y la categoría. Si se omiten, se conservan los anteriores.
- `/open-ticket` o el botón crean un canal privado con el dueño y el staff. Un usuario solo puede tener un ticket abierto; si borraste el canal a mano, el registro obsoleto se limpia y puedes abrir otro.
- Botones **Cerrar ticket** (dueño o staff) y **Reclamar** (staff). Al cerrar se envía la transcripción de hasta 500 mensajes al canal de logs `general` y el canal se borra a los 5 s. El cierre se hace en segundo plano para no bloquear el bot.
- `/add-user` (dueño o staff) y `/remove-user` (staff).
- Máximo 50 tickets abiertos por servidor. Los IDs de los botones son los mismos que en Python, así que los paneles ya publicados siguen funcionando.
- Pendiente: los tickets abiertos con la versión Python no están en la base de Rust. Sus botones de cierre devolverán «no es un ticket registrado»; ciérralos a mano o desde el bot antiguo.

## Bienvenidas
- `welcome-channel`, `goodbye-channel` (administrador) y `auto-role` (gestionar roles) configuran los canales y el rol. Se guardan en la tabla `guild_ids`, y se importan desde la base Python.
- Al entrar: se da el autorol (no a bots), se envía el mensaje de bienvenida y se registra en el log `miembros`. Si no hay canal configurado, se usa el canal del sistema de Discord.
- Al salir: se registra en `miembros` y se envía la despedida (canal de despedida, luego el de bienvenida, luego el del sistema).
- No se portan las tarjetas con imagen (Pillow). El texto es el mismo que en Python.

## AutoMod
- Módulos: `badwords`, `spam`, `invites`, `links`, `caps`, `mentions`. Se configuran con `/modulo`.
- Orden de revisión igual que en Python: spam, palabras prohibidas, invitaciones, enlaces, menciones y mayúsculas. El primero que coincide sanciona el mensaje.
- Palabras prohibidas: se normalizan (minúsculas, sin acentos, leet como `p7ta` → `puta`). Un término con `*` al final es un prefijo; sin `*`, debe ser una palabra completa.
- Castigo: borra el mensaje, avisa en el canal (se borra a los 2 s), añade un aviso y escala por número de avisos (timeout o expulsión según `strikeTimeoutAt` y `strikeKickAt`).
- Quien tiene permiso de gestionar mensajes queda fuera del AutoMod.
- Configuración con `/automod`, `/modulo`, `/preset basico|estricto`, `/add-word`, `/remove-word`, `/list-words` e `/ignorechannel`.
- Se guarda como JSON en la tabla `automod_config`, con las mismas claves que en Python. La configuración de tu base se importa tal cual.
- Los comandos con prefijo se revisan antes de ejecutarse (`command_check`). Si el AutoMod sanciona el mensaje, el comando no se ejecuta. Las ediciones también se revisan, sin contar para el anti-spam, igual que en Python.
- Pendiente: Omega (IA) y el modo sombra, el registro de casos con botón de falso positivo, la detección de raid, los dominios permitidos por comando y las categorías ignoradas.

## Moderación
- Cada comando exige el permiso de Discord correspondiente (BAN_MEMBERS, KICK_MEMBERS, MODERATE_MEMBERS o MANAGE_MESSAGES), además de la jerarquía de roles.
- Jerarquía: no puedes sancionar a alguien con rol igual o superior al tuyo, ni al dueño, ni a ti mismo. Para ban, kick y timeout, el bot también debe tener un rol por encima del objetivo. Los avisos solo comprueban tu jerarquía.
- Los avisos se guardan en la base y se numeran desde el más antiguo. `warns` muestra los últimos 15.
- Los logs de moderación se envían al canal de la categoría `moderacion` (o al canal general del servidor si no hay uno específico). Los canales importados de la base Python ya están disponibles.
- `purge` borra mensajes de menos de 14 días, porque Discord no permite borrar en bloque los más antiguos. El comando en modo prefijo no se borra a sí mismo.
- Pendiente: `softban`, `lock`/`slowmode` y los comandos de roles y apodos.

## Economía
- `daily`: 100–300 monedas cada 24 h, más un bono de 20 por día de racha (hasta 10 días). La racha se pierde si pasan más de 48 h.
- `work`: 20–120 monedas cada hora.
- `pay`: transferencia atómica; nunca debita sin acreditar.
- `rob`: exige 50 monedas a ambos lados, 30 min de cooldown para el ladrón y 30 min de protección para la víctima tras un robo. Tiene 40 % de probabilidad de fallo, con multa.
- `slots`: apuesta entre 10 y 10000. Tres iguales pagan 3×, 5× (💎) o 10× (7️⃣); dos iguales, 1.5×.
- Los cooldowns y las rachas se guardan en la base y se importan desde la base Python al migrar a la versión 2 del esquema.

## XP
- Cada mensaje de un humano en un servidor da entre 15 y 25 XP, con un cooldown de 60 s por miembro.
- Subir de nivel cuesta `nivel × 100` XP, igual que en la versión Python. Al subir de nivel el bot lo anuncia en el canal.
- El cooldown vive en memoria: se reinicia al reiniciar el bot, como en la versión Python.

## Pruebas
`cargo test`

Las pruebas cubren la fórmula de XP, la barra, el cooldown, los dados, la base de datos y la importación. La conexión real con Discord no se prueba sin token.
