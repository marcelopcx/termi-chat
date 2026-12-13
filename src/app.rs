use crate::{
    audio::{abrir_en_sistema, GrabadorVoz, ReproductorAudio},
    estado::{cargar_config, guardar_config, notificar_escritorio, ConfigUsuario},
    medios::{decodificar_imagen_async, MetaVisor},
    portapapeles::{copiar_lote_async, copiar_media_async, copiar_ruta_async, copiar_texto_async},
    puente::Puente,
    tipos::*,
};
use ratatui::{
    crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind},
    layout::Rect,
};
use serde_json::Value;
use std::{
    collections::{BTreeSet, HashMap, HashSet},
    fs,
    path::PathBuf,
    sync::mpsc::{self, Receiver, Sender},
    time::{Duration, Instant},
};

pub const REACCIONES_RAPIDAS: [&str; 8] = ["❤️", "👍", "😂", "😮", "😢", "🙏", "🔥", "🎉"];

#[derive(Clone, Debug)]
pub struct HitChat {
    pub rect: Rect,
    pub jid: String,
}

#[derive(Clone, Debug)]
pub struct HitMensaje {
    pub rect: Rect,
    pub idx: usize,
}

pub struct App {
    pub salir: bool,
    pub modo: Modo,
    pub config: ConfigUsuario,
    pub estado_conexion: EstadoConexion,
    pub telefono_propio: String,
    pub nombre_propio: String,
    pub qr_filas: Vec<String>,
    pub codigo_vinculacion: String,
    pub telefono_input: String,

    pub cuenta_wa: EstadoCuenta,
    pub cuenta_tg: EstadoCuenta,
    pub filtro_plataforma: FiltroPlataforma,
    pub mostrar_qr_wa: bool,
    pub tg_paso: PasoLoginTg,
    pub tg_campo: usize, // 0: api_id, 1: api_hash, 2: phone
    pub tg_api_id: String,
    pub tg_api_hash: String,
    pub tg_telefono: String,
    pub tg_codigo: String,
    pub tg_password: String,

    pub chats: Vec<Chat>,
    pub ver_archivados: bool,
    pub chat_activo: Option<String>,
    pub mensajes: HashMap<String, Vec<Mensaje>>,
    pub scroll_mensajes: usize, // líneas hacia arriba desde el fondo
    pub auto_centrar_seleccion: bool,
    pub msg_seleccionado: Option<usize>,
    pub msgs_seleccionados: BTreeSet<usize>,
    pub respondiendo_a: Option<Mensaje>,
    pub copiar_pendiente: Option<(String, String, bool)>, // (chat_jid, msg_id, solo_ruta)
    pub reproducir_pendiente: Option<(String, String)>,   // (chat_jid, msg_id) auto-play tras descarga

    pub entrada: String,
    pub cursor_entrada: usize, // índice en chars
    pub filtro_chat: String,

    pub visor_titulo: String,
    pub visor_ruta: String,
    pub visor_clave: String,
    pub visor_hd_pendiente: Option<MetaVisor>,
    pub video_pendiente: Option<MetaVisor>,

    pub dir_archivos: PathBuf,
    pub entradas_archivos: Vec<(String, PathBuf, bool)>,
    pub sel_archivo: usize,
    pub filtro_archivo: String,

    pub audio: ReproductorAudio,
    pub grabador: Option<GrabadorVoz>,
    pub imagenes: HashMap<String, ImagenRgb>,
    pub imagenes_pedidas: HashSet<String>,

    pub toast: Option<(String, Instant)>,
    pub tick: u64,
    pub ultimo_typing_enviado: Option<Instant>,
    pub terminal_enfocada: bool,
    pub ultima_interaccion: Instant,
    pub pendientes_leer: HashMap<String, Vec<String>>,

    // Geometría interactiva actualizada por ui::dibujar
    pub area_sidebar: Rect,
    pub area_busqueda: Rect,
    pub area_filtro_todos: Rect,
    pub area_filtro_wa: Rect,
    pub area_filtro_tg: Rect,
    pub area_tab_chats: Rect,
    pub area_tab_archivados: Rect,
    pub area_historial: Rect,
    pub area_entrada: Rect,
    pub hits_chats: Vec<HitChat>,
    pub hits_mensajes: Vec<HitMensaje>,

    puente: Option<Puente>,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    pub es_demo: bool,
}

impl App {
    pub fn nuevo(demo: bool) -> Self {
        let (tx, rx) = mpsc::channel();
        let config = cargar_config();
        let audio = ReproductorAudio::nuevo(tx.clone());
        let dir_archivos = std::env::var("HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|_| PathBuf::from("."));

        let mut app = Self {
            salir: false,
            modo: Modo::Normal,
            config,
            estado_conexion: if demo {
                EstadoConexion::Demo
            } else {
                EstadoConexion::Conectando
            },
            telefono_propio: String::new(),
            nombre_propio: String::new(),
            qr_filas: Vec::new(),
            codigo_vinculacion: String::new(),
            telefono_input: String::new(),
            cuenta_wa: EstadoCuenta::nueva(),
            cuenta_tg: EstadoCuenta::nueva(),
            filtro_plataforma: FiltroPlataforma::Todos,
            mostrar_qr_wa: false,
            tg_paso: PasoLoginTg::Credenciales,
            tg_campo: 0,
            tg_api_id: String::new(),
            tg_api_hash: String::new(),
            tg_telefono: String::new(),
            tg_codigo: String::new(),
            tg_password: String::new(),
            chats: Vec::new(),
            ver_archivados: false,
            chat_activo: None,
            mensajes: HashMap::new(),
            scroll_mensajes: 0,
            auto_centrar_seleccion: false,
            msg_seleccionado: None,
            msgs_seleccionados: BTreeSet::new(),
            respondiendo_a: None,
            copiar_pendiente: None,
            reproducir_pendiente: None,
            entrada: String::new(),
            cursor_entrada: 0,
            filtro_chat: String::new(),
            visor_titulo: String::new(),
            visor_ruta: String::new(),
            visor_clave: String::new(),
            visor_hd_pendiente: None,
            video_pendiente: None,
            dir_archivos,
            entradas_archivos: Vec::new(),
            sel_archivo: 0,
            filtro_archivo: String::new(),
            audio,
            grabador: None,
            imagenes: HashMap::new(),
            imagenes_pedidas: HashSet::new(),
            toast: None,
            tick: 0,
            ultimo_typing_enviado: None,
            terminal_enfocada: true,
            ultima_interaccion: Instant::now()
                .checked_sub(Duration::from_secs(60))
                .unwrap_or_else(Instant::now),
            pendientes_leer: HashMap::new(),
            area_sidebar: Rect::default(),
            area_busqueda: Rect::default(),
            area_filtro_todos: Rect::default(),
            area_filtro_wa: Rect::default(),
            area_filtro_tg: Rect::default(),
            area_tab_chats: Rect::default(),
            area_tab_archivados: Rect::default(),
            area_historial: Rect::default(),
            area_entrada: Rect::default(),
            hits_chats: Vec::new(),
            hits_mensajes: Vec::new(),
            puente: None,
            tx,
            rx,
            es_demo: demo,
        };

        if demo {
            app.poblar_demo();
        } else {
            match Puente::iniciar(app.tx.clone()) {
                Ok(p) => app.puente = Some(p),
                Err(e) => {
                    app.estado_conexion = EstadoConexion::Desconectado;
                    app.mostrar_toast(e);
                }
            }
        }
        app
    }

    pub fn paleta(&self) -> Paleta {
        self.config.tema.paleta()
    }

    pub fn mostrar_toast(&mut self, msg: impl Into<String>) {
        self.toast = Some((msg.into(), Instant::now()));
    }

    pub fn chats_filtrados(&self) -> Vec<&Chat> {
        let q = self.filtro_chat.trim().to_lowercase();
        self.chats
            .iter()
            .filter(|c| {
                let ok_plat = self.filtro_plataforma.coincide(&c.plataforma);
                // Cuando se busca texto, busca en ambos; si no, respeta pestaña Chats vs Archivados
                let ok_tab = !q.is_empty() || (c.archivado == self.ver_archivados);
                ok_plat
                    && ok_tab
                    && (q.is_empty()
                        || c.nombre.to_lowercase().contains(&q)
                        || c.ultima_preview.to_lowercase().contains(&q))
            })
            .collect()
    }

    pub fn tiene_ambas_plataformas(&self) -> bool {
        let tiene_wa = self.cuenta_wa.activa()
            || self.chats.iter().any(|c| c.plataforma != "telegram");
        let tiene_tg = self.cuenta_tg.activa()
            || self.chats.iter().any(|c| c.plataforma == "telegram");
        tiene_wa && tiene_tg
    }

    pub fn cambiar_filtro_plataforma(&mut self, filtro: FiltroPlataforma) {
        if self.filtro_plataforma == filtro {
            return;
        }
        self.filtro_plataforma = filtro;
        let actual_visible = self
            .chat_activo
            .as_deref()
            .map(|j| self.chats_filtrados().iter().any(|c| c.jid == j))
            .unwrap_or(false);
        if !actual_visible {
            if let Some(jid) = self.chats_filtrados().first().map(|c| c.jid.clone()) {
                self.seleccionar_chat(jid);
            }
        }
    }

    pub fn contar_activos(&self) -> usize {
        self.chats
            .iter()
            .filter(|c| !c.archivado && self.filtro_plataforma.coincide(&c.plataforma))
            .count()
    }

    pub fn contar_archivados(&self) -> usize {
        self.chats
            .iter()
            .filter(|c| c.archivado && self.filtro_plataforma.coincide(&c.plataforma))
            .count()
    }

    pub fn alternar_archivados(&mut self, archivados: bool) {
        if self.ver_archivados == archivados {
            return;
        }
        self.ver_archivados = archivados;
        let primero = self.chats_filtrados().first().map(|c| c.jid.clone());
        if let Some(jid) = primero {
            self.seleccionar_chat(jid);
        }
    }

    pub fn mensaje_cita_activo(&self) -> Option<&Mensaje> {
        if let Some(idx) = self.msg_seleccionado {
            if let Some(m) = self.mensajes_actuales().get(idx) {
                return Some(m);
            }
        }
        self.respondiendo_a.as_ref()
    }

    pub fn chat_actual(&self) -> Option<&Chat> {
        let jid = self.chat_activo.as_deref()?;
        self.chats.iter().find(|c| c.jid == jid)
    }

    pub fn mensajes_actuales(&self) -> &[Mensaje] {
        self.chat_activo
            .as_deref()
            .and_then(|j| self.mensajes.get(j))
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    pub fn total_no_leidos(&self) -> usize {
        self.chats.iter().filter(|c| c.no_leidos > 0).count()
    }

    /// Solo consideramos que el usuario está leyendo activamente el chat abierto si:
    /// 1) La ventana/pestaña de terminal tiene foco (`FocusGained`), Y
    /// 2) Hubo interacción real (teclado/ratón) en los últimos 15 segundos.
    /// Esto protege incluso en tmux sin `focus-events on`.
    pub fn esta_leyendo_activamente(&self) -> bool {
        self.terminal_enfocada && self.ultima_interaccion.elapsed().as_secs() < 15
    }

    pub fn set_foco_terminal(&mut self, enfocada: bool) {
        self.terminal_enfocada = enfocada;
        if enfocada {
            self.ultima_interaccion = Instant::now();
            // Al volver el foco a la terminal, esperar a una interacción (clic/tecla)
            // para no marcar como leído por accidente al pasar rápido por la pestaña.
        }
    }

    pub fn registrar_interaccion_en_chat(&mut self) {
        self.terminal_enfocada = true;
        self.ultima_interaccion = Instant::now();
        if matches!(self.modo, Modo::Normal | Modo::SeleccionMensaje) {
            self.confirmar_lectura_chat_actual();
        }
    }

    pub fn confirmar_lectura_chat_actual(&mut self) {
        let Some(jid) = self.chat_activo.clone() else {
            return;
        };
        self.marcar_chat_leido(&jid);
    }

    pub fn marcar_chat_leido(&mut self, jid: &str) -> bool {
        let mut ids = self.pendientes_leer.remove(jid).unwrap_or_default();
        if let Some(lista) = self.mensajes.get_mut(jid) {
            for m in lista.iter_mut() {
                if !m.saliente && !m.leido {
                    m.leido = true;
                    if !ids.contains(&m.id) {
                        ids.push(m.id.clone());
                    }
                }
            }
        }
        let tenia_no_leidos = self
            .chats
            .iter()
            .find(|c| c.jid == jid)
            .map(|c| c.no_leidos > 0)
            .unwrap_or(false);
        if let Some(c) = self.chats.iter_mut().find(|c| c.jid == jid) {
            c.no_leidos = 0;
        }
        if !ids.is_empty() || tenia_no_leidos {
            if let Some(p) = self.puente.as_mut() {
                p.marcar_leido(jid, &ids);
            }
            return true;
        }
        false
    }

    fn marcar_todos_leidos(&mut self) {
        let jids: Vec<String> = self
            .chats_filtrados()
            .iter()
            .filter(|c| c.no_leidos > 0 || self.pendientes_leer.contains_key(&c.jid))
            .map(|c| c.jid.clone())
            .collect();
        if jids.is_empty() {
            self.mostrar_toast("No hay chats sin leer en esta vista");
            return;
        }
        let mut n = 0usize;
        for jid in jids {
            if self.marcar_chat_leido(&jid) {
                n += 1;
            }
        }
        self.mostrar_toast(if n == 1 {
            "1 chat marcado como leído".to_string()
        } else {
            format!("{n} chats marcados como leídos")
        });
    }

    pub fn seleccionar_chat(&mut self, jid: String) {
        if self.chat_activo.as_deref() == Some(jid.as_str()) {
            return;
        }
        self.chat_activo = Some(jid.clone());
        self.scroll_mensajes = 0;
        self.msg_seleccionado = None;
        self.msgs_seleccionados.clear();
        self.respondiendo_a = None;
        if self.modo == Modo::SeleccionMensaje {
            self.modo = Modo::Normal;
        }
        if let Some(p) = self.puente.as_mut() {
            p.cargar_mensajes(&jid, 80);
        }
        self.solicitar_miniaturas_chat(&jid);
    }

    pub fn solicitar_miniaturas_chat(&mut self, jid: &str) {
        let Some(lista) = self.mensajes.get(jid) else {
            return;
        };
        let mut tareas: Vec<(String, String, usize, usize)> = Vec::new();
        for m in lista.iter().rev().take(25) {
            if let Some(media) = &m.media {
                if media.descargado && !media.ruta.is_empty() {
                    let clave = format!("thumb:{}", m.id);
                    if !self.imagenes_pedidas.contains(&clave) {
                        match media.tipo.as_str() {
                            "sticker" => tareas.push((clave, media.ruta.clone(), 18, 14)),
                            "image" | "video" | "ptv" => tareas.push((clave, media.ruta.clone(), 28, 16)),
                            _ => {}
                        }
                    }
                }
            }
        }
        for (clave, ruta, w, h) in tareas {
            self.imagenes_pedidas.insert(clave.clone());
            decodificar_imagen_async(clave, ruta, w, h, self.tx.clone());
        }
    }

    pub fn procesar_eventos_async(&mut self) {
        self.tick = self.tick.wrapping_add(1);

        // Expirar toast tras 4 segundos
        if let Some((_, t)) = &self.toast {
            if t.elapsed().as_secs() >= 4 {
                self.toast = None;
            }
        }

        // Comprobar si la grabación falló por permisos de micrófono
        if self.modo == Modo::GrabarVoz {
            if let Some(g) = self.grabador.as_mut() {
                if g.inicio.elapsed().as_millis() > 400 && !g.esta_vivo() {
                    self.grabador = None;
                    self.modo = Modo::Normal;
                    self.mostrar_toast(
                        "Sin acceso al micrófono: revisa Ajustes > Privacidad > Micrófono",
                    );
                }
            }
        }

        // Enviar "paused" tras 3s sin teclear
        if let Some(t) = self.ultimo_typing_enviado {
            if t.elapsed().as_secs() >= 3 {
                self.ultimo_typing_enviado = None;
                if let (Some(jid), Some(p)) = (self.chat_activo.clone(), self.puente.as_mut()) {
                    p.escribiendo(&jid, false);
                }
            }
        }

        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                Msg::Puente(v) => self.manejar_evento_puente(v),
                Msg::Mpv(v) => {
                    if let Some(terminado_id) = self.audio.manejar_evento(&v) {
                        self.auto_avanzar_nota_voz(&terminado_id);
                    }
                }
                Msg::ImagenLista { clave, imagen } => {
                    self.imagenes.insert(clave, imagen);
                }
                Msg::Toast(t) => self.mostrar_toast(t),
                Msg::ErrorInfo(e) => self.mostrar_toast(e),
            }
        }
    }

