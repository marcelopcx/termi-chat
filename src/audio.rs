use crate::tipos::{cmd, Msg};
use serde_json::{json, Value};
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    os::unix::net::UnixStream,
    path::PathBuf,
    process::{Child, Stdio},
    sync::mpsc::Sender,
    thread,
    time::{Duration, Instant},
};

pub struct ReproductorAudio {
    proceso: Option<Child>,
    ipc: Option<UnixStream>,
    sock: PathBuf,
    tx: Sender<Msg>,
    pub msg_id_actual: Option<String>,
    pub ruta_actual: String,
    pub pausado: bool,
    pub pos_seg: f64,
    pub dur_seg: f64,
    pub velocidad: f64,
}

impl ReproductorAudio {
    pub fn nuevo(tx: Sender<Msg>) -> Self {
        let sock = std::env::temp_dir().join(format!("termi-chat-mpv-{}.sock", std::process::id()));
        Self {
            proceso: None,
            ipc: None,
            sock,
            tx,
            msg_id_actual: None,
            ruta_actual: String::new(),
            pausado: true,
            pos_seg: 0.0,
            dur_seg: 0.0,
            velocidad: 1.0,
        }
    }

    fn asegurar_mpv(&mut self) -> bool {
        let vivo = match self.proceso.as_mut() {
            Some(p) => matches!(p.try_wait(), Ok(None)),
            None => false,
        };
        if vivo && self.ipc.is_some() {
            return true;
        }
        let _ = fs::remove_file(&self.sock);
        let mut c = cmd("mpv");
        c.args([
            "--idle=yes",
            "--no-video",
            "--audio-display=no",
            "--force-window=no",
            "--no-terminal",
            "--no-config",
            "--msg-level=all=error",
        ])
        .arg(format!("--input-ipc-server={}", self.sock.display()))
        .stdout(Stdio::null())
        .stderr(Stdio::null());

        let Ok(proceso) = c.spawn() else {
            let _ = self
                .tx
                .send(Msg::ErrorInfo("No se encontró 'mpv' para reproducir audio".into()));
            return false;
        };

        let mut intentos = 0;
        let ipc = loop {
            match UnixStream::connect(&self.sock) {
                Ok(s) => break Some(s),
                Err(_) if intentos > 60 => break None,
                Err(_) => thread::sleep(Duration::from_millis(35)),
            }
            intentos += 1;
        };

        let Some(mut ipc) = ipc else {
            return false;
        };

        if let Ok(clon) = ipc.try_clone() {
            let tx_ev = self.tx.clone();
            thread::spawn(move || {
                let lector = BufReader::new(clon);
                for l in lector.lines().map_while(Result::ok) {
                    if let Ok(v) = serde_json::from_str::<Value>(&l) {
                        if tx_ev.send(Msg::Mpv(v)).is_err() {
                            break;
                        }
                    }
                }
            });
        }

        for (i, prop) in ["time-pos", "duration", "pause", "speed", "eof-reached"]
            .iter()
            .enumerate()
        {
            let _ = writeln!(ipc, "{}", json!({ "command": ["observe_property", i + 1, prop] }));
        }

        self.proceso = Some(proceso);
        self.ipc = Some(ipc);
        true
    }

    fn enviar(&mut self, c: Value) {
        if !self.asegurar_mpv() {
            return;
        }
        if let Some(ipc) = self.ipc.as_mut() {
            let _ = writeln!(ipc, "{}", json!({ "command": c }));
        }
    }

    pub fn reproducir_o_pausar(&mut self, msg_id: &str, ruta: &str, dur_fallback: u32) {
        if self.msg_id_actual.as_deref() == Some(msg_id) {
            self.alternar_pausa();
            return;
        }
        self.msg_id_actual = Some(msg_id.to_string());
        self.ruta_actual = ruta.to_string();
        self.pos_seg = 0.0;
        self.dur_seg = dur_fallback as f64;
        self.pausado = false;
        self.enviar(json!(["loadfile", ruta, "replace"]));
        self.enviar(json!(["set_property", "speed", self.velocidad]));
        self.enviar(json!(["set_property", "pause", false]));
    }

    pub fn alternar_pausa(&mut self) {
        if self.msg_id_actual.is_none() {
            return;
        }
        self.pausado = !self.pausado;
        self.enviar(json!(["set_property", "pause", self.pausado]));
    }

    pub fn detener(&mut self) {
        self.msg_id_actual = None;
        self.ruta_actual.clear();
        self.pausado = true;
        self.pos_seg = 0.0;
        self.dur_seg = 0.0;
        if self.ipc.is_some() {
            self.enviar(json!(["stop"]));
        }
    }

    pub fn buscar_rel(&mut self, delta: f64) {
        if self.msg_id_actual.is_none() {
            return;
        }
        self.enviar(json!(["seek", delta, "relative"]));
    }

