# Termi-Chat

Chatea en WhatsApp y Telegram desde la terminal, con burbujas, notas de voz, fotos y videos en alta definición dentro de la misma ventana.

Los clientes de mensajería de escritorio suelen consumir cientos de megas de RAM y abrir ventanas pesadas solo para responder un mensaje. Termi-Chat resuelve eso con una interfaz en Rust de ~1 MB escrita con `ratatui` y un puente en Go que conecta WhatsApp (`whatsmeow`) y Telegram (`gotd/td` sobre MTProto puro) en la misma sesión. Puedes usar solo WhatsApp, solo Telegram o las dos cuentas a la vez, tanto con teclado como con ratón, en macOS y Linux.

| WhatsApp + Telegram | Gestor de cuentas (F3) |
|---|---|
| ![Conversación unificada con audioburbujas y foto inline](docs/img/conversacion.png) | ![Gestor multi-cuenta de WhatsApp y Telegram](docs/img/cuentas.png) |
| **Telegram, temas y multi-selección** | **Atajos** |
| ![Chat de Telegram con tema Catppuccin y selección múltiple](docs/img/telegram.png) | ![Hoja de atajos en tema Tokyo Night](docs/img/atajos.png) |

## Qué hace

- **WhatsApp, Telegram o ambos**: conecta tu cuenta de WhatsApp por código QR o número de teléfono, tu cuenta de Telegram con MTProto nativo (código y verificación en dos pasos), o ambas a la vez. Cuando tienes las dos activas, la barra lateral te deja ver todo junto o filtrar entre `Todos`, `WA` y `TG`.
- **Conversaciones ordenadas**: tarjetas de dos líneas con avatar, hora, vista previa, estado en línea o escribiendo, pestañas separadas de `Chats` y `Archivados`, y búsqueda instantánea con `/`.
- **Mensajes y respuestas al vuelo**: sube por el historial mensaje por mensaje con `↑`/`↓` y escribe directamente sobre cualquiera para contestarlo citado, reacciona con `Ctrl+E` o elimina mensajes propios con `Ctrl+D`.
- **Sin lecturas fantasma**: dejar un chat abierto en otra pestaña de `tmux` o en segundo plano no marca tus mensajes nuevos como leídos. Solo se confirman cuando la terminal tiene foco y vuelves a interactuar con el chat.
- **Copiar mensajes y archivos en un gesto**: pulsa `Ctrl+Y` (o clic derecho) para copiar texto, imágenes reales o archivos adjuntos al portapapeles del sistema. Con `Shift+↑` / `Shift+↓` puedes seleccionar varios mensajes y adjuntos a la vez y copiarlos todos juntos en orden cronológico.
- **Audioburbujas reales**: muestra la forma de onda de cada nota de voz, reproduce en vivo con `mpv` a `1x`, `1.5x` o `2x`, avanza automáticamente al siguiente audio del mismo contacto y te deja grabar notas de voz con el micrófono (`Ctrl+G`).
- **Fotos, stickers, videonotas y videos en la terminal**: vista previa en bloques truecolor dentro de las burbujas y apertura en alta definición directa en la terminal usando Kitty Graphics Protocol (compatible con Ghostty, Kitty, WezTerm y `tmux` con `allow-passthrough on`), con metadatos y opción de copiar o abrir en el sistema.
- **A tu gusto**: 5 temas truecolor (*WhatsApp Dark*, *Catppuccin*, *Tokyo Night*, *Gruvbox* y *Nord*) con `F2`, notificaciones de escritorio con `Ctrl+N` y caché local en SQLite para abrir al instante.

## Cómo funciona

![Arquitectura de Termi-Chat](docs/diagramas/arquitectura.svg)

La interfaz en Rust (`ratatui`) no implementa los protocolos de red directamente: arranca `termi-chat-bridge` (escrito en Go) y se comunica con él mediante eventos y comandos JSON-lines. El puente mantiene las sesiones de `whatsmeow` (WhatsApp) y `gotd/td` (Telegram), guarda el historial reciente en SQLite y descarga los adjuntos bajo demanda.

El audio y los videos en terminal se delegan a `mpv` (por socket IPC Unix para notas de voz y `--vo=kitty` para video HD), mientras que `ffmpeg` y `ffprobe` generan las miniaturas, leen duraciones y graban notas de voz en Opus.

Tus sesiones, base de datos y caché multimedia viven en `~/.local/share/termi-chat/`, y tus preferencias en `~/.config/termi-chat/config.json`.

## Instalar

Necesitas Rust (`cargo`) y Go 1.24+ (`go`). `mpv` y `ffmpeg` son opcionales, pero necesarios para reproducir notas de voz, ver videos en terminal, generar miniaturas y grabar audio.

En **macOS**:

```bash
brew install go mpv ffmpeg
```