    fn manejar_evento_puente(&mut self, v: Value) {
        match v["type"].as_str().unwrap_or("") {
            "accounts" => {
                if let Some(wa) = v["wa"].as_object() {
                    let prev_state = self.cuenta_wa.estado.clone();
                    self.cuenta_wa.estado = wa
                        .get("state")
                        .and_then(Value::as_str)
                        .unwrap_or("none")
                        .to_string();
                    self.cuenta_wa.etiqueta = wa
                        .get("label")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();
                    self.cuenta_wa.telefono = wa
                        .get("phone")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();
                    self.cuenta_wa.codigo = wa
                        .get("code")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();

                    if self.cuenta_wa.estado == "online" {
                        self.mostrar_qr_wa = false;
                        self.qr_filas.clear();
                        self.codigo_vinculacion.clear();
                        if prev_state != "online" && prev_state != "none" {
                            self.mostrar_toast("WhatsApp conectado");
                            if self.modo == Modo::Cuentas {
                                self.modo = Modo::Normal;
                            }
                        }
                    } else if self.cuenta_wa.estado == "pair_code" && !self.cuenta_wa.codigo.is_empty() {
                        self.codigo_vinculacion = self.cuenta_wa.codigo.clone();
                        self.mostrar_qr_wa = true;
                        self.modo = Modo::Normal;
                    }
                }

                if let Some(tg) = v["tg"].as_object() {
                    let prev_state = self.cuenta_tg.estado.clone();
                    self.cuenta_tg.estado = tg
                        .get("state")
                        .and_then(Value::as_str)
                        .unwrap_or("none")
                        .to_string();
                    self.cuenta_tg.etiqueta = tg
                        .get("label")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();
                    self.cuenta_tg.telefono = tg
                        .get("phone")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();

                    match self.cuenta_tg.estado.as_str() {
                        "need_code" => {
                            self.tg_paso = PasoLoginTg::Codigo;
                            self.tg_codigo.clear();
                            self.modo = Modo::LoginTelegram;
                        }
                        "need_password" => {
                            self.tg_paso = PasoLoginTg::Password2FA;
                            self.tg_password.clear();
                            self.modo = Modo::LoginTelegram;
                        }
                        "online" => {
                            if prev_state != "online" && prev_state != "none" {
                                self.mostrar_toast("Telegram conectado");
                            }
                            if matches!(self.modo, Modo::LoginTelegram | Modo::Cuentas) {
                                self.modo = Modo::Normal;
                            }
                        }
                        _ => {}
                    }
                }

                // Recalcular estado global
                if self.cuenta_wa.en_linea() || self.cuenta_tg.en_linea() {
                    self.estado_conexion = EstadoConexion::EnLinea;
                } else if self.mostrar_qr_wa && self.cuenta_wa.estado == "pair_code" {
                    self.estado_conexion = EstadoConexion::CodigoVinculacion;
                } else if self.mostrar_qr_wa && self.cuenta_wa.estado == "qr" {
                    self.estado_conexion = EstadoConexion::EsperandoQR;
                } else if self.cuenta_wa.estado == "connecting" || self.cuenta_tg.estado == "connecting" {
                    self.estado_conexion = EstadoConexion::Conectando;
                } else if !self.cuenta_wa.activa() && !self.cuenta_tg.activa() {
                    self.estado_conexion = EstadoConexion::Desconectado;
                    if !self.es_demo && !matches!(self.modo, Modo::LoginTelegram | Modo::VincularTelefono) {
                        self.modo = Modo::Cuentas;
                    }
                } else {
                    self.estado_conexion = EstadoConexion::Desconectado;
                }
            }
            "status" => {
                match v["state"].as_str().unwrap_or("") {
                    "connecting" => {
                        if !self.cuenta_tg.en_linea() {
                            self.estado_conexion = EstadoConexion::Conectando;
                        }
                    }
                    "qr" => {
                        self.mostrar_qr_wa = true;
                        self.estado_conexion = EstadoConexion::EsperandoQR;
                    }
                    "pair_code" => {
                        self.mostrar_qr_wa = true;
                        self.estado_conexion = EstadoConexion::CodigoVinculacion;
                        self.codigo_vinculacion =
                            v["code"].as_str().unwrap_or("").to_string();
                        self.modo = Modo::Normal;
                    }
                    "online" => {
                        self.mostrar_qr_wa = false;
                        self.estado_conexion = EstadoConexion::EnLinea;
                        self.qr_filas.clear();
                        self.codigo_vinculacion.clear();
                        if let Some(p) = v["phone"].as_str() {
                            self.telefono_propio = p.to_string();
                        }
                        if let Some(n) = v["name"].as_str() {
                            self.nombre_propio = n.to_string();
                        }
                    }
                    _ => {
                        if !self.cuenta_tg.en_linea() {
                            self.estado_conexion = EstadoConexion::Desconectado;
                        }
                    }
                }
                if let Some(m) = v["message"].as_str().filter(|s| !s.is_empty()) {
                    self.mostrar_toast(m);
                }
            }
            "qr" => {
                self.mostrar_qr_wa = true;
                self.estado_conexion = EstadoConexion::EsperandoQR;
                if self.modo == Modo::Cuentas {
                    self.modo = Modo::Normal;
                }
                if let Some(arr) = v["rows"].as_array() {
                    self.qr_filas = arr
                        .iter()
                        .filter_map(|x| x.as_str().map(String::from))
                        .collect();
                }
            }
            "chats" => {
                if let Some(arr) = v["chats"].as_array() {
                    self.chats = arr.iter().map(parsear_chat).collect();
                    if self.chat_activo.is_none() {
                        if let Some(primero) = self.chats.iter().find(|c| !c.archivado).or_else(|| self.chats.first()) {
                            let jid = primero.jid.clone();
                            self.seleccionar_chat(jid);
                        }
                    }
                }
            }
            "messages" => {
                let jid = v["chat_jid"].as_str().unwrap_or("").to_string();
                if let Some(arr) = v["messages"].as_array() {
                    let lista: Vec<Mensaje> = arr.iter().map(parsear_mensaje).collect();
                    let sin_leer: Vec<String> = lista
                        .iter()
                        .filter(|m| !m.saliente && !m.leido)
                        .map(|m| m.id.clone())
                        .collect();
                    self.mensajes.insert(jid.clone(), lista);
                    if self.chat_activo.as_deref() == Some(jid.as_str()) {
                        self.solicitar_miniaturas_chat(&jid);
                        if !sin_leer.is_empty() {
                            if self.esta_leyendo_activamente()
                                && matches!(self.modo, Modo::Normal | Modo::SeleccionMensaje)
                            {
                                self.confirmar_lectura_chat_actual();
                            } else {
                                let entry = self.pendientes_leer.entry(jid).or_default();
                                for id in sin_leer {
                                    if !entry.contains(&id) {
                                        entry.push(id);
                                    }
                                }
                            }
                        }
                    }
                }
            }
            "message" => {
                let m = parsear_mensaje(&v["msg"]);
                let jid = m.chat_jid.clone();
                let es_entrante = !m.saliente;
                let es_activo = self.chat_activo.as_deref() == Some(jid.as_str());
                let leyendo_ahora = es_activo
                    && self.esta_leyendo_activamente()
                    && matches!(self.modo, Modo::Normal | Modo::SeleccionMensaje);

                let lista = self.mensajes.entry(jid.clone()).or_default();
                if let Some(existente) = lista.iter_mut().find(|x| x.id == m.id) {
                    *existente = m.clone();
                } else {
                    lista.push(m.clone());
                }

                // Notificar en macOS si es de otro chat O si dejaste este chat abierto sin estar mirándolo!
                if es_entrante && !leyendo_ahora && self.config.notificaciones {
                    let nombre = self
                        .chats
                        .iter()
                        .find(|c| c.jid == jid)
                        .map(|c| c.nombre.clone())
                        .unwrap_or_else(|| m.remitente_nombre.clone());
                    let cuerpo = if !m.texto.is_empty() {
                        m.texto.clone()
                    } else if let Some(med) = &m.media {
                        etiqueta_media_corta(&med.tipo).to_string()
                    } else {
                        "Nuevo mensaje".to_string()
                    };
                    notificar_escritorio(&nombre, &cuerpo);
                }

                if es_activo {
                    if es_entrante {
                        if leyendo_ahora {
                            self.confirmar_lectura_chat_actual();
                        } else {
                            let entry = self.pendientes_leer.entry(jid.clone()).or_default();
                            if !entry.contains(&m.id) {
                                entry.push(m.id.clone());
                            }
                        }
                    }
                    self.solicitar_miniaturas_chat(&jid);
                }
            }
            "receipt" => {
                let jid = v["chat_jid"].as_str().unwrap_or("");
                let leido = v["read"].as_bool().unwrap_or(false);
                if let (Some(ids), Some(lista)) =
                    (v["msg_ids"].as_array(), self.mensajes.get_mut(jid))
                {
                    let set: HashSet<&str> = ids.iter().filter_map(|x| x.as_str()).collect();
                    for m in lista.iter_mut() {
                        if set.contains(m.id.as_str()) {
                            m.entregado = true;
                            if leido {
                                m.leido = true;
                            }
                        }
                    }
                }
            }
            "presence" => {
                let jid = v["chat_jid"].as_str().unwrap_or("");
                let online = v["online"].as_bool().unwrap_or(false);
                let last_seen = v["last_seen"].as_i64().unwrap_or(0);
                if let Some(c) = self.chats.iter_mut().find(|c| c.jid == jid) {
                    c.en_linea = online;
                    if last_seen > 0 {
                        c.ultima_vez = last_seen;
                    }
                }
            }
            "typing" => {
                let jid = v["chat_jid"].as_str().unwrap_or("");
                let st = v["typing_state"].as_str().unwrap_or("paused");
                if let Some(c) = self.chats.iter_mut().find(|c| c.jid == jid) {
                    c.escribiendo = if st == "paused" {
                        String::new()
                    } else {
                        st.to_string()
                    };
                }
            }
            "media_ready" => {
                let jid = v["chat_jid"].as_str().unwrap_or("");
                let msg_id = v["msg_id"].as_str().unwrap_or("");
                let path = v["path"].as_str().unwrap_or("").to_string();
                let dur = v["duration_sec"].as_u64().unwrap_or(0) as u32;
                let mut kind = String::new();
                if let Some(lista) = self.mensajes.get_mut(jid) {
                    if let Some(m) = lista.iter_mut().find(|m| m.id == msg_id) {
                        if let Some(med) = m.media.as_mut() {
                            med.ruta = path.clone();
                            med.descargado = true;
                            med.descargando = false;
                            if dur > 0 {
                                med.duracion_seg = dur;
                            }
                            kind = med.tipo.clone();
                        }
                    }
                }
                if !path.is_empty() && matches!(kind.as_str(), "image" | "sticker" | "video" | "ptv") {
                    let clave = format!("thumb:{msg_id}");
                    let (w, h) = if kind == "sticker" { (18, 14) } else { (28, 16) };
                    self.imagenes_pedidas.insert(clave.clone());
                    decodificar_imagen_async(clave, path.clone(), w, h, self.tx.clone());
                }
                // Si el usuario hizo clic / Enter en un audio/video/imagen que aún descargaba, abrir/reproducir automáticamente
                if let Some((r_jid, r_mid)) = self.reproducir_pendiente.clone() {
                    if r_jid == jid && r_mid == msg_id && !path.is_empty() {
                        self.reproducir_pendiente = None;
                        let msg_opt = self
                            .mensajes
                            .get(jid)
                            .and_then(|v| v.iter().find(|m| m.id == msg_id))
                            .cloned();
                        let remitente = msg_opt
                            .as_ref()
                            .map(|m| {
                                if m.saliente {
                                    "Tú".to_string()
                                } else {
                                    m.remitente_nombre.clone()
                                }
                            })
                            .unwrap_or_default();
                        let hora = msg_opt
                            .as_ref()
                            .map(|m| formato_hora_min(m.timestamp))
                            .unwrap_or_default();
                        let caption = msg_opt.as_ref().map(|m| m.texto.clone()).unwrap_or_default();
                        match kind.as_str() {
                            "audio" => {
                                self.audio.reproducir_o_pausar(msg_id, &path, dur);
                            }
                            "video" | "ptv" => {
                                let titulo = if kind == "ptv" { "Videonota" } else { "Video" };
                                self.audio.detener();
                                self.video_pendiente = Some(MetaVisor {
                                    ruta: path.clone(),
                                    titulo: titulo.into(),
                                    tipo: kind.clone(),
                                    remitente,
                                    hora,
                                    caption,
                                });
                            }
                            "image" | "sticker" => {
                                let titulo = if kind == "sticker" { "Sticker" } else { "Foto" };
                                self.visor_hd_pendiente = Some(MetaVisor {
                                    ruta: path.clone(),
                                    titulo: titulo.into(),
                                    tipo: kind.clone(),
                                    remitente,
                                    hora,
                                    caption,
                                });
                            }
                            _ => {
                                abrir_en_sistema(&path);
                            }
                        }
                    }
                }
                // Si el usuario pidió copiar este adjunto mientras descargaba, copiar ahora automáticamente
                if let Some((p_jid, p_mid, solo_ruta)) = self.copiar_pendiente.clone() {
                    if p_jid == jid && p_mid == msg_id && !path.is_empty() {
                        self.copiar_pendiente = None;
                        if solo_ruta {
                            copiar_ruta_async(path, self.tx.clone());
                        } else {
                            copiar_media_async(path, kind, self.tx.clone());
                        }
                    }
                }
            }
            "error" => {
                if let Some(m) = v["message"].as_str() {
                    self.mostrar_toast(m);
                }
            }
            _ => {}
        }
    }

