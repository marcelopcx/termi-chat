use crate::tipos::{cmd, ImagenRgb, Msg};
use ratatui::{
    crossterm::{
        event::{self, Event, KeyCode, KeyEventKind},
        terminal,
    },
    style::{Color, Style},
    text::{Line, Span},
};
use std::{
    fs,
    io::{self, Write},
    process::Stdio,
    sync::mpsc::Sender,
    thread,
    time::Duration,
};

/// Decodifica una imagen, sticker .webp o primer fotograma de video a RGB24 usando ffmpeg.
pub fn decodificar_imagen_async(
    clave: String,
    ruta: String,
    max_w: usize,
    max_h_px: usize,
    tx: Sender<Msg>,
) {
    thread::spawn(move || {
        if let Some(img) = decodificar_rgb(&ruta, max_w, max_h_px) {
            let _ = tx.send(Msg::ImagenLista { clave, imagen: img });
        }
    });
}

fn decodificar_rgb(ruta: &str, max_w: usize, max_h_px: usize) -> Option<ImagenRgb> {
    let max_w = max_w.max(4);
    let max_h_px = (max_h_px.max(4) / 2) * 2;

    // Obtener dimensiones reales con ffprobe para mantener relación de aspecto exacta
    let mut src_w = 0usize;
    let mut src_h = 0usize;
    if let Ok(out) = cmd("ffprobe")
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=width,height",
            "-of",
            "csv=s=x:p=0",
            ruta,
        ])
        .stderr(Stdio::null())
        .output()
    {
        if out.status.success() {
            let s = String::from_utf8_lossy(&out.stdout);
            if let Some((a, b)) = s.trim().split_once('x') {
                src_w = a.trim().parse().unwrap_or(0);
                src_h = b.trim().parse().unwrap_or(0);
            }
        }
    }

    let (out_w, out_h) = if src_w > 0 && src_h > 0 {
        let sw = max_w as f64 / src_w as f64;
        let sh = max_h_px as f64 / src_h as f64;
        let sc = sw.min(sh);
        let w = ((src_w as f64 * sc).round() as usize).clamp(4, max_w);
        let mut h = ((src_h as f64 * sc).round() as usize).clamp(4, max_h_px);
        if h % 2 != 0 {
            h = (h + 1).min(max_h_px);
        }
        (w, h)
    } else {
        (max_w, max_h_px)
    };

    let vf = format!("scale={out_w}:{out_h}:flags=lanczos");
    let out = cmd("ffmpeg")
        .args([
            "-v", "error", "-i", ruta, "-frames:v", "1", "-vf", &vf, "-f", "rawvideo",
            "-pix_fmt", "rgb24", "-",
        ])
        .stderr(Stdio::null())
        .output()
        .ok()?;

    let esperado = out_w * out_h * 3;
    if !out.status.success() || out.stdout.len() < esperado {
        return None;
    }

    Some(ImagenRgb {
        ancho: out_w,
        alto: out_h,
        rgb: out.stdout[..esperado].to_vec(),
    })
}

/// Convierte una `ImagenRgb` en líneas `ratatui` usando half-blocks `▀` Truecolor 24-bit.
pub fn imagen_a_lineas(img: &ImagenRgb) -> Vec<Line<'static>> {
    let filas = img.alto / 2;
    let mut lineas = Vec::with_capacity(filas);
    for r in 0..filas {
        let y_sup = r * 2;
        let y_inf = y_sup + 1;
        let mut spans = Vec::with_capacity(img.ancho);
        for x in 0..img.ancho {
            let i1 = (y_sup * img.ancho + x) * 3;
            let i2 = (y_inf * img.ancho + x) * 3;
            let fg = Color::Rgb(img.rgb[i1], img.rgb[i1 + 1], img.rgb[i1 + 2]);
            let bg = Color::Rgb(img.rgb[i2], img.rgb[i2 + 1], img.rgb[i2 + 2]);
            spans.push(Span::styled("▀", Style::default().fg(fg).bg(bg)));
        }
        lineas.push(Line::from(spans));
    }
    lineas
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccionVisorHd {
    Cerrar,
    AbrirSistema,
    Copiar,
}