En **Linux** (Debian / Ubuntu):

```bash
sudo apt install golang-go mpv ffmpeg build-essential
```

Clona el proyecto y ejecuta el instalador:

```bash
git clone https://github.com/marcelopcx/termi-chat.git
cd termi-chat
sh install.sh
```

Quedan instalados `~/.local/bin/termi-chat` y `~/.local/bin/termi-chat-bridge`. Ejecútalo con:

```bash
termi-chat
```

También puedes probar la interfaz sin vincular ninguna cuenta con:

```bash
termi-chat --demo
```

### Conectar WhatsApp y Telegram

Al abrir `termi-chat` por primera vez (o pulsando `F3` en cualquier momento) aparece el gestor de cuentas:

- **WhatsApp (`1`)**: muestra el código QR para escanear desde *WhatsApp → Dispositivos vinculados → Vincular un dispositivo*, o pulsa `p` para vincular con tu número de teléfono y código de 8 dígitos.
- **Telegram (`2`)**: usa tus credenciales de desarrollo gratuitas (`API ID` y `API Hash`) de [my.telegram.org/apps](https://my.telegram.org/apps), introduce tu número con código de país y confirma el código que llega a tu app de Telegram (con soporte para contraseña 2FA). También puedes predefinirlas con `TERMI_CHAT_TG_API_ID` y `TERMI_CHAT_TG_API_HASH`.

Si usas `tmux` y quieres ver fotos y videos en HD dentro de la terminal, añade en tu `~/.tmux.conf`:

```tmux
set -g allow-passthrough on
set -g focus-events on
```

## Uso

Todo se puede controlar con el ratón (lista de chats, filtros `Todos / WA / TG`, pestañas `Chats / Archivados`, clic en audios/fotos/videos y clic derecho para copiar) o con el teclado. Pulsa `?` dentro de la app para ver todos los atajos.

Los más usados:

- `F3` abrir el gestor de cuentas (conectar o desconectar WhatsApp y Telegram)
- `Tab` alternar foco entre barra lateral y chat · `↑` / `↓` moverse entre chats · `←` / `→` cambiar entre *Chats* y *Archivados* · `p` filtrar *Todos / WA / TG* · `a` archivar
- `↑` / `↓` (en el chat) recorrer mensajes uno por uno · escribir directamente responde al mensaje seleccionado
- `Shift+↑` / `Shift+↓` seleccionar varios mensajes o archivos a la vez
- `Enter` enviar mensaje, o (con la caja vacía) reproducir nota de voz / abrir foto o video en HD
- `Ctrl+Y` (o clic derecho) copiar mensaje, imagen, archivo o lote seleccionado · `Ctrl+K` copiar solo la ruta o texto plano
- `Ctrl+G` grabar nota de voz · `Ctrl+T` adjuntar archivo · `Ctrl+E` reaccionar · `Ctrl+S` velocidad de audio (`1x` / `1.5x` / `2x`)
- `/` o `Ctrl+F` buscar conversaciones · `Ctrl+U` saltar al siguiente no leído · `Ctrl+L` ocultar o mostrar la barra lateral
- `F2` cambiar tema · `Ctrl+N` activar o silenciar notificaciones · `Ctrl+Q` salir

Opciones desde línea de comandos:

```bash
termi-chat --demo       # Vista previa interactiva multi-cuenta
termi-chat --logout     # Cierra todas las sesiones guardadas
termi-chat --logout-wa  # Cierra solo WhatsApp
termi-chat --logout-tg  # Cierra solo Telegram
```

## Código

```text
src/
  main.rs          arranque, opciones CLI y bucle principal de eventos y visores HD
  app.rs           estado de chats, cuentas WA/TG, anti-lectura fantasma y atajos
  ui.rs            paneles, burbujas, audioburbujas, 5 temas y modales
  tipos.rs         modelos de datos, paletas truecolor y utilidades de fecha
  puente.rs        cliente JSON-lines hacia termi-chat-bridge
  medios.rs        miniaturas con ffmpeg, visor Kitty Graphics y video HD con mpv
  audio.rs         reproductor mpv por IPC Unix y grabador de voz Opus
  portapapeles.rs  copiado de texto, imágenes, archivos y lotes al portapapeles
  estado.rs        configuración persistente y notificaciones de escritorio
bridge/
  main.go          puente Go, SQLite local, WhatsApp (whatsmeow) y enrutador
  telegram.go      cliente Telegram MTProto nativo (gotd/td)
docs/              diagrama de arquitectura y capturas
install.sh         compila e instala termi-chat y termi-chat-bridge en ~/.local/bin
```

## Licencia

[GNU AGPL v3](LICENSE). Puedes usarlo, modificarlo y compartirlo libremente; si distribuyes una versión modificada o la ofreces como servicio en red, debes publicar también tus cambios bajo la misma licencia.