    pub fn manejar_tecla(&mut self, k: KeyEvent) {
        self.registrar_interaccion_en_chat();
        let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
        let alt = k.modifiers.contains(KeyModifiers::ALT);

        // Atajos globales siempre disponibles
        if ctrl && k.code == KeyCode::Char('q') {
            self.salir = true;
            return;
        }
        if k.code == KeyCode::F(2) {
            self.config.tema = self.config.tema.siguiente();
            guardar_config(&self.config);
            self.mostrar_toast(format!("Tema: {}", self.config.tema.nombre()));
            return;
        }
        if k.code == KeyCode::F(3) {
            self.mostrar_qr_wa = false;
            self.modo = if self.modo == Modo::Cuentas {
                Modo::Normal
            } else {
                Modo::Cuentas
            };
            return;
        }
        if k.code == KeyCode::F(1) {
            self.modo = if self.modo == Modo::Ayuda {
                Modo::Normal
            } else {
                Modo::Ayuda
            };
            return;
        }

        // Pantalla QR de WhatsApp: permitir vincular por número de teléfono o volver a Cuentas
        if self.mostrar_qr_wa
            && matches!(
                self.estado_conexion,
                EstadoConexion::EsperandoQR | EstadoConexion::CodigoVinculacion
            )
            && self.modo == Modo::Normal
        {
            match k.code {
                KeyCode::Char('p') | KeyCode::Char('P') => {
                    self.modo = Modo::VincularTelefono;
                    self.telefono_input.clear();
                }
                KeyCode::Esc => {
                    self.mostrar_qr_wa = false;
                    if self.cuenta_tg.en_linea() {
                        self.estado_conexion = EstadoConexion::EnLinea;
                    } else {
                        self.modo = Modo::Cuentas;
                    }
                }
                _ => {}
            }
            return;
        }

        match self.modo {
            Modo::Ayuda => {
                if matches!(k.code, KeyCode::Esc | KeyCode::Enter | KeyCode::Char('q') | KeyCode::Char('?')) {
                    self.modo = Modo::Normal;
                }
            }
            Modo::Cuentas => self.tecla_cuentas(k),
            Modo::LoginTelegram => self.tecla_login_telegram(k),
            Modo::VincularTelefono => self.tecla_vincular_telefono(k),
            Modo::VisorImagen => self.tecla_visor_imagen(k),
            Modo::GrabarVoz => self.tecla_grabar_voz(k),
            Modo::Reaccionar => self.tecla_reaccionar(k),
            Modo::SelectorArchivo => self.tecla_selector_archivo(k),
            Modo::BuscarChat => self.tecla_buscar_chat(k),
            Modo::Sidebar => self.tecla_sidebar(k, ctrl),
            Modo::SeleccionMensaje => self.tecla_seleccion_mensaje(k, ctrl, alt),
            Modo::Normal => self.tecla_normal(k, ctrl, alt),
        }
    }

    fn abrir_login_telegram(&mut self) {
        // Pre-cargar api_id / api_hash guardados o desde variables de entorno
        if self.tg_api_id.is_empty() || self.tg_api_hash.is_empty() {
            let cfg_path = data_dir().join("tg_config.json");
            if let Ok(raw) = fs::read_to_string(&cfg_path) {
                if let Ok(v) = serde_json::from_str::<Value>(&raw) {
                    if self.tg_api_id.is_empty() {
                        if let Some(id) = v["api_id"].as_i64().filter(|&n| n > 0) {
                            self.tg_api_id = id.to_string();
                        }
                    }
                    if self.tg_api_hash.is_empty() {
                        if let Some(h) = v["api_hash"].as_str() {
                            self.tg_api_hash = h.to_string();
                        }
                    }
                    if self.tg_telefono.is_empty() {
                        if let Some(ph) = v["phone"].as_str() {
                            self.tg_telefono = ph.to_string();
                        }
                    }
                }
            }
            if self.tg_api_id.is_empty() {
                if let Ok(v) = std::env::var("TERMI_CHAT_TG_API_ID") {
                    self.tg_api_id = v;
                }
            }
            if self.tg_api_hash.is_empty() {
                if let Ok(v) = std::env::var("TERMI_CHAT_TG_API_HASH") {
                    self.tg_api_hash = v;
                }
            }
        }
        self.tg_paso = PasoLoginTg::Credenciales;
        self.tg_campo = if self.tg_api_id.is_empty() {
            0
        } else if self.tg_api_hash.is_empty() {
            1
        } else {
            2
        };
        self.modo = Modo::LoginTelegram;
    }

