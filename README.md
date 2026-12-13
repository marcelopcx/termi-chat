# Termi-Chat

Cliente de WhatsApp y Telegram para la terminal, con burbujas, notas de voz, fotos y videos en alta definición dentro de la misma ventana.

Puedes conectar **solo WhatsApp**, **solo Telegram** o **ambas cuentas a la vez**, y usar todo con teclado o ratón en macOS y Linux. La interfaz corre en Rust (`ratatui`, ~1 MB) y el puente de mensajería está escrito en Go (`whatsmeow` + `gotd/td` sobre MTProto puro).

| WhatsApp + Telegram | Gestor de cuentas (`F3`) |
|---|---|
| ![Conversación unificada con audioburbujas y foto inline](docs/img/conversacion.png) | ![Gestor multi-cuenta de WhatsApp y Telegram](docs/img/cuentas.png) |
| **Telegram, temas y multi-selección** | **Atajos** |
| ![Chat de Telegram con tema Catppuccin y selección múltiple](docs/img/telegram.png) | ![Hoja de atajos en tema Tokyo Night](docs/img/atajos.png) |

## Instalación

### 1. Requisitos

- **Obligatorios**: Rust (`cargo`) y Go 1.24+ (`go`).
- **Opcionales recomendados**: `mpv` y `ffmpeg` (para notas de voz, grabación con micrófono, miniaturas y videos en terminal).

En **macOS**:

```bash
brew install go mpv ffmpeg
```

En **Linux** (Debian / Ubuntu):

```bash
sudo apt install golang-go mpv ffmpeg build-essential
```

### 2. Compilar e instalar

```bash
git clone https://github.com/marcelopcx/termi-chat.git
cd termi-chat
sh install.sh
```

Esto instala `~/.local/bin/termi-chat` y `~/.local/bin/termi-chat-bridge`.

### 3. Abrir o probar en modo demo

```bash
termi-chat         # Abre el cliente normal
termi-chat --demo  # Vista previa interactiva sin vincular cuentas
```

## Conectar tus cuentas

La primera vez que abres `termi-chat` aparece el gestor de cuentas (también puedes abrirlo en cualquier momento pulsando **`F3`**).

### WhatsApp (`1`)

1. Pulsa `1` en el gestor de cuentas.
2. Escanea el código QR desde **WhatsApp → Dispositivos vinculados → Vincular un dispositivo**.
3. Si prefieres no usar QR, pulsa `p` en la pantalla del QR para vincular con tu número y un código de 8 dígitos.

### Telegram (`2`)

Telegram pide credenciales propias de desarrollador (gratuitas, se configuran una sola vez):

