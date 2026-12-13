use crate::tipos::{data_dir, Msg};
use serde_json::{json, Value};
use std::{
    io::{BufRead, BufReader, Write},
    path::PathBuf,
    process::{Child, ChildStdin, Command, Stdio},
    sync::mpsc::Sender,
    thread,
};

pub struct Puente {
    proceso: Child,
    stdin: ChildStdin,
}

impl Puente {
    pub fn iniciar(tx: Sender<Msg>) -> Result<Self, String> {
        let bin = buscar_binario_puente().ok_or_else(|| {
            "No se encontró el binario 'termi-chat-bridge'. Recompila el puente Go.".to_string()
        })?;

        let ddir = data_dir();
        let _ = std::fs::create_dir_all(&ddir);

        let mut proceso = Command::new(&bin)
            .args(["-data", &ddir.to_string_lossy()])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("Error iniciando puente WhatsApp: {e}"))?;

        let stdin = proceso
            .stdin
            .take()
            .ok_or_else(|| "No se pudo abrir stdin del puente".to_string())?;
        let stdout = proceso
            .stdout
            .take()
            .ok_or_else(|| "No se pudo abrir stdout del puente".to_string())?;

        thread::spawn(move || {
            let lector = BufReader::new(stdout);
            for linea in lector.lines().map_while(Result::ok) {
                let l = linea.trim();
                if l.is_empty() {
                    continue;
                }
                if let Ok(v) = serde_json::from_str::<Value>(l) {
                    if tx.send(Msg::Puente(v)).is_err() {
                        break;
                    }
                }
            }
        });

        Ok(Self { proceso, stdin })
    }

    fn enviar(&mut self, v: Value) {
        let _ = writeln!(self.stdin, "{v}");
        let _ = self.stdin.flush();
    }

    pub fn cargar_mensajes(&mut self, chat_jid: &str, limit: usize) {
        self.enviar(json!({ "cmd": "load_messages", "chat_jid": chat_jid, "limit": limit }));
    }

    pub fn marcar_leido(&mut self, chat_jid: &str, msg_ids: &[String]) {
        self.enviar(json!({ "cmd": "mark_read", "chat_jid": chat_jid, "msg_ids": msg_ids }));
    }

    pub fn enviar_texto(&mut self, chat_jid: &str, text: &str, quoted_id: Option<&str>) {
        self.enviar(json!({
            "cmd": "send_text",
            "chat_jid": chat_jid,
            "text": text,
            "quoted_id": quoted_id.unwrap_or(""),
        }));
    }

    pub fn enviar_media(
        &mut self,
        chat_jid: &str,
        path: &str,
        kind: &str,
        caption: &str,
        duration_sec: u32,
    ) {
        self.enviar(json!({
            "cmd": "send_media",
            "chat_jid": chat_jid,
            "path": path,
            "kind": kind,
            "caption": caption,
            "duration_sec": duration_sec,
        }));
    }

    pub fn descargar_media(&mut self, chat_jid: &str, msg_id: &str) {
        self.enviar(json!({
            "cmd": "download_media",
            "chat_jid": chat_jid,
            "msg_id": msg_id,
        }));
    }

    pub fn reaccionar(&mut self, chat_jid: &str, msg_id: &str, emoji: &str) {
        self.enviar(json!({
            "cmd": "react",
            "chat_jid": chat_jid,
            "msg_id": msg_id,
            "emoji": emoji,
        }));
    }

    pub fn borrar(&mut self, chat_jid: &str, msg_id: &str) {
        self.enviar(json!({
            "cmd": "delete",
            "chat_jid": chat_jid,
            "msg_id": msg_id,
        }));
    }

    pub fn escribiendo(&mut self, chat_jid: &str, activo: bool) {
        let state = if activo { "composing" } else { "paused" };
        self.enviar(json!({
            "cmd": "typing",
            "chat_jid": chat_jid,
            "state": state,
        }));
    }

    pub fn archivar(&mut self, chat_jid: &str, archived: bool) {
        self.enviar(json!({
            "cmd": "archive",
            "chat_jid": chat_jid,
            "archived": archived,
        }));
    }

    pub fn vincular_telefono(&mut self, phone: &str) {
        self.enviar(json!({
            "cmd": "pair_phone",
            "phone": phone,
        }));
    }

    pub fn wa_conectar(&mut self) {
        self.enviar(json!({ "cmd": "wa_connect" }));
    }

    pub fn wa_cerrar_sesion(&mut self) {
        self.enviar(json!({ "cmd": "wa_logout" }));
    }

    pub fn tg_conectar(&mut self, api_id: i32, api_hash: &str, phone: &str) {
        self.enviar(json!({
            "cmd": "tg_connect",
            "api_id": api_id,
            "api_hash": api_hash,
            "phone": phone,
        }));
    }

    pub fn tg_enviar_codigo(&mut self, code: &str) {
        self.enviar(json!({
            "cmd": "tg_code",
            "code": code,
        }));
    }

    pub fn tg_enviar_password(&mut self, password: &str) {
        self.enviar(json!({
            "cmd": "tg_password",
            "password": password,
        }));
    }

    pub fn tg_cerrar_sesion(&mut self) {
        self.enviar(json!({ "cmd": "tg_logout" }));
    }
}

impl Drop for Puente {
    fn drop(&mut self) {
        let _ = self.proceso.kill();
        let _ = self.proceso.wait();
    }
}

fn buscar_binario_puente() -> Option<PathBuf> {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let p = dir.join("termi-chat-bridge");
            if p.exists() {
                return Some(p);
            }
        }
    }
    let home = std::env::var("HOME").unwrap_or_default();
    let candidatos = [
        PathBuf::from(&home).join(".local/bin/termi-chat-bridge"),
        PathBuf::from("/Users/Shared/Developer/Personal/termi-chat/termi-chat-bridge"),
        PathBuf::from("./termi-chat-bridge"),
    ];
    for c in candidatos {
        if c.exists() {
            return Some(c);
        }
    }
    None
}