    fn tecla_cuentas(&mut self, k: KeyEvent) {
        match k.code {
            KeyCode::Esc => {
                if self.es_demo || self.cuenta_wa.activa() || self.cuenta_tg.activa() || !self.chats.is_empty() {
                    self.modo = Modo::Normal;
                }
            }
            KeyCode::Char('1') => {
                if self.es_demo {
                    self.mostrar_toast("Modo demo: WhatsApp ya está simulado como conectado");
                    return;
                }
                if self.cuenta_wa.en_linea() {
                    self.mostrar_toast("WhatsApp ya está conectado");
                    self.modo = Modo::Normal;
                } else if let Some(p) = self.puente.as_mut() {
                    self.mostrar_qr_wa = true;
                    self.estado_conexion = EstadoConexion::EsperandoQR;
                    self.modo = Modo::Normal;
                    p.wa_conectar();
                    self.mostrar_toast("Iniciando vinculación de WhatsApp…");
                }
            }
            KeyCode::Char('2') => {
                if self.es_demo {
                    self.mostrar_toast("Modo demo: Telegram ya está simulado como conectado");
                    return;
                }
                if self.cuenta_tg.en_linea() {
                    self.mostrar_toast("Telegram ya está conectado");
                    self.modo = Modo::Normal;
                } else {
                    self.abrir_login_telegram();
                }
            }
            KeyCode::Char('w') | KeyCode::Char('W') => {
                if !self.es_demo && self.cuenta_wa.activa() {
                    if let Some(p) = self.puente.as_mut() {
                        p.wa_cerrar_sesion();
                        self.mostrar_toast("Cerrando sesión de WhatsApp…");
                    }
                }
            }
            KeyCode::Char('t') | KeyCode::Char('T') => {
                if !self.es_demo && self.cuenta_tg.activa() {
                    if let Some(p) = self.puente.as_mut() {
                        p.tg_cerrar_sesion();
                        self.mostrar_toast("Cerrando sesión de Telegram…");
                    }
                }
            }
            _ => {}
        }
    }

    fn tecla_login_telegram(&mut self, k: KeyEvent) {
        match self.tg_paso {
            PasoLoginTg::Credenciales => match k.code {
                KeyCode::Esc => self.modo = Modo::Cuentas,
                KeyCode::Tab | KeyCode::Down => {
                    self.tg_campo = (self.tg_campo + 1) % 3;
                }
                KeyCode::BackTab | KeyCode::Up => {
                    self.tg_campo = (self.tg_campo + 2) % 3;
                }
                KeyCode::Backspace => match self.tg_campo {
                    0 => {
                        self.tg_api_id.pop();
                    }
                    1 => {
                        self.tg_api_hash.pop();
                    }
                    _ => {
                        self.tg_telefono.pop();
                    }
                },
                KeyCode::Enter => {
                    if self.tg_campo < 2
                        && ((self.tg_campo == 0 && self.tg_api_hash.trim().is_empty())
                            || (self.tg_campo == 1 && self.tg_telefono.trim().is_empty()))
                    {
                        self.tg_campo += 1;
                        return;
                    }
                    let api_id: i32 = self.tg_api_id.trim().parse().unwrap_or(0);
                    let api_hash = self.tg_api_hash.trim().to_string();
                    let phone = self.tg_telefono.trim().to_string();
                    if api_id <= 0 || api_hash.len() < 10 {
                        self.mostrar_toast("Introduce un API ID y API Hash válidos de my.telegram.org");
                        return;
                    }
                    if phone.len() < 8 {
                        self.mostrar_toast("Introduce tu número con código de país (ej. +58412...)");
                        return;
                    }
                    if let Some(p) = self.puente.as_mut() {
                        p.tg_conectar(api_id, &api_hash, &phone);
                        self.mostrar_toast("Conectando con Telegram y enviando código…");
                    }
                }
                KeyCode::Char(c) if !k.modifiers.contains(KeyModifiers::CONTROL) => match self.tg_campo {
                    0 if c.is_ascii_digit() => self.tg_api_id.push(c),
                    1 if c.is_ascii_hexdigit() => self.tg_api_hash.push(c),
                    2 if c.is_ascii_digit() || c == '+' || c == ' ' => self.tg_telefono.push(c),
                    _ => {}
                },
                _ => {}
            },
            PasoLoginTg::Codigo => match k.code {
                KeyCode::Esc => self.modo = Modo::Cuentas,
                KeyCode::Backspace => {
                    self.tg_codigo.pop();
                }
                KeyCode::Enter => {
                    let code = self.tg_codigo.trim().to_string();
                    if code.len() >= 4 {
                        if let Some(p) = self.puente.as_mut() {
                            p.tg_enviar_codigo(&code);
                            self.mostrar_toast("Verificando código de Telegram…");
                        }
                    }
                }
                KeyCode::Char(c) if c.is_ascii_digit() => {
                    self.tg_codigo.push(c);
                }
                _ => {}
            },
            PasoLoginTg::Password2FA => match k.code {
                KeyCode::Esc => self.modo = Modo::Cuentas,
                KeyCode::Backspace => {
                    self.tg_password.pop();
                }
                KeyCode::Enter => {
                    if !self.tg_password.is_empty() {
                        let pass = self.tg_password.clone();
                        if let Some(p) = self.puente.as_mut() {
                            p.tg_enviar_password(&pass);
                            self.mostrar_toast("Verificando contraseña 2FA…");
                        }
                    }
                }
                KeyCode::Char(c) if !k.modifiers.contains(KeyModifiers::CONTROL) => {
                    self.tg_password.push(c);
                }
                _ => {}
            },
        }
    }

    fn tecla_vincular_telefono(&mut self, k: KeyEvent) {
        match k.code {
            KeyCode::Esc => self.modo = Modo::Normal,
            KeyCode::Backspace => {
                self.telefono_input.pop();
            }
            KeyCode::Enter => {
                let phone = self.telefono_input.trim().to_string();
                if phone.len() >= 8 {
                    if let Some(p) = self.puente.as_mut() {
                        p.vincular_telefono(&phone);
                    }
                    self.mostrar_toast("Solicitando código de vinculación…");
                }
            }
            KeyCode::Char(c) if c.is_ascii_digit() || c == '+' => {
                self.telefono_input.push(c);
            }
            _ => {}
        }
    }

    fn tecla_visor_imagen(&mut self, k: KeyEvent) {
        match k.code {
            KeyCode::Esc | KeyCode::Enter | KeyCode::Char('q') => {
                self.modo = Modo::SeleccionMensaje;
            }
            KeyCode::Char('o') | KeyCode::Char('O') => {
                if !self.visor_ruta.is_empty() {
                    abrir_en_sistema(&self.visor_ruta);
                    self.mostrar_toast("Abriendo en Vista Previa…");
                }
            }
            _ => {}
        }
    }

    fn tecla_grabar_voz(&mut self, k: KeyEvent) {
        match k.code {
            KeyCode::Esc | KeyCode::Char('c')
                if k.code == KeyCode::Esc || k.modifiers.contains(KeyModifiers::CONTROL) =>
            {
                if let Some(g) = self.grabador.take() {
                    g.detener(false);
                }
                self.modo = Modo::Normal;
                self.mostrar_toast("Grabación cancelada");
            }
            KeyCode::Enter => {
                if let Some(g) = self.grabador.take() {
                    if let Some((ruta, dur)) = g.detener(true) {
                        if let Some(jid) = self.chat_activo.clone() {
                            if let Some(p) = self.puente.as_mut() {
                                p.enviar_media(
                                    &jid,
                                    &ruta.to_string_lossy(),
                                    "audio",
                                    "",
                                    dur,
                                );
                                self.mostrar_toast(format!(
                                    "Enviando nota de voz ({})…",
                                    formato_mmss(dur as f64)
                                ));
                            } else if self.es_demo {
                                self.insertar_mensaje_demo_audio(dur);
                            }
                        }
                    } else {
                        self.mostrar_toast("Grabación demasiado corta");
                    }
                }
                self.modo = Modo::Normal;
            }
            _ => {}
        }
    }

    fn tecla_reaccionar(&mut self, k: KeyEvent) {
        match k.code {
            KeyCode::Esc => self.modo = Modo::SeleccionMensaje,
            KeyCode::Char(c) if ('1'..='8').contains(&c) => {
                let idx = (c as usize) - ('1' as usize);
                self.aplicar_reaccion(REACCIONES_RAPIDAS[idx]);
                self.modo = Modo::SeleccionMensaje;
            }
            KeyCode::Char('0') | KeyCode::Backspace => {
                self.aplicar_reaccion("");
                self.modo = Modo::SeleccionMensaje;
            }
            _ => {}
        }
    }

    fn aplicar_reaccion(&mut self, emoji: &str) {
        let (Some(jid), Some(idx)) = (self.chat_activo.clone(), self.msg_seleccionado) else {
            return;
        };
        let Some(msg_id) = self
            .mensajes
            .get(&jid)
            .and_then(|v| v.get(idx))
            .map(|m| m.id.clone())
        else {
            return;
        };
        if let Some(p) = self.puente.as_mut() {
            p.reaccionar(&jid, &msg_id, emoji);
        } else if self.es_demo {
            if let Some(m) = self.mensajes.get_mut(&jid).and_then(|v| v.get_mut(idx)) {
                m.reacciones.retain(|r| !r.mia);
                if !emoji.is_empty() {
                    m.reacciones.push(Reaccion {
                        emoji: emoji.to_string(),
                        cuenta: 1,
                        mia: true,
                    });
                }
            }
        }
    }

    fn abrir_selector_archivo(&mut self) {
        self.filtro_archivo.clear();
        self.recargar_dir_archivos();
        self.modo = Modo::SelectorArchivo;
    }

    fn recargar_dir_archivos(&mut self) {
        let mut items: Vec<(String, PathBuf, bool)> = Vec::new();
        if let Some(padre) = self.dir_archivos.parent() {
            items.push((".. (subir carpeta)".into(), padre.to_path_buf(), true));
        }
        let q = self.filtro_archivo.to_lowercase();
        if let Ok(rd) = fs::read_dir(&self.dir_archivos) {
            let mut dirs = Vec::new();
            let mut files = Vec::new();
            for entry in rd.flatten() {
                let name = entry.file_name().to_string_lossy().to_string();
                if name.starts_with('.') {
                    continue;
                }
                if !q.is_empty() && !name.to_lowercase().contains(&q) {
                    continue;
                }
                let path = entry.path();
                let is_dir = path.is_dir();
                if is_dir {
                    dirs.push((format!("📁 {name}/"), path, true));
                } else {
                    files.push((format!("📄 {name}"), path, false));
                }
            }
            dirs.sort_by(|a, b| a.0.to_lowercase().cmp(&b.0.to_lowercase()));
            files.sort_by(|a, b| a.0.to_lowercase().cmp(&b.0.to_lowercase()));
            items.extend(dirs);
            items.extend(files);
        }
        self.entradas_archivos = items;
        self.sel_archivo = 0;
    }

    fn tecla_selector_archivo(&mut self, k: KeyEvent) {
        match k.code {
            KeyCode::Esc => self.modo = Modo::Normal,
            KeyCode::Up => {
                self.sel_archivo = self.sel_archivo.saturating_sub(1);
            }
            KeyCode::Down => {
                if self.sel_archivo + 1 < self.entradas_archivos.len() {
                    self.sel_archivo += 1;
                }
            }
            KeyCode::Left => {
                if let Some(p) = self.dir_archivos.parent() {
                    self.dir_archivos = p.to_path_buf();
                    self.filtro_archivo.clear();
                    self.recargar_dir_archivos();
                }
            }
            KeyCode::Enter => {
                if let Some((_, ruta, es_dir)) = self.entradas_archivos.get(self.sel_archivo).cloned()
                {
                    if es_dir {
                        self.dir_archivos = ruta;
                        self.filtro_archivo.clear();
                        self.recargar_dir_archivos();
                    } else if let Some(jid) = self.chat_activo.clone() {
                        if let Some(p) = self.puente.as_mut() {
                            p.enviar_media(&jid, &ruta.to_string_lossy(), "", "", 0);
                            self.mostrar_toast(format!(
                                "Enviando {}…",
                                ruta.file_name().unwrap_or_default().to_string_lossy()
                            ));
                        } else {
                            self.mostrar_toast("Modo demo: archivo seleccionado");
                        }
                        self.modo = Modo::Normal;
                    }
                }
            }
            KeyCode::Backspace => {
                self.filtro_archivo.pop();
                self.recargar_dir_archivos();
            }
            KeyCode::Char(c) if !k.modifiers.contains(KeyModifiers::CONTROL) => {
                self.filtro_archivo.push(c);
                self.recargar_dir_archivos();
            }
            _ => {}
        }
    }

