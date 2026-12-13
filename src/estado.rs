use crate::tipos::{cmd, config_dir, Tema};
use serde_json::{json, Value};
use std::{fs, thread};

#[derive(Clone, Debug)]
pub struct ConfigUsuario {
    pub tema: Tema,
    pub notificaciones: bool,
    pub mostrar_sidebar: bool,
}

impl Default for ConfigUsuario {
    fn default() -> Self {
        Self {
            tema: Tema::WhatsAppDark,
            notificaciones: true,
            mostrar_sidebar: true,
        }
    }
}

pub fn cargar_config() -> ConfigUsuario {
    let ruta = config_dir().join("config.json");
    let Ok(txt) = fs::read_to_string(ruta) else {
        return ConfigUsuario::default();
    };
    let Ok(v) = serde_json::from_str::<Value>(&txt) else {
        return ConfigUsuario::default();
    };
    ConfigUsuario {
        tema: v["tema"]
            .as_str()
            .map(Tema::desde_codigo)
            .unwrap_or(Tema::WhatsAppDark),
        notificaciones: v["notificaciones"].as_bool().unwrap_or(true),
        mostrar_sidebar: v["mostrar_sidebar"].as_bool().unwrap_or(true),
    }
}

pub fn guardar_config(cfg: &ConfigUsuario) {
    let dir = config_dir();
    let _ = fs::create_dir_all(&dir);
    let v = json!({
        "tema": cfg.tema.codigo(),
        "notificaciones": cfg.notificaciones,
        "mostrar_sidebar": cfg.mostrar_sidebar,
    });
    if let Ok(s) = serde_json::to_string_pretty(&v) {
        let _ = fs::write(dir.join("config.json"), s);
    }
}

pub fn notificar_escritorio(titulo: &str, cuerpo: &str) {
    let t = limpiar_notif(titulo, 64);
    let b = limpiar_notif(cuerpo, 140);
    if t.is_empty() && b.is_empty() {
        return;
    }
    thread::spawn(move || {
        #[cfg(target_os = "macos")]
        {
            let script = format!(
                "display notification \"{b}\" with title \"{t}\" subtitle \"termi-chat\" sound name \"Glass\""
            );
            let _ = cmd("osascript").args(["-e", &script]).output();
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = cmd("notify-send").args([&format!("termi-chat · {t}"), &b]).output();
        }
    });
}

fn limpiar_notif(s: &str, max_chars: usize) -> String {
    let limpio: String = s
        .chars()
        .map(|c| match c {
            '\n' | '\r' | '\t' => ' ',
            '"' | '\\' | '`' => '\'',
            _ => c,
        })
        .take(max_chars)
        .collect();
    limpio.trim().to_string()
}
