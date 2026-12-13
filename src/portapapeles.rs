use crate::tipos::{cmd, Msg};
use std::{
    io::Write,
    path::Path,
    process::Stdio,
    sync::mpsc::Sender,
    thread,
};

pub fn copiar_texto_async(texto: String, tx: Sender<Msg>) {
    thread::spawn(move || {
        match copiar_texto_sync(&texto) {
            Ok(()) => {
                let _ = tx.send(Msg::Toast(
                    "✓ Texto copiado al portapapeles".into(),
                ));
            }
            Err(e) => {
                let _ = tx.send(Msg::ErrorInfo(e));
            }
        }
    });
}

pub fn copiar_ruta_async(ruta: String, tx: Sender<Msg>) {
    thread::spawn(move || {
        match copiar_texto_sync(&ruta) {
            Ok(()) => {
                let _ = tx.send(Msg::Toast(format!("✓ Ruta copiada: {ruta}")));
            }
            Err(e) => {
                let _ = tx.send(Msg::ErrorInfo(e));
            }
        }
    });
}

/// Copia inteligente de medios (imagen, sticker, video, nota de voz, documento)
/// escribiendo en macOS los tipos nativos de NSPasteboard para pegar directo
/// tanto en Claude Code como en Antigravity (PNG + FileURL + ruta POSIX).
pub fn copiar_media_async(ruta: String, tipo: String, tx: Sender<Msg>) {
    thread::spawn(move || {
        let res = copiar_media_sync(&ruta, &tipo);
        match res {
            Ok(msg) => {
                let _ = tx.send(Msg::Toast(msg));
            }
            Err(e) => {
                let _ = tx.send(Msg::ErrorInfo(e));
            }
        }
    });
}

fn copiar_texto_sync(texto: &str) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    let mut child = cmd("pbcopy")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| "No se encontró 'pbcopy'".to_string())?;

    #[cfg(not(target_os = "macos"))]
    let mut child = cmd("wl-copy")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .or_else(|_| {
            cmd("xclip")
                .args(["-selection", "clipboard"])
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
        })
        .map_err(|_| "No se encontró wl-copy ni xclip".to_string())?;

    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(texto.as_bytes())
            .map_err(|e| format!("Error copiando: {e}"))?;
    }
    let st = child
        .wait()
        .map_err(|e| format!("Error esperando portapapeles: {e}"))?;
    if st.success() {
        Ok(())
    } else {
        Err("No se pudo copiar al portapapeles".into())
    }
}

fn copiar_media_sync(ruta: &str, tipo: &str) -> Result<String, String> {
    let abs = std::fs::canonicalize(ruta)
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_else(|_| ruta.to_string());

    if !Path::new(&abs).exists() {
        return Err("El archivo aún no existe en disco".into());
    }

    let es_imagen = matches!(tipo, "image" | "sticker");

    #[cfg(target_os = "macos")]
    {
        let mut png_path = String::new();
        if es_imagen {
            let lower = abs.to_lowercase();
            if lower.ends_with(".png") {
                png_path = abs.clone();
            } else {
                let tmp_png = std::env::temp_dir().join("termi-chat-clipboard.png");
                let ok = cmd("ffmpeg")
                    .args([
                        "-y",
                        "-v",
                        "error",
                        "-i",
                        &abs,
                        "-frames:v",
                        "1",
                        &tmp_png.to_string_lossy(),
                    ])
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status()
                    .map(|s| s.success())
                    .unwrap_or(false);
                if ok && tmp_png.exists() {
                    png_path = tmp_png.to_string_lossy().to_string();
                }
            }
        }

        let jxa = r#"
ObjC.import("AppKit");
ObjC.import("Foundation");
const env = $.NSProcessInfo.processInfo.environment;
const filePath = ObjC.unwrap(env.objectForKey("TC_CLIP_PATH"));
const pngPath = ObjC.unwrap(env.objectForKey("TC_CLIP_PNG")) || "";
const pb = $.NSPasteboard.generalPasteboard;
pb.clearContents;
const item = $.NSPasteboardItem.alloc.init;
const url = $.NSURL.fileURLWithPath($(filePath));
item.setStringForType(url.absoluteString, $.NSPasteboardTypeFileURL);
item.setStringForType($(filePath), $.NSPasteboardTypeString);
if (pngPath.length > 0) {
  const data = $.NSData.dataWithContentsOfFile($(pngPath));
  if (data && data.length > 0) {
    item.setDataForType(data, $.NSPasteboardTypePNG);
  }
}
const ok = pb.writeObjects($.NSArray.arrayWithObject(item));
if (!ok) { $.exit(1); }
"#;
        let st = cmd("osascript")
            .args(["-l", "JavaScript", "-e", jxa])
            .env("TC_CLIP_PATH", &abs)
            .env("TC_CLIP_PNG", &png_path)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map_err(|_| "No se pudo ejecutar osascript".to_string())?;

        if st.success() {
            let etiqueta = match tipo {
                "image" => "Imagen copiada",
                "sticker" => "Sticker copiado",
                "audio" => "Nota de voz copiada",
                "video" => "Video copiado",
                _ => "Documento copiado",
            };
            return Ok(format!("✓ {etiqueta}"));
        }
        // Fallback: al menos copiar la ruta
        copiar_texto_sync(&abs)?;
        Ok(format!("✓ Ruta copiada: {abs}"))
    }

    #[cfg(not(target_os = "macos"))]
    {
        let _ = es_imagen;
        copiar_texto_sync(&abs)?;
        Ok(format!("✓ Ruta copiada: {abs}"))
    }
}