    fn tecla_buscar_chat(&mut self, k: KeyEvent) {
        match k.code {
            KeyCode::Esc => {
                self.filtro_chat.clear();
                self.modo = Modo::Normal;
            }
            KeyCode::Enter => {
                if let Some(c) = self.chats_filtrados().first() {
                    let jid = c.jid.clone();
                    self.seleccionar_chat(jid);
                }
                self.modo = Modo::Normal;
            }
            KeyCode::Down => self.mover_chat(1),
            KeyCode::Up => self.mover_chat(-1),
            KeyCode::Backspace => {
                self.filtro_chat.pop();
            }
            KeyCode::Char(c) if !k.modifiers.contains(KeyModifiers::CONTROL) => {
                self.filtro_chat.push(c);
            }
            _ => {}
        }
    }

    fn tecla_sidebar(&mut self, k: KeyEvent, ctrl: bool) {
        if ctrl {
            match k.code {
                KeyCode::Char('a') => {
                    self.alternar_archivados(!self.ver_archivados);
                    return;
                }
                KeyCode::Char('f') => {
                    self.modo = Modo::BuscarChat;
                    return;
                }
                KeyCode::Char('u') => {
                    self.saltar_siguiente_no_leido();
                    return;
                }
                KeyCode::Char('l') => {
                    self.config.mostrar_sidebar = false;
                    guardar_config(&self.config);
                    self.modo = Modo::Normal;
                    return;
                }
                _ => return,
            }
        }
        match k.code {
            KeyCode::Tab | KeyCode::Enter | KeyCode::Esc => {
                self.modo = Modo::Normal;
                self.confirmar_lectura_chat_actual();
            }
            KeyCode::Up | KeyCode::Char('k') => self.mover_chat(-1),
            KeyCode::Down | KeyCode::Char('j') => self.mover_chat(1),
            KeyCode::Left => self.alternar_archivados(false),
            KeyCode::Right => self.alternar_archivados(true),
            KeyCode::Char('/') => self.modo = Modo::BuscarChat,
            KeyCode::Char('p') => {
                let sig = self.filtro_plataforma.siguiente();
                self.cambiar_filtro_plataforma(sig);
            }
            KeyCode::Char('r') => {
                if let Some(jid) = self.chat_activo.clone() {
                    if self.marcar_chat_leido(&jid) {
                        self.mostrar_toast("Chat marcado como leído");
                    } else {
                        self.mostrar_toast("Este chat ya estaba leído");
                    }
                }
            }
            KeyCode::Char('R') => self.marcar_todos_leidos(),
            KeyCode::Char('a') => self.archivar_chat_actual(),
            KeyCode::Char('?') => self.modo = Modo::Ayuda,
            _ => {}
        }
    }

    fn archivar_chat_actual(&mut self) {
        let Some(jid) = self.chat_activo.clone() else {
            return;
        };
        let mut nuevo_estado = true;
        if let Some(c) = self.chats.iter_mut().find(|c| c.jid == jid) {
            c.archivado = !c.archivado;
            nuevo_estado = c.archivado;
        }
        if let Some(p) = self.puente.as_mut() {
            p.archivar(&jid, nuevo_estado);
        }
        self.mostrar_toast(if nuevo_estado {
            "Chat archivado"
        } else {
            "Chat desarchivado"
        });
        if let Some(sig) = self.chats_filtrados().first().map(|c| c.jid.clone()) {
            self.seleccionar_chat(sig);
        }
    }

    pub fn esta_msg_seleccionado(&self, idx: usize) -> bool {
        self.msg_seleccionado == Some(idx) || self.msgs_seleccionados.contains(&idx)
    }

    pub fn cantidad_seleccionados(&self) -> usize {
        if !self.msgs_seleccionados.is_empty() {
            self.msgs_seleccionados.len()
        } else if self.msg_seleccionado.is_some() {
            1
        } else {
            0
        }
    }

    pub fn copiar_seleccion_actual(&mut self, solo_ruta: bool) {
        if self.msgs_seleccionados.len() > 1 {
            self.copiar_multiples(solo_ruta);
        } else if let Some(idx) = self.msg_seleccionado {
            self.copiar_mensaje(idx, solo_ruta);
        }
    }

    fn copiar_multiples(&mut self, solo_texto: bool) {
        let indices: Vec<usize> = self.msgs_seleccionados.iter().copied().collect();
        let lista = self.mensajes_actuales().to_vec();
        let mut lineas: Vec<String> = Vec::new();
        let mut rutas: Vec<String> = Vec::new();
        let mut faltantes = 0usize;

        for idx in &indices {
            let Some(m) = lista.get(*idx) else {
                continue;
            };
            let hora = formato_hora_min(m.timestamp);
            let autor = if m.saliente {
                "Tú"
            } else {
                &m.remitente_nombre
            };

            if let Some(med) = &m.media {
                if med.descargado && !med.ruta.is_empty() {
                    let abs = std::fs::canonicalize(&med.ruta)
                        .map(|p| p.to_string_lossy().to_string())
                        .unwrap_or_else(|_| med.ruta.clone());
                    rutas.push(abs.clone());
                    let etiq = etiqueta_media_corta(&med.tipo);
                    if !m.texto.is_empty() {
                        lineas.push(format!("[{hora}] {autor}: {etiq} ({abs}) — {}", m.texto));
                    } else {
                        lineas.push(format!("[{hora}] {autor}: {etiq} ({abs})"));
                    }
                } else {
                    faltantes += 1;
                    if let Some(p) = self.puente.as_mut() {
                        p.descargar_media(&m.chat_jid, &m.id);
                    }
                    let etiq = etiqueta_media_corta(&med.tipo);
                    lineas.push(format!("[{hora}] {autor}: {etiq} [descargando…]"));
                }
            } else if !m.texto.is_empty() {
                lineas.push(format!("[{hora}] {autor}: {}", m.texto));
            }
        }

        if lineas.is_empty() {
            self.mostrar_toast("Nada que copiar en la selección");
            return;
        }

        let compilado = lineas.join("\n");
        let total = indices.len();
        if solo_texto {
            copiar_texto_async(compilado, self.tx.clone());
        } else {
            copiar_lote_async(compilado, rutas, total, self.tx.clone());
        }

        if faltantes > 0 {
            self.mostrar_toast(format!(
                "Copiado ({faltantes} adjuntos aún descargándose; vuelve a pulsar ^Y en un momento)"
            ));
        }
    }

    pub fn copiar_mensaje(&mut self, idx: usize, solo_ruta: bool) {
        let Some(m) = self.mensajes_actuales().get(idx).cloned() else {
            return;
        };
        if let Some(med) = m.media {
            if !med.descargado || med.ruta.is_empty() {
                if let Some(p) = self.puente.as_mut() {
                    self.copiar_pendiente = Some((m.chat_jid.clone(), m.id.clone(), solo_ruta));
                    p.descargar_media(&m.chat_jid, &m.id);
                    if let Some(lista) = self.mensajes.get_mut(&m.chat_jid) {
                        if let Some(orig) = lista.iter_mut().find(|x| x.id == m.id) {
                            if let Some(md) = orig.media.as_mut() {
                                md.descargando = true;
                            }
                        }
                    }
                    self.mostrar_toast("Descargando archivo para copiar al portapapeles…");
                } else if self.es_demo {
                    let msg = if !m.texto.is_empty() {
                        m.texto
                    } else {
                        format!("[Demo: {}]", etiqueta_media_corta(&med.tipo))
                    };
                    copiar_texto_async(msg, self.tx.clone());
                }
                return;
            }
            if solo_ruta {
                copiar_ruta_async(med.ruta, self.tx.clone());
            } else {
                copiar_media_async(med.ruta, med.tipo, self.tx.clone());
            }
        } else if !m.texto.is_empty() {
            copiar_texto_async(m.texto, self.tx.clone());
        } else {
            self.mostrar_toast("Mensaje vacío");
        }
    }

    fn tecla_seleccion_mensaje(&mut self, k: KeyEvent, ctrl: bool, alt: bool) {
        let total = self.mensajes_actuales().len();
        if total == 0 {
            self.modo = Modo::Normal;
            return;
        }
        let cur = self.msg_seleccionado.unwrap_or(total - 1);
        let shift = k.modifiers.contains(KeyModifiers::SHIFT);

        if ctrl {
            match k.code {
                KeyCode::Char('y') => {
                    self.copiar_seleccion_actual(false);
                    return;
                }
                KeyCode::Char('k') => {
                    self.copiar_seleccion_actual(true);
                    return;
                }
                KeyCode::Char(' ') => {
                    if self.msgs_seleccionados.contains(&cur) {
                        self.msgs_seleccionados.remove(&cur);
                    } else {
                        self.msgs_seleccionados.insert(cur);
                    }
                    return;
                }
                KeyCode::Char('e') => {
                    self.modo = Modo::Reaccionar;
                    return;
                }
                KeyCode::Char('o') => {
                    if let Some(ruta) = self
                        .mensajes_actuales()
                        .get(cur)
                        .and_then(|m| m.media.as_ref())
                        .filter(|med| med.descargado && !med.ruta.is_empty())
                        .map(|med| med.ruta.clone())
                    {
                        abrir_en_sistema(&ruta);
                        self.mostrar_toast("Abriendo en aplicación del sistema…");
                    }
                    return;
                }
                KeyCode::Char('s') => {
                    let vel = self.audio.ciclar_velocidad();
                    self.mostrar_toast(format!("Velocidad de audio: {vel:.1}x"));
                    return;
                }
                KeyCode::Char('d') => {
                    if let Some(jid) = self.chat_activo.clone() {
                        if let Some(m) = self.mensajes_actuales().get(cur).cloned() {
                            if m.saliente {
                                if let Some(p) = self.puente.as_mut() {
                                    p.borrar(&jid, &m.id);
                                    self.mostrar_toast("Mensaje eliminado");
                                }
                                self.msg_seleccionado = None;
                                self.modo = Modo::Normal;
                            } else {
                                self.mostrar_toast("Solo puedes eliminar tus propios mensajes");
                            }
                        }
                    }
                    return;
                }
                KeyCode::Char('j') => {
                    self.insertar_char('\n');
                    return;
                }
                KeyCode::Char('a') => {
                    self.msg_seleccionado = None;
                    self.modo = Modo::Sidebar;
                    self.alternar_archivados(!self.ver_archivados);
                    return;
                }
                KeyCode::Char('c') => {
                    self.msg_seleccionado = None;
                    self.msgs_seleccionados.clear();
                    self.entrada.clear();
                    self.cursor_entrada = 0;
                    self.modo = Modo::Normal;
                    return;
                }
                _ => return,
            }
        }

        if alt {
            match k.code {
                KeyCode::Char('c') => {
                    self.copiar_seleccion_actual(false);
                    return;
                }
                KeyCode::Char('p') => {
                    self.copiar_seleccion_actual(true);
                    return;
                }
                KeyCode::Char('r') => {
                    self.modo = Modo::Reaccionar;
                    return;
                }
                KeyCode::Char('v') => {
                    let vel = self.audio.ciclar_velocidad();
                    self.mostrar_toast(format!("Velocidad de audio: {vel:.1}x"));
                    return;
                }
                KeyCode::Enter => {
                    self.insertar_char('\n');
                    return;
                }
                _ => return,
            }
        }

        match k.code {
            KeyCode::Tab => {
                self.msg_seleccionado = None;
                self.msgs_seleccionados.clear();
                self.config.mostrar_sidebar = true;
                self.modo = Modo::Sidebar;
            }
            KeyCode::Esc => {
                self.msg_seleccionado = None;
                self.msgs_seleccionados.clear();
                self.scroll_mensajes = 0;
                self.modo = Modo::Normal;
            }
            KeyCode::Up => {
                let nuevo = cur.saturating_sub(1);
                if shift {
                    self.msgs_seleccionados.insert(cur);
                    self.msgs_seleccionados.insert(nuevo);
                } else {
                    self.msgs_seleccionados.clear();
                }
                self.msg_seleccionado = Some(nuevo);
                self.auto_centrar_seleccion = true;
            }
            KeyCode::Down => {
                if shift {
                    let nuevo = (cur + 1).min(total - 1);
                    self.msgs_seleccionados.insert(cur);
                    self.msgs_seleccionados.insert(nuevo);
                    self.msg_seleccionado = Some(nuevo);
                    self.auto_centrar_seleccion = true;
                } else if cur + 1 < total {
                    self.msgs_seleccionados.clear();
                    self.msg_seleccionado = Some(cur + 1);
                    self.auto_centrar_seleccion = true;
                } else {
                    self.msg_seleccionado = None;
                    self.msgs_seleccionados.clear();
                    self.scroll_mensajes = 0;
                    self.modo = Modo::Normal;
                }
            }
            KeyCode::Enter => {
                if !self.entrada.trim().is_empty() {
                    self.enviar_entrada();
                } else {
                    self.accion_principal_mensaje(cur);
                }
            }
            KeyCode::Backspace => self.borrar_char_atras(),
            KeyCode::Delete => self.borrar_char_adelante(),
            KeyCode::Left => {
                if !self.entrada.is_empty() {
                    self.cursor_entrada = self.cursor_entrada.saturating_sub(1);
                } else {
                    self.audio.buscar_rel(-5.0);
                }
            }
            KeyCode::Right => {
                if !self.entrada.is_empty() {
                    let len = self.entrada.chars().count();
                    if self.cursor_entrada < len {
                        self.cursor_entrada += 1;
                    }
                } else {
                    self.audio.buscar_rel(5.0);
                }
            }
            KeyCode::Home => self.cursor_entrada = 0,
            KeyCode::End => self.cursor_entrada = self.entrada.chars().count(),
            // Cualquier texto que escribas sobre un mensaje seleccionado contesta directamente a ese mensaje!
            KeyCode::Char(c) => {
                self.insertar_char(c);
            }
            _ => {}
        }
    }