    pub fn ciclar_velocidad(&mut self) -> f64 {
        self.velocidad = if self.velocidad < 1.25 {
            1.5
        } else if self.velocidad < 1.75 {
            2.0
        } else {
            1.0
        };
        if self.ipc.is_some() {
            self.enviar(json!(["set_property", "speed", self.velocidad]));
        }
        self.velocidad
    }

    /// Procesa un evento IPC de mpv. Devuelve `Some(msg_id)` si la pista terminó naturalmente (EOF).
    pub fn manejar_evento(&mut self, v: &Value) -> Option<String> {
        if let Some(ev) = v["event"].as_str() {
            if ev == "end-file" && v["reason"].as_str() == Some("eof") {
                let terminado = self.msg_id_actual.take();
                self.pausado = true;
                self.pos_seg = 0.0;
                return terminado;
            }
            if ev == "property-change" {
                match v["name"].as_str() {
                    Some("time-pos") => {
                        if let Some(t) = v["data"].as_f64() {
                            self.pos_seg = t;
                        }
                    }
                    Some("duration") => {
                        if let Some(d) = v["data"].as_f64() {
                            if d > 0.0 {
                                self.dur_seg = d;
                            }
                        }
                    }
                    Some("pause") => {
                        if let Some(p) = v["data"].as_bool() {
                            self.pausado = p;
                        }
                    }
                    _ => {}
                }
            }
        }
        None
    }
}

impl Drop for ReproductorAudio {
    fn drop(&mut self) {
        if let Some(mut p) = self.proceso.take() {
            let _ = p.kill();
            let _ = p.wait();
        }
        let _ = fs::remove_file(&self.sock);
    }
}

pub struct GrabadorVoz {
    proceso: Option<Child>,
    pub ruta: PathBuf,
    pub inicio: Instant,
}

impl GrabadorVoz {
    pub fn iniciar() -> Result<Self, String> {
        let ruta = std::env::temp_dir().join(format!(
            "termi-chat-voz-{}.ogg",
            crate::tipos::ahora_unix()
        ));
        let mut c = cmd("ffmpeg");
        c.args(["-y", "-loglevel", "error"]);
        #[cfg(target_os = "macos")]
        c.args(["-f", "avfoundation", "-i", ":0"]);
        #[cfg(not(target_os = "macos"))]
        c.args(["-f", "pulse", "-i", "default"]);

        c.args([
            "-c:a", "libopus", "-b:a", "32k", "-ac", "1", "-ar", "48000",
        ])
        .arg(&ruta)
        .stdout(Stdio::null())
        .stderr(Stdio::null());

        let proceso = c
            .spawn()
            .map_err(|_| "No se encontró 'ffmpeg' para grabar audio".to_string())?;

        Ok(Self {
            proceso: Some(proceso),
            ruta,
            inicio: Instant::now(),
        })
    }

    pub fn esta_vivo(&mut self) -> bool {
        match self.proceso.as_mut() {
            Some(p) => matches!(p.try_wait(), Ok(None)),
            None => false,
        }
    }

    pub fn segundos(&self) -> u32 {
        self.inicio.elapsed().as_secs() as u32
    }

    pub fn detener(mut self, conservar: bool) -> Option<(PathBuf, u32)> {
        let dur = self.segundos().max(1);
        if let Some(mut p) = self.proceso.take() {
            let pid = p.id().to_string();
            let sig = if conservar { "-INT" } else { "-TERM" };
            let _ = cmd("kill").args([sig, &pid]).output();
            for _ in 0..80 {
                if matches!(p.try_wait(), Ok(Some(_))) {
                    break;
                }
                thread::sleep(Duration::from_millis(25));
            }
            let _ = p.kill();
            let _ = p.wait();
        }
        if !conservar {
            let _ = fs::remove_file(&self.ruta);
            return None;
        }
        if let Ok(meta) = fs::metadata(&self.ruta) {
            if meta.len() >= 256 {
                return Some((self.ruta.clone(), dur));
            }
        }
        let _ = fs::remove_file(&self.ruta);
        None
    }
}

impl Drop for GrabadorVoz {
    fn drop(&mut self) {
        if let Some(mut p) = self.proceso.take() {
            let _ = p.kill();
            let _ = p.wait();
            let _ = fs::remove_file(&self.ruta);
        }
    }
}

pub fn abrir_en_sistema(ruta: &str) {
    let r = ruta.to_string();
    thread::spawn(move || {
        #[cfg(target_os = "macos")]
        let _ = cmd("open").arg(&r).spawn();
        #[cfg(not(target_os = "macos"))]
        let _ = cmd("xdg-open").arg(&r).spawn();
    });
}