1. Entra en [my.telegram.org/apps](https://my.telegram.org/apps) e inicia sesión con tu número.
2. Crea una app con cualquier nombre corto alfanumérico (por ejemplo `termichat`), plataforma **Desktop**, y guarda tu **API ID** y **API Hash**.
3. En `termi-chat`, pulsa `2` en el gestor de cuentas, escribe tu API ID, API Hash y número con código de país (ej. `+584121234567`).
4. Introduce el código que te llega a Telegram (y tu contraseña 2FA si la tienes activada).

*(También puedes predefinir las credenciales con las variables `TERMI_CHAT_TG_API_ID` y `TERMI_CHAT_TG_API_HASH`.)*

### Si usas `tmux`

Para ver fotos y videos en HD dentro de la terminal y detectar cambios de ventana correctamente, añade esto en tu `~/.tmux.conf`:

```tmux
set -g allow-passthrough on
set -g focus-events on
```

## Qué incluye

- **Una o dos redes**: usa WhatsApp, Telegram o ambos en la misma ventana, con filtro rápido `Todos / WA / TG` en la barra lateral.
- **Sin lecturas fantasma**: dejar un chat abierto en otra pestaña o en segundo plano no marca los mensajes nuevos como leídos hasta que vuelves a interactuar con él.
- **Respuestas rápidas**: sube por los mensajes con `↑` / `↓` y empieza a escribir directamente sobre cualquiera para contestarlo citado.
- **Copiado real al portapapeles**: copia texto, imágenes reales o archivos adjuntos con `Ctrl+Y` (o clic derecho). Con `Shift+↑` / `Shift+↓` seleccionas varios mensajes y archivos a la vez para copiarlos juntos.
- **Audioburbujas**: forma de onda real, reproducción en vivo con `mpv` a `1x`, `1.5x` o `2x`, avance automático al siguiente audio y grabación con micrófono (`Ctrl+G`).
- **Fotos, stickers y videos en terminal**: vista previa en bloques truecolor dentro de cada burbuja y visor en alta definición directo en la terminal (Ghostty, Kitty, WezTerm y `tmux`).
- **5 temas truecolor**: *WhatsApp Dark*, *Catppuccin*, *Tokyo Night*, *Gruvbox* y *Nord* (`F2`), además de notificaciones de escritorio (`Ctrl+N`) y caché local en SQLite.

## Atajos

Todo funciona también con el ratón (seleccionar chats, cambiar filtros o pestañas, reproducir audios, abrir fotos/videos y clic derecho para copiar). Pulsa **`?`** dentro de la app para ver la ayuda en cualquier momento.

### Barra lateral (`Tab` para enfocar)

| Tecla | Acción |
|---|---|
| `↑` / `↓` o `j` / `k` | Moverse entre conversaciones (previsualiza sin marcar como leído) |
| `Enter` / `Tab` | Entrar al chat y marcarlo como leído |
| `r` | Marcar el chat seleccionado como leído sin abrirlo |
| `R` | Marcar todos los chats de la vista actual como leídos |
| `←` / `→` | Cambiar entre **Chats** y **Archivados** |
| `p` | Filtrar plataforma (**Todos** / **WA** / **TG**) |
| `a` | Archivar o desarchivar el chat seleccionado |
| `/` | Buscar conversaciones (activas y archivadas) |

### Dentro del chat

| Tecla | Acción |
|---|---|
| `Enter` | Enviar mensaje (o, si la caja está vacía, abrir/reproducir el mensaje seleccionado) |
| `↑` / `↓` | Seleccionar mensajes uno por uno (escribe directo para responder citado) |
| `Shift+↑` / `Shift+↓` | Seleccionar varios mensajes o archivos a la vez |
| `Ctrl+Y` / clic derecho | Copiar texto, imagen, archivo o lote seleccionado al portapapeles |
| `Ctrl+K` | Copiar solo la ruta del archivo o la selección como texto plano |
| `Ctrl+E` | Reaccionar al mensaje seleccionado |
| `Ctrl+D` | Eliminar mensaje propio |
| `Ctrl+O` | Abrir adjunto en la aplicación del sistema |
| `Esc` | Cancelar selección, cita o detener audio |

### Audio, archivos y controles generales

| Tecla | Acción |
|---|---|
| `Ctrl+G` | Grabar y enviar nota de voz |
| `Ctrl+S` | Cambiar velocidad de reproducción de audio (`1x` / `1.5x` / `2x`) |
| `Ctrl+T` | Adjuntar y enviar archivo |
| `Ctrl+U` | Saltar al siguiente chat sin leer |
| `Ctrl+L` | Mostrar u ocultar la barra lateral |
| `F3` | Abrir gestor de cuentas (WhatsApp / Telegram) |
| `F2` | Cambiar tema |
| `Ctrl+N` | Activar o silenciar notificaciones de escritorio |
| `?` / `Ctrl+Q` | Ayuda / Salir |

### Opciones desde la terminal

```bash
termi-chat --demo       # Vista previa interactiva multi-cuenta
termi-chat --logout     # Cierra todas las sesiones guardadas
termi-chat --logout-wa  # Cierra solo WhatsApp
termi-chat --logout-tg  # Cierra solo Telegram
```

## Cómo funciona

![Arquitectura de Termi-Chat](docs/diagramas/arquitectura.svg)

`termi-chat` (Rust + `ratatui`) lanza en segundo plano `termi-chat-bridge` (Go) y se comunica con él por líneas JSON. El puente mantiene las conexiones de WhatsApp (`whatsmeow`) y Telegram (`gotd/td`), guarda el historial en SQLite y descarga los adjuntos cuando hace falta.

Para multimedia, `mpv` reproduce notas de voz por socket IPC Unix y videos en terminal (`--vo=kitty`), mientras `ffmpeg` y `ffprobe` generan miniaturas, leen duraciones y graban notas de voz en Opus.

- **Sesiones, historial y archivos descargados**: `~/.local/share/termi-chat/`
- **Configuración**: `~/.config/termi-chat/config.json`

## Estructura del código

```text
src/
  main.rs          arranque, opciones CLI, bucle principal y visores HD
  app.rs           estado de chats, cuentas WA/TG, anti-lectura fantasma y atajos
  ui.rs            paneles, burbujas, audioburbujas, 5 temas y modales
  tipos.rs         modelos de datos, paletas truecolor y formato de fechas
  puente.rs        cliente JSON-lines hacia termi-chat-bridge
  medios.rs        miniaturas con ffmpeg, visor Kitty Graphics y video con mpv
  audio.rs         reproductor mpv (IPC Unix) y grabador de voz Opus
  portapapeles.rs  copiado de texto, imágenes, archivos y lotes
  estado.rs        preferencias y notificaciones de escritorio
bridge/
  main.go          puente Go, SQLite local, WhatsApp (whatsmeow) y enrutado
  telegram.go      cliente Telegram MTProto (gotd/td)
docs/              diagrama de arquitectura y capturas
install.sh         compila e instala ambos binarios en ~/.local/bin
```

## Licencia

[GNU AGPL v3](LICENSE). Puedes usarlo, modificarlo y compartirlo libremente; si distribuyes una versión modificada o la ofreces como servicio en red, debes publicar también tus cambios bajo la misma licencia.
