#!/usr/bin/env sh
# Compila e instala termi-chat y termi-chat-bridge en ~/.local/bin (macOS y Linux)
set -eu

DEST_DIR="${TERMI_CHAT_BIN_DIR:-$HOME/.local/bin}"
BIN_APP="$DEST_DIR/termi-chat"
BIN_BRIDGE="$DEST_DIR/termi-chat-bridge"

comprobar() {
  if ! command -v "$1" >/dev/null 2>&1; then
    printf '  ! Falta %s%s\n' "$1" "${2:+ ($2)}"
    return 1
  fi
  return 0
}

printf 'Comprobando dependencias...\n'
faltan=0
comprobar cargo "instala Rust desde https://rustup.rs" || faltan=1
comprobar go "instala Go 1.24+ desde https://go.dev/dl" || faltan=1
comprobar mpv "opcional, necesario para notas de voz y video en terminal" || true
comprobar ffmpeg "opcional, necesario para miniaturas y grabar notas de voz" || true

if [ "$faltan" -ne 0 ]; then
  printf '\nInstala las dependencias obligatorias y vuelve a ejecutar este script.\n' >&2
  exit 1
fi

printf '\nCompilando puente Go (WhatsApp + Telegram)...\n'
(cd bridge && CGO_ENABLED=1 go build -o ../termi-chat-bridge .)

printf '\nCompilando termi-chat (release)...\n'
cargo build --release

mkdir -p "$DEST_DIR"
# Eliminar antes de copiar evita SIGKILL por caché de firma en Apple Silicon
rm -f "$BIN_APP" "$BIN_BRIDGE"
cp target/release/termi-chat "$BIN_APP"
cp termi-chat-bridge "$BIN_BRIDGE"
chmod +x "$BIN_APP" "$BIN_BRIDGE"

printf '\n✔ Instalado en:\n  %s\n  %s\n' "$BIN_APP" "$BIN_BRIDGE"

case ":$PATH:" in
  *":$DEST_DIR:"*) ;;
  *)
    printf '\nAñade %s a tu PATH para ejecutar `termi-chat` desde cualquier carpeta:\n' "$DEST_DIR"
    printf '  export PATH="%s:$PATH"\n' "$DEST_DIR"
    ;;
esac