    fn auto_avanzar_nota_voz(&mut self, terminado_id: &str) {
        let Some(jid) = self.chat_activo.clone() else {
            return;
        };
        let Some(lista) = self.mensajes.get(&jid) else {
            return;
        };
        let Some(pos) = lista.iter().position(|m| m.id == terminado_id) else {
            return;
        };
        let remitente = lista[pos].remitente_jid.clone();
        let saliente = lista[pos].saliente;
        if let Some(sig) = lista.get(pos + 1).cloned() {
            if sig.saliente == saliente && sig.remitente_jid == remitente {
                if let Some(med) = sig.media {
                    if med.tipo == "audio" && med.descargado && !med.ruta.is_empty() {
                        self.audio
                            .reproducir_o_pausar(&sig.id, &med.ruta, med.duracion_seg);
                    }
                }
            }
        }
    }

    pub fn accion_principal_mensaje(&mut self, idx: usize) {
        let Some(m) = self.mensajes_actuales().get(idx).cloned() else {
            return;
        };
        let Some(med) = m.media else {
            // Si es texto, responder directamente
            self.respondiendo_a = Some(m);
            self.msg_seleccionado = None;
            self.modo = Modo::Normal;
            return;
        };

        if !med.descargado || med.ruta.is_empty() {
            if let Some(p) = self.puente.as_mut() {
                self.reproducir_pendiente = Some((m.chat_jid.clone(), m.id.clone()));
                p.descargar_media(&m.chat_jid, &m.id);
                if let Some(lista) = self.mensajes.get_mut(&m.chat_jid) {
                    if let Some(orig) = lista.iter_mut().find(|x| x.id == m.id) {
                        if let Some(md) = orig.media.as_mut() {
                            md.descargando = true;
                        }
                    }
                }
                self.mostrar_toast("Descargando contenido…");
            }
            return;
        }

        let remitente = if m.saliente {
            "Tú".to_string()
        } else {
            m.remitente_nombre.clone()
        };
        let hora = formato_hora_min(m.timestamp);
        let caption = m.texto.clone();

        match med.tipo.as_str() {
            "audio" => {
                self.audio.reproducir_o_pausar(&m.id, &med.ruta, med.duracion_seg);
            }
            "image" | "sticker" => {
                let titulo = if med.tipo == "sticker" {
                    "Sticker".to_string()
                } else if !med.archivo.is_empty() {
                    med.archivo.clone()
                } else {
                    "Foto".to_string()
                };
                self.visor_hd_pendiente = Some(MetaVisor {
                    ruta: med.ruta,
                    titulo,
                    tipo: med.tipo,
                    remitente,
                    hora,
                    caption,
                });
            }
            "video" | "ptv" => {
                let titulo = if med.tipo == "ptv" {
                    "Videonota".to_string()
                } else if !med.archivo.is_empty() {
                    med.archivo.clone()
                } else {
                    "Video".to_string()
                };
                self.audio.detener();
                self.video_pendiente = Some(MetaVisor {
                    ruta: med.ruta,
                    titulo,
                    tipo: med.tipo,
                    remitente,
                    hora,
                    caption,
                });
            }
            _ => {
                abrir_en_sistema(&med.ruta);
                self.mostrar_toast("Abriendo archivo…");
            }
        }
    }

    pub fn completar_visor_hd(&mut self, ruta: String, tipo: String, accion: crate::medios::AccionVisorHd) {
        match accion {
            crate::medios::AccionVisorHd::AbrirSistema => {
                abrir_en_sistema(&ruta);
                self.mostrar_toast("Abriendo en Vista Previa…");
            }
            crate::medios::AccionVisorHd::Copiar => {
                copiar_media_async(ruta, tipo, self.tx.clone());
            }
            crate::medios::AccionVisorHd::Cerrar => {}
        }
    }

    fn tecla_normal(&mut self, k: KeyEvent, ctrl: bool, alt: bool) {
        if ctrl {
            match k.code {
                KeyCode::Char('a') => {
                    self.config.mostrar_sidebar = true;
                    self.alternar_archivados(!self.ver_archivados);
                    return;
                }
                KeyCode::Char('l') => {
                    self.config.mostrar_sidebar = !self.config.mostrar_sidebar;
                    guardar_config(&self.config);
                    return;
                }
                KeyCode::Char('y') => {
                    // Copiar rápidamente el último mensaje del chat
                    let n = self.mensajes_actuales().len();
                    if n > 0 {
                        self.copiar_mensaje(n - 1, false);
                    }
                    return;
                }
                KeyCode::Char('k') => {
                    let n = self.mensajes_actuales().len();
                    if n > 0 {
                        self.copiar_mensaje(n - 1, true);
                    }
                    return;
                }
                KeyCode::Char('f') => {
                    self.modo = Modo::BuscarChat;
                    return;
                }
                KeyCode::Char('u') => {
                    self.saltar_siguiente_no_leido();
                    return;
                }
                KeyCode::Char('g') => {
                    self.iniciar_grabacion();
                    return;
                }
                KeyCode::Char('t') => {
                    self.abrir_selector_archivo();
                    return;
                }
                KeyCode::Char('j') => {
                    self.insertar_char('\n');
                    return;
                }
                KeyCode::Char('p') => {
                    self.audio.alternar_pausa();
                    return;
                }
                KeyCode::Char('n') => {
                    self.config.notificaciones = !self.config.notificaciones;
                    guardar_config(&self.config);
                    self.mostrar_toast(if self.config.notificaciones {
                        "Notificaciones activadas"
                    } else {
                        "Notificaciones silenciadas"
                    });
                    return;
                }
                KeyCode::Char('c') => {
                    if self.respondiendo_a.is_some() {
                        self.respondiendo_a = None;
                    } else if !self.entrada.is_empty() {
                        self.entrada.clear();
                        self.cursor_entrada = 0;
                    }
                    return;
                }
                _ => return,
            }
        }

        if alt && k.code == KeyCode::Enter {
            self.insertar_char('\n');
            return;
        }

        match k.code {
            KeyCode::Tab => {
                self.config.mostrar_sidebar = true;
                self.modo = Modo::Sidebar;
            }
            KeyCode::BackTab => {
                self.config.mostrar_sidebar = true;
                self.modo = Modo::Sidebar;
            }
            KeyCode::Esc => {
                if self.respondiendo_a.is_some() {
                    self.respondiendo_a = None;
                } else if !self.filtro_chat.is_empty() {
                    self.filtro_chat.clear();
                } else if self.audio.msg_id_actual.is_some() {
                    self.audio.detener();
                }
            }
            KeyCode::Up if self.entrada.is_empty() => {
                let n = self.mensajes_actuales().len();
                if n > 0 {
                    let ultimo = n - 1;
                    self.msg_seleccionado = Some(ultimo);
                    self.msgs_seleccionados.clear();
                    if k.modifiers.contains(KeyModifiers::SHIFT) {
                        self.msgs_seleccionados.insert(ultimo);
                    }
                    self.auto_centrar_seleccion = true;
                    self.modo = Modo::SeleccionMensaje;
                }
            }
            KeyCode::PageUp => {
                self.scroll_mensajes = self.scroll_mensajes.saturating_add(10);
            }
            KeyCode::PageDown => {
                self.scroll_mensajes = self.scroll_mensajes.saturating_sub(10);
            }
            KeyCode::Enter => self.enviar_entrada(),
            KeyCode::Backspace => self.borrar_char_atras(),
            KeyCode::Delete => self.borrar_char_adelante(),
            KeyCode::Left => {
                self.cursor_entrada = self.cursor_entrada.saturating_sub(1);
            }
            KeyCode::Right => {
                let len = self.entrada.chars().count();
                if self.cursor_entrada < len {
                    self.cursor_entrada += 1;
                }
            }
            KeyCode::Home => self.cursor_entrada = 0,
            KeyCode::End => self.cursor_entrada = self.entrada.chars().count(),
            KeyCode::Char('/') if self.entrada.is_empty() => {
                self.modo = Modo::BuscarChat;
            }
            KeyCode::Char('?') if self.entrada.is_empty() => {
                self.modo = Modo::Ayuda;
            }
            KeyCode::Char(c) => {
                self.insertar_char(c);
            }
            _ => {}
        }
    }