fn base64_encode(data: &[u8]) -> String {
    const TAB: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    let mut i = 0;
    while i < data.len() {
        let b0 = data[i] as u32;
        let b1 = if i + 1 < data.len() {
            data[i + 1] as u32
        } else {
            0
        };
        let b2 = if i + 2 < data.len() {
            data[i + 2] as u32
        } else {
            0
        };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TAB[((n >> 18) & 63) as usize] as char);
        out.push(TAB[((n >> 12) & 63) as usize] as char);
        out.push(if i + 1 < data.len() {
            TAB[((n >> 6) & 63) as usize] as char
        } else {
            '='
        });
        out.push(if i + 2 < data.len() {
            TAB[(n & 63) as usize] as char
        } else {
            '='
        });
        i += 3;
    }
    out
}

fn escribir_kitty_esc(stdout: &mut io::Stdout, payload: &str, en_tmux: bool) -> io::Result<()> {
    if en_tmux {
        write!(stdout, "\x1bPtmux;\x1b\x1b_G{payload}\x1b\x1b\\\x1b\\")
    } else {
        write!(stdout, "\x1b_G{payload}\x1b\\")
    }
}

#[derive(Clone, Debug)]
pub struct MetaVisor {
    pub ruta: String,
    pub titulo: String,
    pub tipo: String,
    pub remitente: String,
    pub hora: String,
    pub caption: String,
}