/// Copia un lote de varios mensajes y/o archivos compilados en orden cronológico.
/// En macOS escribe todos los archivos (FileURL) + el resumen compilado en NSPasteboard.
pub fn copiar_lote_async(
    texto_compilado: String,
    rutas_archivos: Vec<String>,
    total_msgs: usize,
    tx: Sender<Msg>,
) {
    thread::spawn(move || {
        let res = copiar_lote_sync(&texto_compilado, &rutas_archivos, total_msgs);
        match res {
            Ok(msg) => {
                let _ = tx.send(Msg::Toast(msg));
            }
            Err(e) => {
                let _ = tx.send(Msg::ErrorInfo(e));
            }
        }
    });
}

fn copiar_lote_sync(
    texto_compilado: &str,
    rutas_archivos: &[String],
    total_msgs: usize,
) -> Result<String, String> {
    if rutas_archivos.is_empty() {
        copiar_texto_sync(texto_compilado)?;
        return Ok(format!("✓ {total_msgs} mensajes copiados"));
    }

    #[cfg(target_os = "macos")]
    {
        let rutas_abs: Vec<String> = rutas_archivos
            .iter()
            .filter_map(|r| {
                let abs = std::fs::canonicalize(r)
                    .map(|p| p.to_string_lossy().to_string())
                    .unwrap_or_else(|_| r.clone());
                if Path::new(&abs).exists() {
                    Some(abs)
                } else {
                    None
                }
            })
            .collect();

        if rutas_abs.is_empty() {
            copiar_texto_sync(texto_compilado)?;
            return Ok(format!("✓ {total_msgs} mensajes copiados"));
        }

        let lista_json = serde_json::to_string(&rutas_abs).unwrap_or_else(|_| "[]".into());
        let jxa = r#"
ObjC.import("AppKit");
ObjC.import("Foundation");
const env = $.NSProcessInfo.processInfo.environment;
const pathsJson = ObjC.unwrap(env.objectForKey("TC_CLIP_PATHS")) || "[]";
const textStr = ObjC.unwrap(env.objectForKey("TC_CLIP_TEXT")) || "";
const paths = JSON.parse(pathsJson);
const pb = $.NSPasteboard.generalPasteboard;
pb.clearContents;
const items = $.NSMutableArray.alloc.init;
for (let i = 0; i < paths.length; i++) {
  const item = $.NSPasteboardItem.alloc.init;
  const url = $.NSURL.fileURLWithPath($(paths[i]));
  item.setStringForType(url.absoluteString, $.NSPasteboardTypeFileURL);
  if (i === 0 && textStr.length > 0) {
    item.setStringForType($(textStr), $.NSPasteboardTypeString);
  }
  items.addObject(item);
}
const ok = pb.writeObjects(items);
if (!ok) { $.exit(1); }
"#;

        let st = cmd("osascript")
            .args(["-l", "JavaScript", "-e", jxa])
            .env("TC_CLIP_PATHS", &lista_json)
            .env("TC_CLIP_TEXT", texto_compilado)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map_err(|_| "No se pudo ejecutar osascript".to_string())?;

        if st.success() {
            return Ok(format!(
                "✓ {} mensajes ({} archivos) copiados",
                total_msgs,
                rutas_abs.len()
            ));
        }
        copiar_texto_sync(texto_compilado)?;
        Ok(format!("✓ {total_msgs} mensajes copiados"))
    }

    #[cfg(not(target_os = "macos"))]
    {
        copiar_texto_sync(texto_compilado)?;
        Ok(format!("✓ {total_msgs} mensajes copiados"))
    }
}
