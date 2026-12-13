use ratatui::prelude::Color;
use serde_json::Value;
use std::{
    path::PathBuf,
    process::{Command, Stdio},
    time::{SystemTime, UNIX_EPOCH},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tema {
    WhatsAppDark,
    CatppuccinMocha,
    TokyoNight,
    GruvboxDark,
    Nord,
}

impl Tema {
    pub const TODOS: [Self; 5] = [
        Self::WhatsAppDark,
        Self::CatppuccinMocha,
        Self::TokyoNight,
        Self::GruvboxDark,
        Self::Nord,
    ];

    pub fn siguiente(self) -> Self {
        let idx = Self::TODOS.iter().position(|&t| t == self).unwrap_or(0);
        Self::TODOS[(idx + 1) % Self::TODOS.len()]
    }

    pub fn codigo(self) -> &'static str {
        match self {
            Self::WhatsAppDark => "whatsapp-dark",
            Self::CatppuccinMocha => "catppuccin-mocha",
            Self::TokyoNight => "tokyo-night",
            Self::GruvboxDark => "gruvbox-dark",
            Self::Nord => "nord",
        }
    }

    pub fn desde_codigo(s: &str) -> Self {
        match s {
            "catppuccin-mocha" => Self::CatppuccinMocha,
            "tokyo-night" => Self::TokyoNight,
            "gruvbox-dark" => Self::GruvboxDark,
            "nord" => Self::Nord,
            _ => Self::WhatsAppDark,
        }
    }

    pub fn nombre(self) -> &'static str {
        match self {
            Self::WhatsAppDark => "WhatsApp Dark",
            Self::CatppuccinMocha => "Catppuccin",
            Self::TokyoNight => "Tokyo Night",
            Self::GruvboxDark => "Gruvbox",
            Self::Nord => "Nord",
        }
    }

    pub fn paleta(self) -> Paleta {
        match self {
            Self::WhatsAppDark => Paleta {
                canvas: Color::Rgb(11, 20, 26),
                sidebar: Color::Rgb(17, 27, 33),
                panel: Color::Rgb(32, 44, 51),
                borde: Color::Rgb(42, 57, 66),
                borde_activo: Color::Rgb(0, 168, 132),
                burbuja_env: Color::Rgb(0, 92, 75),
                burbuja_rec: Color::Rgb(32, 44, 51),
                burbuja_sel: Color::Rgb(42, 57, 66),
                cita_env: Color::Rgb(2, 74, 61),
                cita_rec: Color::Rgb(24, 34, 41),
                texto: Color::Rgb(233, 237, 239),
                tenue: Color::Rgb(134, 150, 160),
                acento: Color::Rgb(0, 168, 132),
                acento_oscuro: Color::Rgb(17, 27, 33),
                check_leido: Color::Rgb(83, 189, 235),
                check_enviado: Color::Rgb(141, 186, 176),
                pildora: Color::Rgb(24, 34, 41),
                peligro: Color::Rgb(241, 92, 109),
                aviso: Color::Rgb(255, 203, 107),
            },
            Self::CatppuccinMocha => Paleta {
                canvas: Color::Rgb(30, 30, 46),
                sidebar: Color::Rgb(24, 24, 37),
                panel: Color::Rgb(39, 40, 58),
                borde: Color::Rgb(88, 91, 112),
                borde_activo: Color::Rgb(203, 166, 247),
                burbuja_env: Color::Rgb(38, 70, 83),
                burbuja_rec: Color::Rgb(49, 50, 68),
                burbuja_sel: Color::Rgb(69, 71, 90),
                cita_env: Color::Rgb(30, 54, 66),
                cita_rec: Color::Rgb(36, 37, 53),
                texto: Color::Rgb(205, 214, 244),
                tenue: Color::Rgb(147, 153, 178),
                acento: Color::Rgb(203, 166, 247),
                acento_oscuro: Color::Rgb(24, 24, 37),
                check_leido: Color::Rgb(137, 180, 250),
                check_enviado: Color::Rgb(166, 173, 200),
                pildora: Color::Rgb(49, 50, 68),
                peligro: Color::Rgb(243, 139, 168),
                aviso: Color::Rgb(249, 226, 175),
            },
            Self::TokyoNight => Paleta {
                canvas: Color::Rgb(26, 27, 38),
                sidebar: Color::Rgb(22, 22, 30),
                panel: Color::Rgb(36, 40, 59),
                borde: Color::Rgb(65, 72, 104),
                borde_activo: Color::Rgb(122, 162, 247),
                burbuja_env: Color::Rgb(31, 68, 78),
                burbuja_rec: Color::Rgb(36, 40, 59),
                burbuja_sel: Color::Rgb(51, 59, 91),
                cita_env: Color::Rgb(24, 52, 61),
                cita_rec: Color::Rgb(29, 32, 47),
                texto: Color::Rgb(192, 202, 245),
                tenue: Color::Rgb(120, 128, 168),
                acento: Color::Rgb(115, 218, 202),
                acento_oscuro: Color::Rgb(22, 22, 30),
                check_leido: Color::Rgb(125, 207, 255),
                check_enviado: Color::Rgb(154, 165, 206),
                pildora: Color::Rgb(36, 40, 59),
                peligro: Color::Rgb(247, 118, 142),
                aviso: Color::Rgb(224, 175, 104),
            },
            Self::GruvboxDark => Paleta {
                canvas: Color::Rgb(29, 32, 33),
                sidebar: Color::Rgb(40, 40, 40),
                panel: Color::Rgb(50, 48, 47),
                borde: Color::Rgb(80, 73, 69),
                borde_activo: Color::Rgb(184, 187, 38),
                burbuja_env: Color::Rgb(54, 74, 46),
                burbuja_rec: Color::Rgb(60, 56, 54),
                burbuja_sel: Color::Rgb(80, 73, 69),
                cita_env: Color::Rgb(42, 58, 36),
                cita_rec: Color::Rgb(46, 43, 41),
                texto: Color::Rgb(235, 219, 178),
                tenue: Color::Rgb(168, 153, 132),
                acento: Color::Rgb(142, 192, 124),
                acento_oscuro: Color::Rgb(29, 32, 33),
                check_leido: Color::Rgb(131, 165, 152),
                check_enviado: Color::Rgb(189, 174, 147),
                pildora: Color::Rgb(50, 48, 47),
                peligro: Color::Rgb(251, 73, 52),
                aviso: Color::Rgb(250, 189, 47),
            },
            Self::Nord => Paleta {
                canvas: Color::Rgb(46, 52, 64),
                sidebar: Color::Rgb(38, 44, 54),
                panel: Color::Rgb(59, 66, 82),
                borde: Color::Rgb(76, 86, 106),
                borde_activo: Color::Rgb(136, 192, 208),
                burbuja_env: Color::Rgb(45, 78, 86),
                burbuja_rec: Color::Rgb(59, 66, 82),
                burbuja_sel: Color::Rgb(67, 76, 94),
                cita_env: Color::Rgb(38, 66, 73),
                cita_rec: Color::Rgb(49, 55, 69),
                texto: Color::Rgb(236, 239, 244),
                tenue: Color::Rgb(148, 160, 180),
                acento: Color::Rgb(163, 190, 140),
                acento_oscuro: Color::Rgb(38, 44, 54),
                check_leido: Color::Rgb(136, 192, 208),
                check_enviado: Color::Rgb(180, 192, 208),
                pildora: Color::Rgb(59, 66, 82),
                peligro: Color::Rgb(191, 97, 106),
                aviso: Color::Rgb(235, 203, 139),
            },
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Paleta {
    pub canvas: Color,
    pub sidebar: Color,
    pub panel: Color,
    pub borde: Color,
    pub borde_activo: Color,
    pub burbuja_env: Color,
    pub burbuja_rec: Color,
    pub burbuja_sel: Color,
    pub cita_env: Color,
    pub cita_rec: Color,
    pub texto: Color,
    pub tenue: Color,
    pub acento: Color,
    pub acento_oscuro: Color,
    pub check_leido: Color,
    pub check_enviado: Color,
    pub pildora: Color,
    pub peligro: Color,
    pub aviso: Color,
}

pub fn color_avatar(clave: &str) -> Color {
    const COLORES: [Color; 10] = [
        Color::Rgb(0, 168, 132),
        Color::Rgb(83, 189, 235),
        Color::Rgb(245, 159, 127),
        Color::Rgb(203, 166, 247),
        Color::Rgb(249, 226, 175),
        Color::Rgb(148, 226, 213),
        Color::Rgb(243, 139, 168),
        Color::Rgb(137, 180, 250),
        Color::Rgb(166, 227, 161),
        Color::Rgb(250, 179, 135),
    ];
    let mut h: usize = 5381;
    for b in clave.bytes() {
        h = h.wrapping_mul(33).wrapping_add(b as usize);
    }
    COLORES[h % COLORES.len()]
}

#[derive(Clone, Debug)]
pub struct Chat {
    pub jid: String,
    pub plataforma: String, // "whatsapp" | "telegram"
    pub nombre: String,
    pub es_grupo: bool,
    pub fijado: bool,
    pub silenciado: bool,
    pub archivado: bool,
    pub no_leidos: usize,
    pub ultimo_ts: i64,
    pub ultima_preview: String,
    pub ultimo_saliente: bool,
    pub ultimo_leido: bool,
    pub en_linea: bool,
    pub ultima_vez: i64,
    pub escribiendo: String, // "", "composing", "recording"
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FiltroPlataforma {
    Todos,
    WhatsApp,
    Telegram,
}

impl FiltroPlataforma {
    pub fn siguiente(self) -> Self {
        match self {
            Self::Todos => Self::WhatsApp,
            Self::WhatsApp => Self::Telegram,
            Self::Telegram => Self::Todos,
        }
    }

    pub fn coincide(self, plataforma: &str) -> bool {
        match self {
            Self::Todos => true,
            Self::WhatsApp => plataforma != "telegram",
            Self::Telegram => plataforma == "telegram",
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct EstadoCuenta {
    pub estado: String, // none, connecting, qr, pair_code, need_code, need_password, online, offline
    pub etiqueta: String,
    pub telefono: String,
    pub codigo: String,
}

impl EstadoCuenta {
    pub fn nueva() -> Self {
        Self {
            estado: "none".into(),
            ..Default::default()
        }
    }

    pub fn en_linea(&self) -> bool {
        self.estado == "online"
    }

    pub fn activa(&self) -> bool {
        !matches!(self.estado.as_str(), "" | "none")
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PasoLoginTg {
    Credenciales,
    Codigo,
    Password2FA,
}

#[derive(Clone, Debug)]
pub struct Reaccion {
    pub emoji: String,
    pub cuenta: usize,
    pub mia: bool,
}

#[derive(Clone, Debug)]
pub struct MediaInfo {
    pub tipo: String, // "audio", "image", "sticker", "video", "ptv", "document"
    pub archivo: String,
    pub duracion_seg: u32,
    pub waveform: Vec<u8>,
    pub ruta: String,
    pub descargado: bool,
    pub descargando: bool,
}

#[derive(Clone, Debug)]
pub struct Mensaje {
    pub id: String,
    pub chat_jid: String,
    pub remitente_jid: String,
    pub remitente_nombre: String,
    pub texto: String,
    pub timestamp: i64,
    pub saliente: bool,
    pub leido: bool,
    pub entregado: bool,
    pub editado: bool,
    pub cita_id: String,
    pub cita_remitente: String,
    pub cita_texto: String,
    pub reacciones: Vec<Reaccion>,
    pub media: Option<MediaInfo>,
}

#[derive(Clone, Debug)]
pub struct ImagenRgb {
    pub ancho: usize,
    pub alto: usize,
    pub rgb: Vec<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EstadoConexion {
    Conectando,
    EsperandoQR,
    CodigoVinculacion,
    EnLinea,
    Desconectado,
    Demo,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Modo {
    Normal,
    Sidebar,
    SeleccionMensaje,
    BuscarChat,
    GrabarVoz,
    Reaccionar,
    VisorImagen,
    SelectorArchivo,
    VincularTelefono,
    Cuentas,
    LoginTelegram,
    Ayuda,
}

pub enum Msg {
    Puente(Value),
    Mpv(Value),
    ImagenLista {
        clave: String,
        imagen: ImagenRgb,
    },
    Toast(String),
    ErrorInfo(String),
}

pub fn config_dir() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
    PathBuf::from(home).join(".config").join("termi-chat")
}

pub fn data_dir() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
    PathBuf::from(home).join(".local").join("share").join("termi-chat")
}

pub fn cmd(prog: &str) -> Command {
    let mut c = Command::new(prog);
    let path_actual = std::env::var("PATH").unwrap_or_default();
    let home = std::env::var("HOME").unwrap_or_default();
    let extra = format!("{home}/.local/bin:/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin");
    c.env("PATH", format!("{extra}:{path_actual}"));
    c.stdin(Stdio::null());
    c
}

pub fn ahora_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

pub fn formato_mmss(seg: f64) -> String {
    let total = seg.max(0.0).floor() as u64;
    format!("{}:{:02}", total / 60, total % 60)
}

/// Conversión civil simple a hora local aproximada usando offset del sistema o TZ vía libc-free:
/// Usamos offset local calculado 1 sola vez con `date +%z` para evitar crates pesados.
fn offset_local_seg() -> i64 {
    use std::sync::OnceLock;
    static OFF: OnceLock<i64> = OnceLock::new();
    *OFF.get_or_init(|| {
        let out = Command::new("date").arg("+%z").output().ok();
        if let Some(o) = out {
            let s = String::from_utf8_lossy(&o.stdout);
            let s = s.trim();
            if s.len() == 5 {
                let sign: i64 = if s.starts_with('-') { -1 } else { 1 };
                let hh: i64 = s[1..3].parse().unwrap_or(0);
                let mm: i64 = s[3..5].parse().unwrap_or(0);
                return sign * (hh * 3600 + mm * 60);
            }
        }
        0
    })
}

fn civil_desde_dias(z: i64) -> (i64, u32, u32) {
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = (z - era * 146097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = y + if m <= 2 { 1 } else { 0 };
    (y, m as u32, d as u32)
}

pub fn clave_dia(ts: i64) -> i64 {
    if ts <= 0 {
        return -1;
    }
    (ts + offset_local_seg()).div_euclid(86400)
}

pub fn formato_hora_min(ts: i64) -> String {
    if ts <= 0 {
        return String::new();
    }
    let local = ts + offset_local_seg();
    let seg_dia = local.rem_euclid(86400);
    format!("{:02}:{:02}", seg_dia / 3600, (seg_dia % 3600) / 60)
}

pub fn formato_hora_corta(ts: i64) -> String {
    if ts <= 0 {
        return String::new();
    }
    let d_msg = clave_dia(ts);
    let d_hoy = clave_dia(ahora_unix());
    if d_msg == d_hoy {
        return formato_hora_min(ts);
    }
    if d_msg == d_hoy - 1 {
        return "Ayer".into();
    }
    if d_hoy - d_msg <= 6 && d_hoy > d_msg {
        const DIAS: [&str; 7] = ["jue", "vie", "sáb", "dom", "lun", "mar", "mié"];
        let idx = d_msg.rem_euclid(7) as usize;
        return DIAS[idx].into();
    }
    let (_, m, d) = civil_desde_dias(d_msg);
    format!("{:02}/{:02}", d, m)
}

pub fn formato_pildora_fecha(ts: i64) -> String {
    if ts <= 0 {
        return String::new();
    }
    let d_msg = clave_dia(ts);
    let d_hoy = clave_dia(ahora_unix());
    if d_msg == d_hoy {
        return "Hoy".into();
    }
    if d_msg == d_hoy - 1 {
        return "Ayer".into();
    }
    const MESES: [&str; 12] = [
        "ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sep", "oct", "nov", "dic",
    ];
    let (y, m, d) = civil_desde_dias(d_msg);
    let (y_hoy, _, _) = civil_desde_dias(d_hoy);
    let mes = MESES.get((m.saturating_sub(1)) as usize).copied().unwrap_or("");
    if y == y_hoy {
        format!("{d} {mes}")
    } else {
        format!("{d} {mes} {y}")
    }
}