fn sondear_meta_archivo(ruta: &str) -> (usize, usize, Option<f64>, String) {
    let mut w = 0usize;
    let mut h = 0usize;
    let mut dur: Option<f64> = None;

    if let Ok(out) = cmd("ffprobe")
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=width,height:format=duration",
            "-of",
            "default=noprint_wrappers=1",
            ruta,
        ])
        .stderr(Stdio::null())
        .output()
    {
        if out.status.success() {
            for linea in String::from_utf8_lossy(&out.stdout).lines() {
                if let Some((k, v)) = linea.split_once('=') {
                    match k.trim() {
                        "width" => w = v.trim().parse().unwrap_or(0),
                        "height" => h = v.trim().parse().unwrap_or(0),
                        "duration" => {
                            if let Ok(d) = v.trim().parse::<f64>() {
                                if d > 0.0 && d.is_finite() {
                                    dur = Some(d);
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
    }

    let tam = fs::metadata(ruta)
        .map(|m| formato_tamano(m.len()))
        .unwrap_or_default();

    (w, h, dur, tam)
}

fn formato_tamano(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{:.0} KB", bytes as f64 / 1024.0)
    } else if bytes > 0 {
        format!("{bytes} B")
    } else {
        String::new()
    }
}

fn construir_cabecera_visor(meta: &MetaVisor, w: usize, h: usize, dur: Option<f64>, tam: &str) -> String {
    let mut partes = vec![format!(" ◈ TERMI-CHAT · {}", meta.titulo)];
    if !meta.remitente.is_empty() {
        if !meta.hora.is_empty() {
            partes.push(format!("{} ({})", meta.remitente, meta.hora));
        } else {
            partes.push(meta.remitente.clone());
        }
    }
    if w > 0 && h > 0 {
        partes.push(format!("{w}×{h}"));
    }
    if let Some(d) = dur {
        if matches!(meta.tipo.as_str(), "video" | "ptv") {
            partes.push(crate::tipos::formato_mmss(d));
        }
    }
    if !tam.is_empty() {
        partes.push(tam.to_string());
    }
    partes.join("  ·  ")
}

/// Muestra una imagen o sticker en resolución nativa HD directo en la terminal
/// usando Kitty Graphics Protocol (compatible con Ghostty, Kitty, WezTerm y tmux passthrough).
pub fn mostrar_imagen_hd_terminal(meta: &MetaVisor) -> AccionVisorHd {
    let ruta = meta.ruta.as_str();
    let (src_w, src_h, dur, tam) = sondear_meta_archivo(ruta);

    // 2) Preparar PNG limpio (convierte webp/jpg/gif y acota a max 1600px para envío instantáneo)
    let tmp_png = std::env::temp_dir().join("termi-chat-hd-view.png");
    let vf = "scale='min(1600,iw)':'min(1600,ih)':force_original_aspect_ratio=decrease";
    let ok_png = cmd("ffmpeg")
        .args([
            "-y",
            "-v",
            "error",
            "-i",
            ruta,
            "-frames:v",
            "1",
            "-vf",
            vf,
            &tmp_png.to_string_lossy(),
        ])
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false);

    let png_bytes = if ok_png {
        fs::read(&tmp_png).ok()
    } else if ruta.to_lowercase().ends_with(".png") {
        fs::read(ruta).ok()
    } else {
        None
    };
    let _ = fs::remove_file(&tmp_png);

    let Some(bytes) = png_bytes else {
        return AccionVisorHd::AbrirSistema;
    };

    let (term_cols, term_rows) = terminal::size().unwrap_or((100, 32));
    let tiene_caption = !meta.caption.trim().is_empty();
    let top_chrome: usize = if tiene_caption { 2 } else { 1 };
    let avail_cols = term_cols.saturating_sub(4).max(10) as usize;
    let avail_rows = (term_rows as usize).saturating_sub(top_chrome + 2).max(6);

    // Relación de aspecto compensando proporción ~1:2 de celda monospace
    let (img_cols, img_rows) = if src_w > 0 && src_h > 0 {
        let aspect = src_w as f64 / src_h as f64;
        let c_by_h = (avail_rows as f64 * 2.0 * aspect).round() as usize;
        if c_by_h <= avail_cols {
            (c_by_h.max(4), avail_rows)
        } else {
            let r_by_w = (avail_cols as f64 / (2.0 * aspect)).round() as usize;
            (avail_cols, r_by_w.clamp(3, avail_rows))
        }
    } else {
        (avail_cols, avail_rows)
    };

    let start_col = ((term_cols as usize).saturating_sub(img_cols) / 2) + 1;
    let start_row = top_chrome + 1 + ((avail_rows.saturating_sub(img_rows)) / 2);

    let en_tmux = std::env::var("TMUX").is_ok();
    let mut stdout = io::stdout();

    let _ = write!(
        stdout,
        "\x1b[?25l\x1b[48;2;11;20;26m\x1b[38;2;233;237;239m\x1b[2J\x1b[1;1H"
    );

    let header = construir_cabecera_visor(meta, src_w, src_h, dur, &tam);
    let h_trunc: String = header.chars().take(term_cols as usize).collect();
    let h_pad = (term_cols as usize).saturating_sub(h_trunc.chars().count());
    let _ = write!(
        stdout,
        "\x1b[48;2;32;44;51m\x1b[1m{h_trunc}{}\x1b[0m",
        " ".repeat(h_pad)
    );

    if tiene_caption {
        let cap = format!("  {}", meta.caption.replace('\n', " "));
        let c_trunc: String = cap.chars().take(term_cols as usize).collect();
        let c_pad = (term_cols as usize).saturating_sub(c_trunc.chars().count());
        let _ = write!(
            stdout,
            "\x1b[2;1H\x1b[48;2;24;34;41m\x1b[38;2;205;214;220m{c_trunc}{}\x1b[0m",
            " ".repeat(c_pad)
        );
    }

    let footer = " [c] Copiar  ·  [o] Abrir en sistema  ·  [Esc / Enter / cualquier tecla] Volver al chat";
    let f_trunc: String = footer.chars().take(term_cols as usize).collect();
    let f_pad = (term_cols as usize).saturating_sub(f_trunc.chars().count());
    let _ = write!(
        stdout,
        "\x1b[{term_rows};1H\x1b[48;2;17;27;33m\x1b[38;2;134;150;160m{f_trunc}{}\x1b[0m",
        " ".repeat(f_pad)
    );

    // Posicionar cursor en la esquina superior izquierda centrada y transmitir imagen Kitty HD
    let _ = write!(stdout, "\x1b[{start_row};{start_col}H");
    let b64 = base64_encode(&bytes);
    let chunk_size = 4096;
    let total_chunks = b64.len().div_ceil(chunk_size);
    for (idx, chunk) in b64.as_bytes().chunks(chunk_size).enumerate() {
        let s = std::str::from_utf8(chunk).unwrap_or("");
        let more = if idx + 1 < total_chunks { 1 } else { 0 };
        let payload = if idx == 0 {
            format!("a=T,f=100,t=d,c={img_cols},r={img_rows},q=2,m={more};{s}")
        } else {
            format!("m={more};{s}")
        };
        let _ = escribir_kitty_esc(&mut stdout, &payload, en_tmux);
    }
    let _ = stdout.flush();

    // Esperar tecla del usuario
    let accion = loop {
        if event::poll(Duration::from_millis(50)).unwrap_or(false) {
            if let Ok(ev) = event::read() {
                match ev {
                    Event::Key(k) if k.kind == KeyEventKind::Press => match k.code {
                        KeyCode::Char('o') | KeyCode::Char('O') => break AccionVisorHd::AbrirSistema,
                        KeyCode::Char('c') | KeyCode::Char('C') => break AccionVisorHd::Copiar,
                        _ => break AccionVisorHd::Cerrar,
                    },
                    Event::Mouse(m)
                        if matches!(
                            m.kind,
                            ratatui::crossterm::event::MouseEventKind::Down(_)
                        ) =>
                    {
                        break AccionVisorHd::Cerrar;
                    }
                    _ => {}
                }
            }
        }
    };

    // Borrar imagen gráfica de Kitty/Ghostty limpiamente antes de volver a ratatui
    let _ = escribir_kitty_esc(&mut stdout, "a=d,d=A,q=2", en_tmux);
    let _ = write!(stdout, "\x1b[0m\x1b[2J\x1b[H");
    let _ = stdout.flush();

    accion
}

/// Reproduce un video o videonota directo dentro de la terminal en resolución real HD
/// con la misma cabecera informativa que el visor de imágenes (resolución, duración, tamaño,
/// remitente, hora y caption) y controles `[c] Copiar` / `[o] Abrir en sistema`.
pub fn reproducir_video_en_terminal(meta: &MetaVisor) -> AccionVisorHd {
    let ruta = meta.ruta.as_str();
    let (src_w, src_h, dur, tam) = sondear_meta_archivo(ruta);
    let (term_cols, term_rows) = terminal::size().unwrap_or((100, 32));
    let tiene_caption = !meta.caption.trim().is_empty();
    let top_row: u16 = if tiene_caption { 3 } else { 2 };
    let en_tmux = std::env::var("TMUX").is_ok();
    let mut stdout = io::stdout();

    let _ = write!(
        stdout,
        "\x1b[?25l\x1b[48;2;11;20;26m\x1b[38;2;233;237;239m\x1b[2J\x1b[1;1H"
    );
    let header = construir_cabecera_visor(meta, src_w, src_h, dur, &tam);
    let h_trunc: String = header.chars().take(term_cols as usize).collect();
    let h_pad = (term_cols as usize).saturating_sub(h_trunc.chars().count());
    let _ = write!(
        stdout,
        "\x1b[48;2;32;44;51m\x1b[1m{h_trunc}{}\x1b[0m",
        " ".repeat(h_pad)
    );

    if tiene_caption {
        let cap = format!("  {}", meta.caption.replace('\n', " "));
        let c_trunc: String = cap.chars().take(term_cols as usize).collect();
        let c_pad = (term_cols as usize).saturating_sub(c_trunc.chars().count());
        let _ = write!(
            stdout,
            "\x1b[2;1H\x1b[48;2;24;34;41m\x1b[38;2;205;214;220m{c_trunc}{}\x1b[0m",
            " ".repeat(c_pad)
        );
    }

    let footer = " [Espacio] Pausa  ·  [←/→] ±5s  ·  [c] Copiar  ·  [o] Abrir en sistema  ·  [q / Esc] Volver";
    let f_trunc: String = footer.chars().take(term_cols as usize).collect();
    let f_pad = (term_cols as usize).saturating_sub(f_trunc.chars().count());
    let _ = write!(
        stdout,
        "\x1b[{term_rows};1H\x1b[48;2;17;27;33m\x1b[38;2;134;150;160m{f_trunc}{}\x1b[0m",
        " ".repeat(f_pad)
    );
    let _ = write!(stdout, "\x1b[{top_row};1H");
    let _ = stdout.flush();

    // Input conf temporal: Esc/q cierra, c sale con código 10 (Copiar), o sale con código 11 (Abrir en sistema)
    let input_conf =
        std::env::temp_dir().join(format!("termi-chat-mpv-{}.conf", std::process::id()));
    let _ = fs::write(
        &input_conf,
        "ESC quit 0\nq quit 0\nc quit 10\nC quit 10\no quit 11\nO quit 11\nSPACE cycle pause\n",
    );

    // Calcular rectángulo exacto centrado manteniendo proporción (idéntico al visor de fotos)
    let top_chrome = (top_row as usize).saturating_sub(1);
    let avail_cols = term_cols.saturating_sub(4).max(16) as usize;
    let avail_rows = (term_rows as usize).saturating_sub(top_chrome + 3).max(6);

    let (vid_cols, vid_rows) = if src_w > 0 && src_h > 0 {
        let aspect = src_w as f64 / src_h as f64;
        let c_by_h = (avail_rows as f64 * 2.0 * aspect).round() as usize;
        if c_by_h <= avail_cols {
            (c_by_h.max(8), avail_rows)
        } else {
            let r_by_w = (avail_cols as f64 / (2.0 * aspect)).round() as usize;
            (avail_cols, r_by_w.clamp(4, avail_rows))
        }
    } else {
        (avail_cols, avail_rows)
    };

    let vid_left = ((term_cols as usize).saturating_sub(vid_cols) / 2) + 1;
    let vid_top = top_chrome + 2 + ((avail_rows.saturating_sub(vid_rows)) / 2);

    let mut c = cmd("mpv");
    c.stdin(Stdio::inherit())
        .stdout(Stdio::inherit())
        .stderr(Stdio::null())
        .args([
            "--no-config",
            "--vo=kitty",
            "--vo-kitty-auto-multiplexer-passthrough=yes",
            "--vo-kitty-alt-screen=no",
            "--vo-kitty-config-clear=no",
            "--vo-kitty-use-shm=yes",
            &format!("--vo-kitty-top={vid_top}"),
            &format!("--vo-kitty-left={vid_left}"),
            &format!("--vo-kitty-rows={vid_rows}"),
            &format!("--vo-kitty-cols={vid_cols}"),
            &format!("--input-conf={}", input_conf.display()),
            "--really-quiet",
            "--keep-open=no",
            ruta,
        ]);

    let exit_code = match c.status() {
        Ok(st) if st.success() || matches!(st.code(), Some(10) | Some(11)) => st.code(),
        _ => {
            // Fallback Truecolor en terminal si Kitty graphics no estuviera disponible
            cmd("mpv")
                .stdin(Stdio::inherit())
                .stdout(Stdio::inherit())
                .stderr(Stdio::null())
                .args([
                    "--no-config",
                    "--vo=tct",
                    &format!("--input-conf={}", input_conf.display()),
                    "--really-quiet",
                    "--keep-open=no",
                    ruta,
                ])
                .status()
                .ok()
                .and_then(|s| s.code())
        }
    };

    let _ = fs::remove_file(&input_conf);
    let _ = escribir_kitty_esc(&mut stdout, "a=d,d=A,q=2", en_tmux);
    let _ = write!(stdout, "\x1b[0m\x1b[2J\x1b[H");
    let _ = stdout.flush();

    match exit_code {
        Some(10) => AccionVisorHd::Copiar,
        Some(11) => AccionVisorHd::AbrirSistema,
        _ => AccionVisorHd::Cerrar,
    }
}