    pub fn manejar_raton(&mut self, m: MouseEvent) {
        if matches!(m.kind, MouseEventKind::Down(_) | MouseEventKind::ScrollUp | MouseEventKind::ScrollDown) {
            self.registrar_interaccion_en_chat();
        }
        let x = m.column;
        let y = m.row;
        let dentro = |r: Rect| x >= r.x && x < r.x + r.width && y >= r.y && y < r.y + r.height;

        match m.kind {
            MouseEventKind::ScrollUp => {
                if dentro(self.area_sidebar) {
                    self.mover_chat(-1);
                } else if dentro(self.area_historial) {
                    self.auto_centrar_seleccion = false;
                    self.scroll_mensajes = self.scroll_mensajes.saturating_add(4);
                }
            }
            MouseEventKind::ScrollDown => {
                if dentro(self.area_sidebar) {
                    self.mover_chat(1);
                } else if dentro(self.area_historial) {
                    self.auto_centrar_seleccion = false;
                    self.scroll_mensajes = self.scroll_mensajes.saturating_sub(4);
                }
            }
            MouseEventKind::Down(MouseButton::Right) => {
                if let Some(hit) = self.hits_mensajes.iter().find(|h| dentro(h.rect)).cloned() {
                    if self.msgs_seleccionados.len() > 1 && self.msgs_seleccionados.contains(&hit.idx) {
                        self.copiar_seleccion_actual(false);
                    } else {
                        self.msg_seleccionado = Some(hit.idx);
                        self.msgs_seleccionados.clear();
                        self.modo = Modo::SeleccionMensaje;
                        self.copiar_mensaje(hit.idx, false);
                    }
                }
            }
            MouseEventKind::Down(MouseButton::Left) => {
                if self.modo == Modo::VisorImagen {
                    self.modo = Modo::SeleccionMensaje;
                    return;
                }
                if dentro(self.area_filtro_todos) {
                    self.cambiar_filtro_plataforma(FiltroPlataforma::Todos);
                    return;
                }
                if dentro(self.area_filtro_wa) {
                    self.cambiar_filtro_plataforma(FiltroPlataforma::WhatsApp);
                    return;
                }
                if dentro(self.area_filtro_tg) {
                    self.cambiar_filtro_plataforma(FiltroPlataforma::Telegram);
                    return;
                }
                if dentro(self.area_tab_chats) {
                    self.alternar_archivados(false);
                    return;
                }
                if dentro(self.area_tab_archivados) {
                    self.alternar_archivados(true);
                    return;
                }
                if dentro(self.area_busqueda) {
                    self.modo = Modo::BuscarChat;
                    return;
                }
                if let Some(hit) = self.hits_chats.iter().find(|h| dentro(h.rect)).cloned() {
                    self.seleccionar_chat(hit.jid);
                    self.modo = Modo::Normal;
                    self.confirmar_lectura_chat_actual();
                    return;
                }
                if let Some(hit) = self.hits_mensajes.iter().find(|h| dentro(h.rect)).cloned() {
                    if m.modifiers.contains(KeyModifiers::SHIFT) {
                        if let Some(prev) = self.msg_seleccionado {
                            self.msgs_seleccionados.insert(prev);
                        }
                        if self.msgs_seleccionados.contains(&hit.idx) {
                            self.msgs_seleccionados.remove(&hit.idx);
                        } else {
                            self.msgs_seleccionados.insert(hit.idx);
                        }
                        self.msg_seleccionado = Some(hit.idx);
                        self.modo = Modo::SeleccionMensaje;
                        return;
                    }
                    self.msgs_seleccionados.clear();
                    self.msg_seleccionado = Some(hit.idx);
                    self.modo = Modo::SeleccionMensaje;
                    // Si es audio, imagen, sticker o video -> activar directo con 1 clic!
                    let es_media = self
                        .mensajes_actuales()
                        .get(hit.idx)
                        .and_then(|msg| msg.media.as_ref())
                        .is_some();
                    if es_media {
                        self.accion_principal_mensaje(hit.idx);
                    }
                    return;
                }
                if dentro(self.area_entrada) {
                    self.msg_seleccionado = None;
                    self.modo = Modo::Normal;
                }
            }
            _ => {}
        }
    }

    fn iniciar_grabacion(&mut self) {
        if self.chat_activo.is_none() {
            return;
        }
        self.audio.detener();
        match GrabadorVoz::iniciar() {
            Ok(g) => {
                self.grabador = Some(g);
                self.modo = Modo::GrabarVoz;
            }
            Err(e) => self.mostrar_toast(e),
        }
    }

    fn insertar_char(&mut self, c: char) {
        let byte_idx = self
            .entrada
            .char_indices()
            .nth(self.cursor_entrada)
            .map(|(i, _)| i)
            .unwrap_or(self.entrada.len());
        self.entrada.insert(byte_idx, c);
        self.cursor_entrada += 1;

        if self.ultimo_typing_enviado.is_none() {
            self.ultimo_typing_enviado = Some(Instant::now());
            if let (Some(jid), Some(p)) = (self.chat_activo.clone(), self.puente.as_mut()) {
                p.escribiendo(&jid, true);
            }
        }
    }

    fn borrar_char_atras(&mut self) {
        if self.cursor_entrada == 0 {
            return;
        }
        let target = self.cursor_entrada - 1;
        if let Some((byte_idx, _)) = self.entrada.char_indices().nth(target) {
            self.entrada.remove(byte_idx);
            self.cursor_entrada -= 1;
        }
    }

    fn borrar_char_adelante(&mut self) {
        if let Some((byte_idx, _)) = self.entrada.char_indices().nth(self.cursor_entrada) {
            self.entrada.remove(byte_idx);
        }
    }

    fn enviar_entrada(&mut self) {
        let texto = self.entrada.trim().to_string();
        if texto.is_empty() {
            return;
        }
        let Some(jid) = self.chat_activo.clone() else {
            return;
        };
        let cita = self
            .msg_seleccionado
            .take()
            .and_then(|idx| self.mensajes_actuales().get(idx).cloned())
            .or_else(|| self.respondiendo_a.take());
        self.msgs_seleccionados.clear();
        self.respondiendo_a = None;
        self.modo = Modo::Normal;
        self.entrada.clear();
        self.cursor_entrada = 0;
        self.scroll_mensajes = 0;
        self.ultimo_typing_enviado = None;

        if let Some(p) = self.puente.as_mut() {
            p.escribiendo(&jid, false);
            p.enviar_texto(&jid, &texto, cita.as_ref().map(|m| m.id.as_str()));
        } else if self.es_demo {
            let nuevo = Mensaje {
                id: format!("demo-{}", ahora_unix()),
                chat_jid: jid.clone(),
                remitente_jid: "me".into(),
                remitente_nombre: "Tú".into(),
                texto: texto.clone(),
                timestamp: ahora_unix(),
                saliente: true,
                leido: true,
                entregado: true,
                editado: false,
                cita_id: cita.as_ref().map(|c| c.id.clone()).unwrap_or_default(),
                cita_remitente: cita
                    .as_ref()
                    .map(|c| {
                        if c.saliente {
                            "Tú".into()
                        } else {
                            c.remitente_nombre.clone()
                        }
                    })
                    .unwrap_or_default(),
                cita_texto: cita.as_ref().map(|c| c.texto.clone()).unwrap_or_default(),
                reacciones: Vec::new(),
                media: None,
            };
            self.mensajes.entry(jid.clone()).or_default().push(nuevo);
            if let Some(c) = self.chats.iter_mut().find(|c| c.jid == jid) {
                c.ultima_preview = texto;
                c.ultimo_ts = ahora_unix();
                c.ultimo_saliente = true;
                c.ultimo_leido = true;
            }
        }
    }

    fn mover_chat(&mut self, delta: isize) {
        let lista: Vec<String> = self
            .chats_filtrados()
            .iter()
            .map(|c| c.jid.clone())
            .collect();
        if lista.is_empty() {
            return;
        }
        let cur = self
            .chat_activo
            .as_deref()
            .and_then(|j| lista.iter().position(|x| x == j))
            .unwrap_or(0);
        let siguiente = (cur as isize + delta).rem_euclid(lista.len() as isize) as usize;
        self.seleccionar_chat(lista[siguiente].clone());
    }

    fn saltar_siguiente_no_leido(&mut self) {
        if let Some(c) = self.chats.iter().find(|c| c.no_leidos > 0) {
            let jid = c.jid.clone();
            self.seleccionar_chat(jid);
        } else {
            self.mostrar_toast("No hay chats sin leer");
        }
    }

    fn insertar_mensaje_demo_audio(&mut self, dur: u32) {
        let Some(jid) = self.chat_activo.clone() else {
            return;
        };
        let nuevo = Mensaje {
            id: format!("demo-voz-{}", ahora_unix()),
            chat_jid: jid.clone(),
            remitente_jid: "me".into(),
            remitente_nombre: "Tú".into(),
            texto: String::new(),
            timestamp: ahora_unix(),
            saliente: true,
            leido: true,
            entregado: true,
            editado: false,
            cita_id: String::new(),
            cita_remitente: String::new(),
            cita_texto: String::new(),
            reacciones: Vec::new(),
            media: Some(MediaInfo {
                tipo: "audio".into(),
                archivo: "nota.ogg".into(),
                duracion_seg: dur,
                waveform: vec![1, 3, 5, 7, 6, 4, 2, 5, 7, 5, 3, 6, 4, 2, 3, 5, 6, 4, 2, 1],
                ruta: String::new(),
                descargado: true,
                descargando: false,
            }),
        };
        self.mensajes.entry(jid).or_default().push(nuevo);
    }

    fn poblar_demo(&mut self) {
        let ahora = ahora_unix();
        self.nombre_propio = "Marcelo".into();
        self.telefono_propio = "+58 412 000 0000".into();
        self.cuenta_wa = EstadoCuenta {
            estado: "online".into(),
            etiqueta: "Marcelo".into(),
            telefono: "+58 412 000 0000".into(),
            codigo: String::new(),
        };
        self.cuenta_tg = EstadoCuenta {
            estado: "online".into(),
            etiqueta: "@marcelopcx".into(),
            telefono: "+58 412 000 0000".into(),
            codigo: String::new(),
        };

        // Generar una imagen demo Truecolor en memoria para lucir el visor inline en --demo
        let mut demo_img = Vec::with_capacity(30 * 18 * 3);
        for y in 0..18usize {
            for x in 0..30usize {
                let r = (30 + (x * 7)) as u8;
                let g = (90 + (y * 8)) as u8;
                let b = (160u8).saturating_sub((x * 3) as u8);
                demo_img.extend_from_slice(&[r, g, b]);
            }
        }
        self.imagenes.insert(
            "thumb:m4".into(),
            ImagenRgb {
                ancho: 30,
                alto: 18,
                rgb: demo_img,
            },
        );
        self.imagenes_pedidas.insert("thumb:m4".into());

        self.chats = vec![
            Chat {
                jid: "vero@s.whatsapp.net".into(),
                plataforma: "whatsapp".into(),
                nombre: "Vero ❤️".into(),
                es_grupo: false,
                fijado: true,
                silenciado: false,
                archivado: false,
                no_leidos: 0,
                ultimo_ts: ahora - 90,
                ultima_preview: "🎤 Nota de voz".into(),
                ultimo_saliente: false,
                ultimo_leido: true,
                en_linea: true,
                ultima_vez: ahora,
                escribiendo: String::new(),
            },
            Chat {
                jid: "tg:u:482190".into(),
                plataforma: "telegram".into(),
                nombre: "Sofía Mendoza".into(),
                es_grupo: false,
                fijado: true,
                silenciado: false,
                archivado: false,
                no_leidos: 2,
                ultimo_ts: ahora - 210,
                ultima_preview: "Ya subí los cambios al repo por Telegram".into(),
                ultimo_saliente: false,
                ultimo_leido: false,
                en_linea: true,
                ultima_vez: ahora,
                escribiendo: String::new(),
            },
            Chat {
                jid: "dev@g.us".into(),
                plataforma: "whatsapp".into(),
                nombre: "Proyecto Rust 🚀".into(),
                es_grupo: true,
                fijado: false,
                silenciado: false,
                archivado: false,
                no_leidos: 3,
                ultimo_ts: ahora - 360,
                ultima_preview: "Andrés: brutal cómo quedó ratatui!".into(),
                ultimo_saliente: false,
                ultimo_leido: false,
                en_linea: false,
                ultima_vez: 0,
                escribiendo: "composing".into(),
            },
            Chat {
                jid: "tg:ch:1009988".into(),
                plataforma: "telegram".into(),
                nombre: "Rust News Channel".into(),
                es_grupo: true,
                fijado: false,
                silenciado: true,
                archivado: false,
                no_leidos: 1,
                ultimo_ts: ahora - 1400,
                ultima_preview: "Ratatui 0.29 + Kitty Graphics Protocol".into(),
                ultimo_saliente: false,
                ultimo_leido: false,
                en_linea: false,
                ultima_vez: 0,
                escribiendo: String::new(),
            },
            Chat {
                jid: "andres@s.whatsapp.net".into(),
                plataforma: "whatsapp".into(),
                nombre: "Andrés Arriaga".into(),
                es_grupo: false,
                fijado: false,
                silenciado: false,
                archivado: false,
                no_leidos: 1,
                ultimo_ts: ahora - 2400,
                ultima_preview: "📷 Foto · captura nueva".into(),
                ultimo_saliente: false,
                ultimo_leido: false,
                en_linea: false,
                ultima_vez: ahora - 600,
                escribiendo: String::new(),
            },
            Chat {
                jid: "familia@g.us".into(),
                plataforma: "whatsapp".into(),
                nombre: "Familia".into(),
                es_grupo: true,
                fijado: false,
                silenciado: true,
                archivado: false,
                no_leidos: 0,
                ultimo_ts: ahora - 90000,
                ultima_preview: "Nos vemos el domingo!".into(),
                ultimo_saliente: true,
                ultimo_leido: true,
                en_linea: false,
                ultima_vez: 0,
                escribiendo: String::new(),
            },
            Chat {
                jid: "archivo1@s.whatsapp.net".into(),
                plataforma: "whatsapp".into(),
                nombre: "Facturas 2025".into(),
                es_grupo: false,
                fijado: false,
                silenciado: true,
                archivado: true,
                no_leidos: 0,
                ultimo_ts: ahora - 360000,
                ultima_preview: "📄 factura-diciembre.pdf".into(),
                ultimo_saliente: false,
                ultimo_leido: true,
                en_linea: false,
                ultima_vez: 0,
                escribiendo: String::new(),
            },
            Chat {
                jid: "tg:c:55123".into(),
                plataforma: "telegram".into(),
                nombre: "Comunidad Linux".into(),
                es_grupo: true,
                fijado: false,
                silenciado: true,
                archivado: true,
                no_leidos: 0,
                ultimo_ts: ahora - 720000,
                ultima_preview: "Carlos: gracias a todos!".into(),
                ultimo_saliente: false,
                ultimo_leido: true,
                en_linea: false,
                ultima_vez: 0,
                escribiendo: String::new(),
            },
        ];

        self.mensajes.insert(
            "tg:u:482190".into(),
            vec![
                Mensaje {
                    id: "tg1".into(),
                    chat_jid: "tg:u:482190".into(),
                    remitente_jid: "tg:u:482190".into(),
                    remitente_nombre: "Sofía Mendoza".into(),
                    texto: "¿Ahora también funciona con Telegram en la misma ventana?".into(),
                    timestamp: ahora - 900,
                    saliente: false,
                    leido: true,
                    entregado: true,
                    editado: false,
                    cita_id: String::new(),
                    cita_remitente: String::new(),
                    cita_texto: String::new(),
                    reacciones: Vec::new(),
                    media: None,
                },
                Mensaje {
                    id: "tg2".into(),
                    chat_jid: "tg:u:482190".into(),
                    remitente_jid: "me".into(),
                    remitente_nombre: "Tú".into(),
                    texto: "Sí! Puedes usar solo WhatsApp, solo Telegram o los dos a la vez y filtrarlos desde la barra lateral.".into(),
                    timestamp: ahora - 480,
                    saliente: true,
                    leido: true,
                    entregado: true,
                    editado: false,
                    cita_id: "tg1".into(),
                    cita_remitente: "Sofía Mendoza".into(),
                    cita_texto: "¿Ahora también funciona con Telegram en la misma ventana?".into(),
                    reacciones: vec![Reaccion {
                        emoji: "🔥".into(),
                        cuenta: 1,
                        mia: false,
                    }],
                    media: None,
                },
                Mensaje {
                    id: "tg3".into(),
                    chat_jid: "tg:u:482190".into(),
                    remitente_jid: "tg:u:482190".into(),
                    remitente_nombre: "Sofía Mendoza".into(),
                    texto: "Ya subí los cambios al repo por Telegram".into(),
                    timestamp: ahora - 210,
                    saliente: false,
                    leido: false,
                    entregado: true,
                    editado: false,
                    cita_id: String::new(),
                    cita_remitente: String::new(),
                    cita_texto: String::new(),
                    reacciones: Vec::new(),
                    media: None,
                },
            ],
        );

        self.mensajes.insert(
            "vero@s.whatsapp.net".into(),
            vec![
                Mensaje {
                    id: "m1".into(),
                    chat_jid: "vero@s.whatsapp.net".into(),
                    remitente_jid: "vero@s.whatsapp.net".into(),
                    remitente_nombre: "Vero ❤️".into(),
                    texto: "Hola mi amor! Ya probaste el nuevo cliente de WhatsApp en la terminal?".into(),
                    timestamp: ahora - 95000,
                    saliente: false,
                    leido: true,
                    entregado: true,
                    editado: false,
                    cita_id: String::new(),
                    cita_remitente: String::new(),
                    cita_texto: String::new(),
                    reacciones: vec![Reaccion {
                        emoji: "❤️".into(),
                        cuenta: 1,
                        mia: true,
                    }],
                    media: None,
                },
                Mensaje {
                    id: "m2".into(),
                    chat_jid: "vero@s.whatsapp.net".into(),
                    remitente_jid: "me".into(),
                    remitente_nombre: "Tú".into(),
                    texto: "Sí!! Lo reescribimos en Rust con ratatui y ahora tiene burbujas reales, notas de voz y fotos inline 🚀".into(),
                    timestamp: ahora - 1200,
                    saliente: true,
                    leido: true,
                    entregado: true,
                    editado: false,
                    cita_id: "m1".into(),
                    cita_remitente: "Vero ❤️".into(),
                    cita_texto: "Hola mi amor! Ya probaste el nuevo cliente...".into(),
                    reacciones: vec![Reaccion {
                        emoji: "🔥".into(),
                        cuenta: 1,
                        mia: false,
                    }],
                    media: None,
                },
                Mensaje {
                    id: "m3".into(),
                    chat_jid: "vero@s.whatsapp.net".into(),
                    remitente_jid: "vero@s.whatsapp.net".into(),
                    remitente_nombre: "Vero ❤️".into(),
                    texto: String::new(),
                    timestamp: ahora - 420,
                    saliente: false,
                    leido: true,
                    entregado: true,
                    editado: false,
                    cita_id: String::new(),
                    cita_remitente: String::new(),
                    cita_texto: String::new(),
                    reacciones: Vec::new(),
                    media: Some(MediaInfo {
                        tipo: "audio".into(),
                        archivo: "voz.ogg".into(),
                        duracion_seg: 18,
                        waveform: vec![1, 4, 6, 7, 5, 2, 3, 6, 7, 6, 3, 1, 4, 6, 5, 3, 5, 7, 4, 2],
                        ruta: String::new(),
                        descargado: true,
                        descargando: false,
                    }),
                },
                Mensaje {
                    id: "m4".into(),
                    chat_jid: "vero@s.whatsapp.net".into(),
                    remitente_jid: "me".into(),
                    remitente_nombre: "Tú".into(),
                    texto: "Mira cómo se ve una foto directamente dentro de la burbuja 😍".into(),
                    timestamp: ahora - 180,
                    saliente: true,
                    leido: true,
                    entregado: true,
                    editado: false,
                    cita_id: String::new(),
                    cita_remitente: String::new(),
                    cita_texto: String::new(),
                    reacciones: vec![Reaccion {
                        emoji: "😍".into(),
                        cuenta: 1,
                        mia: false,
                    }],
                    media: Some(MediaInfo {
                        tipo: "image".into(),
                        archivo: "atardecer.png".into(),
                        duracion_seg: 0,
                        waveform: Vec::new(),
                        ruta: String::new(),
                        descargado: true,
                        descargando: false,
                    }),
                },
            ],
        );

        self.chat_activo = Some("vero@s.whatsapp.net".into());
    }
}

pub fn etiqueta_media_corta(tipo: &str) -> &'static str {
    match tipo {
        "audio" => "🎤 Nota de voz",
        "image" => "📷 Foto",
        "sticker" => "🏷 Sticker",
        "video" => "🎬 Video",
        "ptv" => "◎ Videonota",
        _ => "📄 Archivo",
    }
}

fn parsear_chat(v: &Value) -> Chat {
    let jid = v["jid"].as_str().unwrap_or("").to_string();
    let plataforma = v["platform"]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(String::from)
        .unwrap_or_else(|| {
            if jid.starts_with("tg:") {
                "telegram".into()
            } else {
                "whatsapp".into()
            }
        });
    Chat {
        jid,
        plataforma,
        nombre: v["name"].as_str().unwrap_or("Sin nombre").to_string(),
        es_grupo: v["is_group"].as_bool().unwrap_or(false),
        fijado: v["is_pinned"].as_bool().unwrap_or(false),
        silenciado: v["is_muted"].as_bool().unwrap_or(false),
        archivado: v["is_archived"].as_bool().unwrap_or(false),
        no_leidos: v["unread"].as_u64().unwrap_or(0) as usize,
        ultimo_ts: v["last_ts"].as_i64().unwrap_or(0),
        ultima_preview: v["last_preview"].as_str().unwrap_or("").to_string(),
        ultimo_saliente: v["last_outgoing"].as_bool().unwrap_or(false),
        ultimo_leido: v["last_read"].as_bool().unwrap_or(false),
        en_linea: v["online"].as_bool().unwrap_or(false),
        ultima_vez: v["last_seen"].as_i64().unwrap_or(0),
        escribiendo: v["typing"].as_str().unwrap_or("").to_string(),
    }
}

fn parsear_mensaje(v: &Value) -> Mensaje {
    let reacciones = v["reactions"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .map(|r| Reaccion {
                    emoji: r["emoji"].as_str().unwrap_or("").to_string(),
                    cuenta: r["count"].as_u64().unwrap_or(1) as usize,
                    mia: r["mine"].as_bool().unwrap_or(false),
                })
                .collect()
        })
        .unwrap_or_default();

    let media = if v["media"].is_object() {
        let m = &v["media"];
        let waveform = m["waveform"]
            .as_array()
            .map(|arr| {
                arr.iter()
                    .filter_map(|x| x.as_u64().map(|n| n.min(7) as u8))
                    .collect()
            })
            .unwrap_or_default();
        Some(MediaInfo {
            tipo: m["kind"].as_str().unwrap_or("document").to_string(),
            archivo: m["filename"].as_str().unwrap_or("").to_string(),
            duracion_seg: m["duration_sec"].as_u64().unwrap_or(0) as u32,
            waveform,
            ruta: m["path"].as_str().unwrap_or("").to_string(),
            descargado: m["downloaded"].as_bool().unwrap_or(false),
            descargando: m["downloading"].as_bool().unwrap_or(false),
        })
    } else {
        None
    };

    Mensaje {
        id: v["id"].as_str().unwrap_or("").to_string(),
        chat_jid: v["chat_jid"].as_str().unwrap_or("").to_string(),
        remitente_jid: v["sender_jid"].as_str().unwrap_or("").to_string(),
        remitente_nombre: v["sender_name"].as_str().unwrap_or("").to_string(),
        texto: v["text"].as_str().unwrap_or("").to_string(),
        timestamp: v["timestamp"].as_i64().unwrap_or(0),
        saliente: v["outgoing"].as_bool().unwrap_or(false),
        leido: v["read"].as_bool().unwrap_or(false),
        entregado: v["delivered"].as_bool().unwrap_or(false),
        editado: v["edited"].as_bool().unwrap_or(false),
        cita_id: v["quoted_id"].as_str().unwrap_or("").to_string(),
        cita_remitente: v["quoted_sender"].as_str().unwrap_or("").to_string(),
        cita_texto: v["quoted_text"].as_str().unwrap_or("").to_string(),
        reacciones,
        media,
    }
}
