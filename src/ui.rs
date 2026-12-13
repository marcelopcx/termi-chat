use crate::{
    app::{App, HitChat, HitMensaje, REACCIONES_RAPIDAS},
    medios::imagen_a_lineas,
    tipos::*,
};
use ratatui::{
    layout::{Alignment, Constraint, Direction, Layout, Position, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, BorderType, Borders, Clear, Paragraph},
    Frame,
};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

pub fn dibujar(f: &mut Frame, app: &mut App) {
    let p = app.paleta();
    let area = f.area();

    // Fondo general Truecolor
    f.render_widget(
        Block::default().style(Style::default().bg(p.canvas).fg(p.texto)),
        area,
    );

    // Reiniciar áreas interactivas
    app.hits_chats.clear();
    app.hits_mensajes.clear();

    let filas = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1), // Top bar
            Constraint::Min(8),    // Cuerpo principal
            Constraint::Length(1), // Barra inferior de atajos
        ])
        .split(area);

    dibujar_top_bar(f, app, filas[0], &p);

    if app.mostrar_qr_wa
        && matches!(
            app.estado_conexion,
            EstadoConexion::EsperandoQR | EstadoConexion::CodigoVinculacion
        )
    {
        dibujar_pantalla_vinculacion(f, app, filas[1], &p);
    } else {
        dibujar_cuerpo(f, app, filas[1], &p);
    }

    dibujar_barra_inferior(f, app, filas[2], &p);

    // Modales superpuestos
    match app.modo {
        Modo::Cuentas => dibujar_modal_cuentas(f, app, area, &p),
        Modo::LoginTelegram => dibujar_modal_login_telegram(f, app, area, &p),
        Modo::GrabarVoz => dibujar_modal_grabacion(f, app, area, &p),
        Modo::Reaccionar => dibujar_modal_reaccion(f, area, &p),
        Modo::VisorImagen => dibujar_modal_visor(f, app, area, &p),
        Modo::SelectorArchivo => dibujar_modal_archivos(f, app, area, &p),
        Modo::VincularTelefono => dibujar_modal_telefono(f, app, area, &p),
        Modo::Ayuda => dibujar_modal_ayuda(f, area, &p),
        _ => {}
    }
}

fn dibujar_top_bar(f: &mut Frame, app: &App, area: Rect, p: &Paleta) {
    let st_bg = Style::default().bg(p.panel).fg(p.texto);
    f.render_widget(Block::default().style(st_bg), area);

    let no_leidos = app.total_no_leidos();
    let mut izq_spans = vec![
        Span::styled(" ◈ ", Style::default().fg(p.acento).bg(p.panel)),
        Span::styled(
            "TERMI-CHAT",
            Style::default()
                .fg(p.texto)
                .bg(p.panel)
                .add_modifier(Modifier::BOLD),
        ),
    ];
    if no_leidos > 0 {
        izq_spans.push(Span::styled("  ", st_bg));
        izq_spans.push(Span::styled(
            format!(" {no_leidos} sin leer "),
            Style::default()
                .fg(p.acento_oscuro)
                .bg(p.acento)
                .add_modifier(Modifier::BOLD),
        ));
    }

    // Centro: toast o estado de reproducción de nota de voz
    let centro = if let Some((msg, _)) = &app.toast {
        vec![Span::styled(
            format!(" {msg} "),
            Style::default()
                .fg(p.aviso)
                .bg(p.panel)
                .add_modifier(Modifier::BOLD),
        )]
    } else if app.audio.msg_id_actual.is_some() {
        let icono = if app.audio.pausado { "❚❚" } else { "▶" };
        let dur = if app.audio.dur_seg > 0.0 {
            formato_mmss(app.audio.dur_seg)
        } else {
            "--:--".into()
        };
        vec![
            Span::styled(
                format!("{icono} Nota de voz  "),
                Style::default()
                    .fg(p.acento)
                    .bg(p.panel)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                format!(
                    "{} / {}  [{:.1}x]",
                    formato_mmss(app.audio.pos_seg),
                    dur,
                    app.audio.velocidad
                ),
                Style::default().fg(p.texto).bg(p.panel),
            ),
        ]
    } else {
        Vec::new()
    };

    let col_wa = Color::Rgb(37, 211, 102);
    let col_tg = Color::Rgb(42, 171, 238);

    let mut der_spans = vec![Span::styled(
        format!("{}  ", app.config.tema.nombre()),
        Style::default().fg(p.tenue).bg(p.panel),
    )];

    if app.cuenta_wa.activa() || app.cuenta_tg.activa() {
        if app.cuenta_wa.activa() {
            let (ico, col) = match app.cuenta_wa.estado.as_str() {
                "online" => ("● WA", col_wa),
                "connecting" | "qr" | "pair_code" => ("◌ WA", p.aviso),
                _ => ("○ WA", p.peligro),
            };
            der_spans.push(Span::styled(
                format!("{ico} "),
                Style::default()
                    .fg(col)
                    .bg(p.panel)
                    .add_modifier(Modifier::BOLD),
            ));
        }
        if app.cuenta_tg.activa() {
            let (ico, col) = match app.cuenta_tg.estado.as_str() {
                "online" => ("● TG", col_tg),
                "connecting" | "need_code" | "need_password" => ("◌ TG", p.aviso),
                _ => ("○ TG", p.peligro),
            };
            der_spans.push(Span::styled(
                format!(" {ico} "),
                Style::default()
                    .fg(col)
                    .bg(p.panel)
                    .add_modifier(Modifier::BOLD),
            ));
        }
        if app.es_demo {
            der_spans.push(Span::styled(
                " Demo ",
                Style::default().fg(p.tenue).bg(p.panel),
            ));
        }
    } else {
        let (estado_txt, estado_col) = match app.estado_conexion {
            EstadoConexion::EnLinea => ("● En línea", p.acento),
            EstadoConexion::Demo => ("● Demo", p.acento),
            EstadoConexion::Conectando => ("◌ Conectando…", p.aviso),
            EstadoConexion::EsperandoQR => ("◌ Esperando QR", p.aviso),
            EstadoConexion::CodigoVinculacion => ("◌ Código listo", p.aviso),
            EstadoConexion::Desconectado => ("○ Sin cuentas", p.tenue),
        };
        der_spans.push(Span::styled(
            format!("{estado_txt} "),
            Style::default()
                .fg(estado_col)
                .bg(p.panel)
                .add_modifier(Modifier::BOLD),
        ));
    }

    let izq_w: u16 = izq_spans.iter().map(|s| s.width()).sum::<usize>() as u16 + 1;
    let der_w: u16 = der_spans.iter().map(|s| s.width()).sum::<usize>() as u16 + 1;

    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Length(izq_w),
            Constraint::Min(0),
            Constraint::Length(der_w),
        ])
        .split(area);

    f.render_widget(Paragraph::new(Line::from(izq_spans)).style(st_bg), cols[0]);
    f.render_widget(
        Paragraph::new(Line::from(centro))
            .alignment(Alignment::Center)
            .style(st_bg),
        cols[1],
    );
    f.render_widget(
        Paragraph::new(Line::from(der_spans))
            .alignment(Alignment::Right)
            .style(st_bg),
        cols[2],
    );
}

fn dibujar_pantalla_vinculacion(f: &mut Frame, app: &App, area: Rect, p: &Paleta) {
    let qr_h = app.qr_filas.len() as u16;
    let qr_w = app
        .qr_filas
        .first()
        .map(|s| s.chars().count() as u16)
        .unwrap_or(50);

    let compacto = qr_h + 6 > area.height;
    let extra_h: u16 = if qr_h == 0 {
        12
    } else if compacto {
        4
    } else {
        8
    };
    let w = (qr_w + 8).clamp(56, area.width.saturating_sub(2).max(40));
    let h = (qr_h + extra_h).min(area.height).max(14);
    let r = centrar_rect(area, w, h);

    let bloque = Block::default()
        .title(" Vincular WhatsApp ")
        .title_alignment(Alignment::Center)
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(p.acento))
        .style(Style::default().bg(p.sidebar).fg(p.texto));
    let inner = bloque.inner(r);
    f.render_widget(bloque, r);

    let mut lineas: Vec<Line> = Vec::new();

    if app.estado_conexion == EstadoConexion::CodigoVinculacion && !app.codigo_vinculacion.is_empty()
    {
        lineas.push(Line::from(""));
        lineas.push(Line::from(Span::styled(
            "Introduce este código en WhatsApp:",
            Style::default().fg(p.tenue),
        )));
        lineas.push(Line::from(""));
        lineas.push(Line::from(Span::styled(
            format!("  {}  ", app.codigo_vinculacion),
            Style::default()
                .fg(p.acento_oscuro)
                .bg(p.acento)
                .add_modifier(Modifier::BOLD),
        )));
        lineas.push(Line::from(""));
        lineas.push(Line::from(Span::styled(
            "WhatsApp → Dispositivos vinculados → Vincular con número de teléfono",
            Style::default().fg(p.texto),
        )));
    } else if !app.qr_filas.is_empty() {
        if !compacto {
            lineas.push(Line::from(Span::styled(
                "Escanea este código QR con WhatsApp en tu teléfono",
                Style::default().fg(p.texto).add_modifier(Modifier::BOLD),
            )));
            lineas.push(Line::from(""));
        }
        // Contraste Truecolor puro negro sobre blanco para escaneo instantáneo
        let st_qr = Style::default()
            .fg(Color::Rgb(0, 0, 0))
            .bg(Color::Rgb(255, 255, 255));
        for fila in &app.qr_filas {
            lineas.push(Line::from(Span::styled(fila.clone(), st_qr)));
        }
        if !compacto {
            lineas.push(Line::from(""));
            lineas.push(Line::from(Span::styled(
                "WhatsApp → Dispositivos vinculados → Vincular un dispositivo",
                Style::default().fg(p.tenue),
            )));
        }
        lineas.push(Line::from(vec![
            Span::styled("[p] ", Style::default().fg(p.acento).add_modifier(Modifier::BOLD)),
            Span::styled(
                "Vincular con número   ·   ",
                Style::default().fg(p.tenue),
            ),
            Span::styled("[Esc] ", Style::default().fg(p.acento).add_modifier(Modifier::BOLD)),
            Span::styled("Cuentas   ·   ", Style::default().fg(p.tenue)),
            Span::styled("[^Q] ", Style::default().fg(p.acento).add_modifier(Modifier::BOLD)),
            Span::styled("Salir", Style::default().fg(p.tenue)),
        ]));
    } else {
        lineas.push(Line::from(""));
        lineas.push(Line::from(Span::styled(
            "Generando código QR de WhatsApp…",
            Style::default().fg(p.aviso),
        )));
    }

    f.render_widget(
        Paragraph::new(lineas).alignment(Alignment::Center),
        inner,
    );
}

fn dibujar_cuerpo(f: &mut Frame, app: &mut App, area: Rect, p: &Paleta) {
    let mostrar_sidebar = app.config.mostrar_sidebar && area.width >= 60;
    if mostrar_sidebar {
        let ancho_side = (area.width / 3).clamp(28, 36);
        let cols = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Length(ancho_side), Constraint::Min(30)])
            .split(area);
        dibujar_sidebar(f, app, cols[0], p);
        dibujar_panel_chat(f, app, cols[1], p);
    } else {
        app.area_sidebar = Rect::default();
        app.area_busqueda = Rect::default();
        dibujar_panel_chat(f, app, area, p);
    }
}

fn dibujar_sidebar(f: &mut Frame, app: &mut App, area: Rect, p: &Paleta) {
    app.area_sidebar = area;
    let mostrar_filtro_plat = app.tiene_ambas_plataformas();
    let partes = if mostrar_filtro_plat {
        Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(3), // Buscador
                Constraint::Length(1), // Filtro Todos / WA / TG
                Constraint::Length(1), // Pestañas Chats / Archivados
                Constraint::Min(4),    // Lista de chats
            ])
            .split(area)
    } else {
        Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(3), // Buscador
                Constraint::Length(0), // Sin filtro plataforma
                Constraint::Length(1), // Pestañas Chats / Archivados
                Constraint::Min(4),    // Lista de chats
            ])
            .split(area)
    };

    // 1) Caja de búsqueda de chats
    app.area_busqueda = partes[0];
    let buscando = app.modo == Modo::BuscarChat;
    let bloque_busq = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(if buscando { p.borde_activo } else { p.borde }))
        .style(Style::default().bg(p.sidebar).fg(p.texto));
    let inner_busq = bloque_busq.inner(partes[0]);
    f.render_widget(bloque_busq, partes[0]);

    let linea_busq = if app.filtro_chat.is_empty() && !buscando {
        Line::from(Span::styled(
            " 🔍 Buscar chat… (/)",
            Style::default().fg(p.tenue),
        ))
    } else {
        Line::from(vec![
            Span::styled(" 🔍 ", Style::default().fg(p.acento)),
            Span::styled(app.filtro_chat.clone(), Style::default().fg(p.texto)),
        ])
    };
    f.render_widget(Paragraph::new(linea_busq), inner_busq);
    if buscando {
        let cx = inner_busq.x + 4 + app.filtro_chat.width() as u16;
        f.set_cursor_position(Position::new(
            cx.min(inner_busq.x + inner_busq.width.saturating_sub(1)),
            inner_busq.y,
        ));
    }

    // 1.5) Filtro de plataforma (Todos / WA / TG) cuando hay cuentas de ambas redes
    if mostrar_filtro_plat {
        let plats = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([
                Constraint::Ratio(1, 3),
                Constraint::Ratio(1, 3),
                Constraint::Ratio(1, 3),
            ])
            .split(partes[1]);
        app.area_filtro_todos = plats[0];
        app.area_filtro_wa = plats[1];
        app.area_filtro_tg = plats[2];

        let st_inact = Style::default().fg(p.tenue).bg(p.sidebar);
        let st_todos = if app.filtro_plataforma == FiltroPlataforma::Todos {
            Style::default()
                .fg(p.texto)
                .bg(p.panel)
                .add_modifier(Modifier::BOLD)
        } else {
            st_inact
        };
        let st_wa = if app.filtro_plataforma == FiltroPlataforma::WhatsApp {
            Style::default()
                .fg(Color::Rgb(15, 20, 25))
                .bg(Color::Rgb(37, 211, 102))
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(Color::Rgb(37, 211, 102)).bg(p.sidebar)
        };
        let st_tg = if app.filtro_plataforma == FiltroPlataforma::Telegram {
            Style::default()
                .fg(Color::Rgb(15, 20, 25))
                .bg(Color::Rgb(42, 171, 238))
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(Color::Rgb(42, 171, 238)).bg(p.sidebar)
        };

        f.render_widget(
            Paragraph::new(" Todos ").alignment(Alignment::Center).style(st_todos),
            plats[0],
        );
        f.render_widget(
            Paragraph::new(" ● WA ").alignment(Alignment::Center).style(st_wa),
            plats[1],
        );
        f.render_widget(
            Paragraph::new(" ● TG ").alignment(Alignment::Center).style(st_tg),
            plats[2],
        );
    } else {
        app.area_filtro_todos = Rect::default();
        app.area_filtro_wa = Rect::default();
        app.area_filtro_tg = Rect::default();
    }

    // 2) Pestañas Chats / Archivados
    let tabs = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
        .split(partes[2]);
    app.area_tab_chats = tabs[0];
    app.area_tab_archivados = tabs[1];

    let n_activos = app.contar_activos();
    let n_arch = app.contar_archivados();
    let st_tab_activa = Style::default()
        .fg(p.acento_oscuro)
        .bg(p.acento)
        .add_modifier(Modifier::BOLD);
    let st_tab_inactiva = Style::default().fg(p.tenue).bg(p.panel);

    f.render_widget(
        Paragraph::new(format!(" Chats ({n_activos}) "))
            .alignment(Alignment::Center)
            .style(if !app.ver_archivados {
                st_tab_activa
            } else {
                st_tab_inactiva
            }),
        tabs[0],
    );
    f.render_widget(
        Paragraph::new(format!(" Archivados ({n_arch}) "))
            .alignment(Alignment::Center)
            .style(if app.ver_archivados {
                st_tab_activa
            } else {
                st_tab_inactiva
            }),
        tabs[1],
    );

    // 3) Lista de chats en tarjetas de 2 líneas + separador
    let enfocado_sidebar = app.modo == Modo::Sidebar;
    let titulo_lista = if app.ver_archivados {
        format!(" Archivados ({n_arch}) ")
    } else {
        format!(" Chats ({n_activos}) ")
    };
    let bloque_lista = Block::default()
        .title(titulo_lista)
        .title_style(
            Style::default()
                .fg(if enfocado_sidebar { p.acento } else { p.tenue })
                .add_modifier(Modifier::BOLD),
        )
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(if enfocado_sidebar {
            p.borde_activo
        } else {
            p.borde
        }))
        .style(Style::default().bg(p.sidebar).fg(p.texto));
    let inner = bloque_lista.inner(partes[3]);
    f.render_widget(bloque_lista, partes[3]);

    let filtrados: Vec<Chat> = app.chats_filtrados().into_iter().cloned().collect();
    if filtrados.is_empty() {
        f.render_widget(
            Paragraph::new(Span::styled(
                "  Sin conversaciones",
                Style::default().fg(p.tenue),
            )),
            inner,
        );
        return;
    }

    let stride: usize = 3;
    let visibles = (inner.height as usize / stride).max(1);
    let activo_idx = app
        .chat_activo
        .as_deref()
        .and_then(|j| filtrados.iter().position(|c| c.jid == j))
        .unwrap_or(0);
    let offset = activo_idx
        .saturating_sub(visibles / 2)
        .min(filtrados.len().saturating_sub(visibles));

    for (slot, chat) in filtrados.iter().skip(offset).take(visibles).enumerate() {
        let y = inner.y + (slot * stride) as u16;
        if y + 1 >= inner.y + inner.height {
            break;
        }
        let seleccionado = app.chat_activo.as_deref() == Some(chat.jid.as_str());
        let bg = if seleccionado { p.panel } else { p.sidebar };
        let card_rect = Rect::new(inner.x, y, inner.width, 2);
        app.hits_chats.push(HitChat {
            rect: card_rect,
            jid: chat.jid.clone(),
        });

        f.render_widget(Block::default().style(Style::default().bg(bg)), card_rect);

        let w = inner.width as usize;
        let hora = formato_hora_corta(chat.ultimo_ts);
        let hora_w = hora.width();

        // Avatar inicial (1 letra sobre color del contacto)
        let inicial = chat
            .nombre
            .chars()
            .find(|c| c.is_alphanumeric())
            .unwrap_or('?')
            .to_uppercase()
            .to_string();
        let av_col = color_avatar(&chat.jid);

        // Fila 0: [▌] [V] Nombre ... Hora
        let prefix_w = 5; // "▌ V " o "  V "
        let max_nombre = w.saturating_sub(prefix_w + hora_w + 2);
        let nombre_pin = if chat.fijado {
            format!("📌 {}", chat.nombre)
        } else {
            chat.nombre.clone()
        };
        let nombre_rec = recortar_ancho(&nombre_pin, max_nombre);
        let relleno_0 = w.saturating_sub(prefix_w + nombre_rec.width() + hora_w + 1);

        let fila0 = Line::from(vec![
            Span::styled(
                if seleccionado { "▌" } else { " " },
                Style::default().fg(p.acento).bg(bg),
            ),
            Span::styled(
                format!(" {inicial} "),
                Style::default()
                    .fg(Color::Rgb(15, 20, 25))
                    .bg(av_col)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(" ", Style::default().bg(bg)),
            Span::styled(
                nombre_rec,
                Style::default()
                    .fg(p.texto)
                    .bg(bg)
                    .add_modifier(if seleccionado || chat.no_leidos > 0 {
                        Modifier::BOLD
                    } else {
                        Modifier::empty()
                    }),
            ),
            Span::styled(" ".repeat(relleno_0), Style::default().bg(bg)),
            Span::styled(
                hora,
                Style::default()
                    .fg(if chat.no_leidos > 0 { p.acento } else { p.tenue })
                    .bg(bg),
            ),
            Span::styled(" ", Style::default().bg(bg)),
        ]);
        f.render_widget(Paragraph::new(fila0), Rect::new(inner.x, y, inner.width, 1));

        // Fila 1: preview / escribiendo ... [🔇] [3]
        let badge = if chat.no_leidos > 0 {
            format!(" {} ", chat.no_leidos)
        } else {
            String::new()
        };
        let mute_txt = if chat.silenciado { "🔇 " } else { "" };
        let der_w = badge.width() + mute_txt.width() + 1;
        let max_prev = w.saturating_sub(prefix_w + der_w + 1);

        let mut spans1 = vec![Span::styled(
            if seleccionado { "▌" } else { " " },
            Style::default().fg(p.acento).bg(bg),
        )];
        if mostrar_filtro_plat || chat.plataforma == "telegram" {
            let (tag, col) = if chat.plataforma == "telegram" {
                (" TG ", Color::Rgb(42, 171, 238))
            } else {
                (" WA ", Color::Rgb(37, 211, 102))
            };
            spans1.push(Span::styled(
                tag,
                Style::default()
                    .fg(col)
                    .bg(bg)
                    .add_modifier(Modifier::BOLD),
            ));
        } else {
            spans1.push(Span::styled("    ", Style::default().bg(bg)));
        }

        let prev_usado: usize;
        if chat.escribiendo == "composing" {
            let t = recortar_ancho("escribiendo…", max_prev);
            prev_usado = t.width();
            spans1.push(Span::styled(t, Style::default().fg(p.acento).bg(bg)));
        } else if chat.escribiendo == "recording" {
            let t = recortar_ancho("grabando audio…", max_prev);
            prev_usado = t.width();
            spans1.push(Span::styled(t, Style::default().fg(p.acento).bg(bg)));
        } else {
            let mut usado = 0;
            if chat.ultimo_saliente && !chat.ultima_preview.is_empty() && max_prev > 4 {
                spans1.push(Span::styled(
                    "✓✓ ",
                    Style::default()
                        .fg(if chat.ultimo_leido {
                            p.check_leido
                        } else {
                            p.tenue
                        })
                        .bg(bg),
                ));
                usado += 3;
            }
            let t = recortar_ancho(&chat.ultima_preview, max_prev.saturating_sub(usado));
            prev_usado = usado + t.width();
            spans1.push(Span::styled(t, Style::default().fg(p.tenue).bg(bg)));
        }

        let relleno_1 = w.saturating_sub(prefix_w + prev_usado + der_w);
        spans1.push(Span::styled(" ".repeat(relleno_1), Style::default().bg(bg)));
        if !mute_txt.is_empty() {
            spans1.push(Span::styled(mute_txt, Style::default().fg(p.tenue).bg(bg)));
        }
        if !badge.is_empty() {
            spans1.push(Span::styled(
                badge,
                Style::default()
                    .fg(p.acento_oscuro)
                    .bg(p.acento)
                    .add_modifier(Modifier::BOLD),
            ));
        }
        spans1.push(Span::styled(" ", Style::default().bg(bg)));

        f.render_widget(
            Paragraph::new(Line::from(spans1)),
            Rect::new(inner.x, y + 1, inner.width, 1),
        );

        // Separador sutil entre tarjetas
        if y + 2 < inner.y + inner.height && slot + 1 < visibles {
            let sep = " ".to_string() + &"─".repeat(w.saturating_sub(2));
            f.render_widget(
                Paragraph::new(Span::styled(
                    sep,
                    Style::default().fg(p.borde).bg(p.sidebar),
                )),
                Rect::new(inner.x, y + 2, inner.width, 1),
            );
        }
    }
}

fn dibujar_panel_chat(f: &mut Frame, app: &mut App, area: Rect, p: &Paleta) {
    let alto_entrada = if app.mensaje_cita_activo().is_some() {
        4
    } else {
        3
    };
    let filas = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),            // Cabecera del contacto
            Constraint::Min(5),               // Historial con burbujas
            Constraint::Length(alto_entrada), // Caja de entrada
        ])
        .split(area);

    dibujar_cabecera_chat(f, app, filas[0], p);
    dibujar_historial(f, app, filas[1], p);
    dibujar_entrada(f, app, filas[2], p);
}

fn dibujar_cabecera_chat(f: &mut Frame, app: &App, area: Rect, p: &Paleta) {
    let bloque = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(p.borde))
        .style(Style::default().bg(p.panel).fg(p.texto));
    let inner = bloque.inner(area);
    f.render_widget(bloque, area);

    let Some(chat) = app.chat_actual() else {
        f.render_widget(
            Paragraph::new(Span::styled(
                " Selecciona una conversación para chatear",
                Style::default().fg(p.tenue).bg(p.panel),
            )),
            inner,
        );
        return;
    };

    let inicial = chat
        .nombre
        .chars()
        .find(|c| c.is_alphanumeric())
        .unwrap_or('?')
        .to_uppercase()
        .to_string();
    let av_col = color_avatar(&chat.jid);

    let (estado_txt, estado_col) = if chat.escribiendo == "composing" {
        ("escribiendo…".to_string(), p.acento)
    } else if chat.escribiendo == "recording" {
        ("grabando nota de voz…".to_string(), p.acento)
    } else if chat.en_linea {
        ("● en línea".to_string(), p.acento)
    } else if chat.ultima_vez > 0 {
        (
            format!("últ. vez {}", formato_hora_corta(chat.ultima_vez)),
            p.tenue,
        )
    } else if chat.es_grupo {
        ("Grupo".to_string(), p.tenue)
    } else {
        (String::new(), p.tenue)
    };

    let (plat_tag, plat_col) = if chat.plataforma == "telegram" {
        ("TG", Color::Rgb(42, 171, 238))
    } else {
        ("WA", Color::Rgb(37, 211, 102))
    };

    let mut izq = vec![
        Span::styled(" ", Style::default().bg(p.panel)),
        Span::styled(
            format!(" {inicial} "),
            Style::default()
                .fg(Color::Rgb(15, 20, 25))
                .bg(av_col)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(" ", Style::default().bg(p.panel)),
        Span::styled(
            format!(" {plat_tag} "),
            Style::default()
                .fg(plat_col)
                .bg(p.sidebar)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(" ", Style::default().bg(p.panel)),
        Span::styled(
            chat.nombre.clone(),
            Style::default()
                .fg(p.texto)
                .bg(p.panel)
                .add_modifier(Modifier::BOLD),
        ),
    ];
    if !estado_txt.is_empty() {
        izq.push(Span::styled("  ·  ", Style::default().fg(p.tenue).bg(p.panel)));
        izq.push(Span::styled(
            estado_txt,
            Style::default().fg(estado_col).bg(p.panel),
        ));
    }
    let nuevos_sin_leer = app
        .pendientes_leer
        .get(&chat.jid)
        .map(|v| v.len())
        .unwrap_or(0)
        .max(chat.no_leidos);
    if nuevos_sin_leer > 0 {
        izq.push(Span::styled("  ", Style::default().bg(p.panel)));
        izq.push(Span::styled(
            format!(" ● {nuevos_sin_leer} sin leer "),
            Style::default()
                .fg(p.acento_oscuro)
                .bg(p.acento)
                .add_modifier(Modifier::BOLD),
        ));
    }

    let cant_sel = app.cantidad_seleccionados();
    let der_txt_owned;
    let der_txt = if app.modo == Modo::SeleccionMensaje && cant_sel > 1 {
        der_txt_owned = format!("{cant_sel} seleccionados · ^Y copiar todo · Esc salir ");
        der_txt_owned.as_str()
    } else if app.modo == Modo::SeleccionMensaje {
        "Escribe para contestar · Shift+↑↓ varios · ^Y copiar · Esc "
    } else if inner.width >= 68 {
        "Tab Sidebar · ^G Voz · ^T Archivo · F2 Tema "
    } else {
        ""
    };

    if der_txt.is_empty() {
        f.render_widget(Paragraph::new(Line::from(izq)), inner);
    } else {
        let cols = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([
                Constraint::Min(20),
                Constraint::Length(der_txt.width() as u16 + 1),
            ])
            .split(inner);

        f.render_widget(Paragraph::new(Line::from(izq)), cols[0]);
        f.render_widget(
            Paragraph::new(Span::styled(
                der_txt,
                Style::default()
                    .fg(if app.modo == Modo::SeleccionMensaje {
                        p.acento
                    } else {
                        p.tenue
                    })
                    .bg(p.panel),
            ))
            .alignment(Alignment::Right),
            cols[1],
        );
    }
}

enum FilaHistorial {
    Fecha(String),
    Burbuja {
        msg_idx: usize,
        saliente: bool,
        seleccionado: bool,
        ancho_burbuja: usize,
        filas: Vec<Line<'static>>,
        reacciones: Option<Line<'static>>,
    },
}

fn dibujar_historial(f: &mut Frame, app: &mut App, area: Rect, p: &Paleta) {
    app.area_historial = area;
    let bloque = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(if app.modo == Modo::SeleccionMensaje {
            p.borde_activo
        } else {
            p.borde
        }))
        .style(Style::default().bg(p.canvas).fg(p.texto));
    let inner = bloque.inner(area);
    f.render_widget(bloque, area);

    let mensajes: Vec<Mensaje> = app.mensajes_actuales().to_vec();
    if mensajes.is_empty() {
        let cy = inner.y + inner.height / 2;
        f.render_widget(
            Paragraph::new(Span::styled(
                "Sin mensajes en esta conversación · Escribe abajo para comenzar",
                Style::default().fg(p.tenue),
            ))
            .alignment(Alignment::Center),
            Rect::new(inner.x, cy, inner.width, 1),
        );
        return;
    }

    let es_grupo = app.chat_actual().map(|c| c.es_grupo).unwrap_or(false);
    let pad_h = 2usize;
    let ancho_util = (inner.width as usize).saturating_sub(pad_h * 2).max(20);
    let max_burbuja = ((ancho_util * 68) / 100).clamp(26, ancho_util);
    let max_interno = max_burbuja.saturating_sub(4).max(16);

    // Construir bloques visuales en orden cronológico (antiguo -> nuevo)
    let mut elementos: Vec<FilaHistorial> = Vec::new();
    let mut ultimo_dia: i64 = -1;

    for (idx, msg) in mensajes.iter().enumerate() {
        let dia = clave_dia(msg.timestamp);
        if dia >= 0 && dia != ultimo_dia {
            ultimo_dia = dia;
            elementos.push(FilaHistorial::Fecha(formato_pildora_fecha(msg.timestamp)));
        }

        let seleccionado = app.esta_msg_seleccionado(idx);
        let bg = if seleccionado {
            p.burbuja_sel
        } else if msg.saliente {
            p.burbuja_env
        } else {
            p.burbuja_rec
        };
        let bg_cita = if msg.saliente { p.cita_env } else { p.cita_rec };

        let mut filas_b: Vec<Line<'static>> = Vec::new();
        let mut ancho_contenido = 14usize;

        // 1) Remitente en grupos
        if es_grupo && !msg.saliente && !msg.remitente_nombre.is_empty() {
            let nom = recortar_ancho(&msg.remitente_nombre, max_interno);
            ancho_contenido = ancho_contenido.max(nom.width());
            filas_b.push(Line::from(Span::styled(
                nom,
                Style::default()
                    .fg(color_avatar(&msg.remitente_jid))
                    .bg(bg)
                    .add_modifier(Modifier::BOLD),
            )));
        }

        // 2) Cita
        if !msg.cita_id.is_empty() || !msg.cita_texto.is_empty() {
            let q_autor = if msg.cita_remitente.is_empty() {
                "Mensaje".to_string()
            } else {
                msg.cita_remitente.clone()
            };
            let q_txt = recortar_ancho(
                &format!("{q_autor}: {}", msg.cita_texto),
                max_interno.saturating_sub(3),
            );
            ancho_contenido = ancho_contenido.max(q_txt.width() + 2);
            filas_b.push(Line::from(vec![
                Span::styled(
                    "┃ ",
                    Style::default()
                        .fg(p.acento)
                        .bg(bg_cita)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled(q_txt, Style::default().fg(p.tenue).bg(bg_cita)),
            ]));
        }

        // 3) Multimedia (Audioburbuja con waveform real vivo / Videonota PTV / Foto & Sticker inline / Video / Doc)
        if let Some(med) = &msg.media {
            match med.tipo.as_str() {
                "audio" => {
                    const BARRAS: [char; 8] = ['▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];
                    let niveles: Vec<usize> = if med.waveform.len() >= 8 {
                        med.waveform
                            .iter()
                            .take(20)
                            .map(|&n| (n as usize).min(7))
                            .collect()
                    } else {
                        // Onda única determinística por mensaje si WhatsApp no envió waveform
                        let mut h: u64 = 1469598103934665603;
                        for b in msg.id.bytes() {
                            h ^= b as u64;
                            h = h.wrapping_mul(1099511628211);
                        }
                        (0..20)
                            .map(|i| {
                                let v = h.wrapping_shr(((i * 3) % 56) as u32) ^ (i as u64 * 17);
                                (1 + (v % 7)) as usize
                            })
                            .collect()
                    };

                    let sonando = app.audio.msg_id_actual.as_deref() == Some(msg.id.as_str());
                    let n_barras = niveles.len();

                    if sonando {
                        let icono = if app.audio.pausado { " ▶ " } else { " ❚❚" };
                        let dur = app.audio.dur_seg.max(med.duracion_seg as f64).max(1.0);
                        let frac = (app.audio.pos_seg / dur).clamp(0.0, 1.0);
                        let pos_barra = ((frac * n_barras as f64).floor() as usize).min(n_barras);
                        let tiempo = format!(
                            " {}/{}",
                            formato_mmss(app.audio.pos_seg),
                            formato_mmss(dur)
                        );
                        let vel_chip = format!(" {:.1}x ", app.audio.velocidad);

                        let mut spans = vec![
                            Span::styled(
                                icono,
                                Style::default()
                                    .fg(p.acento_oscuro)
                                    .bg(p.acento)
                                    .add_modifier(Modifier::BOLD),
                            ),
                            Span::styled(" ", Style::default().bg(bg)),
                        ];
                        for (bi, &lvl) in niveles.iter().enumerate() {
                            // Pulso suave sobre la barra activa mientras reproduce
                            let lvl_anim = if !app.audio.pausado && bi == pos_barra {
                                (lvl + ((app.tick / 3) as usize % 2)).min(7)
                            } else {
                                lvl
                            };
                            let col = if bi < pos_barra {
                                p.acento
                            } else if bi == pos_barra {
                                p.check_leido
                            } else {
                                p.tenue
                            };
                            spans.push(Span::styled(
                                BARRAS[lvl_anim].to_string(),
                                Style::default().fg(col).bg(bg),
                            ));
                        }
                        spans.push(Span::styled(
                            tiempo.clone(),
                            Style::default().fg(p.texto).bg(bg),
                        ));
                        spans.push(Span::styled(" ", Style::default().bg(bg)));
                        spans.push(Span::styled(
                            vel_chip.clone(),
                            Style::default()
                                .fg(p.acento_oscuro)
                                .bg(p.check_leido)
                                .add_modifier(Modifier::BOLD),
                        ));

                        ancho_contenido =
                            ancho_contenido.max(4 + n_barras + tiempo.width() + 1 + vel_chip.width());
                        filas_b.push(Line::from(spans));
                    } else {
                        let dur_s = if med.duracion_seg > 0 {
                            formato_mmss(med.duracion_seg as f64)
                        } else {
                            "0:00".into()
                        };
                        let estado = if med.descargando {
                            " ◌ cargando…".to_string()
                        } else if !med.descargado {
                            format!(" {dur_s} ↓")
                        } else {
                            format!(" {dur_s}")
                        };
                        let mut spans = vec![
                            Span::styled(
                                " ▶ ",
                                Style::default()
                                    .fg(p.acento_oscuro)
                                    .bg(p.acento)
                                    .add_modifier(Modifier::BOLD),
                            ),
                            Span::styled(" ", Style::default().bg(bg)),
                        ];
                        for &lvl in &niveles {
                            spans.push(Span::styled(
                                BARRAS[lvl].to_string(),
                                Style::default().fg(p.texto).bg(bg),
                            ));
                        }
                        spans.push(Span::styled(
                            estado.clone(),
                            Style::default().fg(p.tenue).bg(bg),
                        ));

                        ancho_contenido = ancho_contenido.max(4 + n_barras + estado.width());
                        filas_b.push(Line::from(spans));
                    }
                }
                "image" | "sticker" | "video" | "ptv" => {
                    let clave = format!("thumb:{}", msg.id);
                    if let Some(img) = app.imagenes.get(&clave) {
                        ancho_contenido = ancho_contenido.max(img.ancho);
                        for linea_img in imagen_a_lineas(img) {
                            filas_b.push(linea_img);
                        }
                        if med.tipo == "video" || med.tipo == "ptv" {
                            let dur = if med.duracion_seg > 0 {
                                format!(" · {}", formato_mmss(med.duracion_seg as f64))
                            } else {
                                String::new()
                            };
                            let label = if med.tipo == "ptv" {
                                "◎ Videonota"
                            } else {
                                "▶ Video"
                            };
                            let pie = format!("{label}{dur}  [Clic / ⏎ reproducir]");
                            ancho_contenido = ancho_contenido.max(pie.width());
                            filas_b.push(Line::from(Span::styled(
                                pie,
                                Style::default()
                                    .fg(p.acento)
                                    .bg(bg)
                                    .add_modifier(Modifier::BOLD),
                            )));
                        }
                    } else {
                        let icono = match med.tipo.as_str() {
                            "sticker" => "🏷  Sticker",
                            "ptv" => "◎ Videonota",
                            "video" => "🎬 Video",
                            _ => "🖼  Foto",
                        };
                        let sufijo = if med.descargando {
                            " · descargando…"
                        } else if !med.descargado {
                            " · ↓ clic para descargar"
                        } else {
                            " · procesando vista…"
                        };
                        let txt = format!("{icono}{sufijo}");
                        ancho_contenido = ancho_contenido.max(txt.width());
                        filas_b.push(Line::from(Span::styled(
                            txt,
                            Style::default()
                                .fg(p.check_leido)
                                .bg(bg)
                                .add_modifier(Modifier::BOLD),
                        )));
                    }
                }
                _ => {
                    let nom = if med.archivo.is_empty() {
                        "Documento".to_string()
                    } else {
                        recortar_ancho(&med.archivo, max_interno.saturating_sub(4))
                    };
                    let txt = format!("📄 {nom}");
                    ancho_contenido = ancho_contenido.max(txt.width());
                    filas_b.push(Line::from(Span::styled(
                        txt,
                        Style::default()
                            .fg(p.check_leido)
                            .bg(bg)
                            .add_modifier(Modifier::BOLD),
                    )));
                }
            }
        }

        // 4) Texto del mensaje con word-wrap Unicode limpio
        if !msg.texto.is_empty() {
            for linea_env in envolver_texto(&msg.texto, max_interno) {
                ancho_contenido = ancho_contenido.max(linea_env.width());
                filas_b.push(Line::from(Span::styled(
                    linea_env,
                    Style::default().fg(p.texto).bg(bg),
                )));
            }
        }

        // 5) Pie de burbuja (hora + checks azules ✓✓)
        let mut hora_txt = formato_hora_min(msg.timestamp);
        if msg.editado {
            hora_txt = format!("editado {hora_txt}");
        }
        let check_txt = if msg.saliente {
            if msg.leido || msg.entregado {
                " ✓✓"
            } else {
                " ✓"
            }
        } else {
            ""
        };
        let meta_w = hora_txt.width() + check_txt.width();
        ancho_contenido = ancho_contenido.max(meta_w + 2);

        let ancho_burbuja = (ancho_contenido + 4).min(max_burbuja).max(meta_w + 6);
        let ancho_in = ancho_burbuja - 4;

        let pad_meta = ancho_in.saturating_sub(meta_w);
        let mut pie_spans = vec![
            Span::styled(" ".repeat(pad_meta), Style::default().bg(bg)),
            Span::styled(
                hora_txt,
                Style::default()
                    .fg(if msg.saliente {
                        p.check_enviado
                    } else {
                        p.tenue
                    })
                    .bg(bg),
            ),
        ];
        if !check_txt.is_empty() {
            pie_spans.push(Span::styled(
                check_txt,
                Style::default()
                    .fg(if msg.leido {
                        p.check_leido
                    } else {
                        p.check_enviado
                    })
                    .bg(bg)
                    .add_modifier(if msg.leido {
                        Modifier::BOLD
                    } else {
                        Modifier::empty()
                    }),
            ));
        }
        filas_b.push(Line::from(pie_spans));

        // 6) Reacciones en píldora debajo de la burbuja
        let reacciones = if !msg.reacciones.is_empty() {
            let mut txt = String::from(" ");
            for (i, r) in msg.reacciones.iter().enumerate() {
                if i > 0 {
                    txt.push_str("  ");
                }
                txt.push_str(&r.emoji);
                if r.cuenta > 1 {
                    txt.push_str(&format!(" {}", r.cuenta));
                }
            }
            txt.push(' ');
            Some(Line::from(Span::styled(
                txt,
                Style::default().fg(p.texto).bg(p.pildora),
            )))
        } else {
            None
        };

        elementos.push(FilaHistorial::Burbuja {
            msg_idx: idx,
            saliente: msg.saliente,
            seleccionado,
            ancho_burbuja,
            filas: filas_b,
            reacciones,
        });
    }

    // Auto-scroll exacto para que el mensaje seleccionado SIEMPRE esté visible en el viewport
    let view_h = inner.height as usize;
    let mut total_h: usize = 0;
    let mut sel_rango_desde_abajo: Option<(usize, usize)> = None;
    for el in elementos.iter().rev() {
        match el {
            FilaHistorial::Fecha(_) => {
                total_h += 3;
            }
            FilaHistorial::Burbuja {
                msg_idx,
                filas,
                reacciones,
                ..
            } => {
                let bot = total_h;
                let h_el = (if reacciones.is_some() { 1 } else { 0 }) + 1 + filas.len() + 1;
                let top = bot + h_el;
                if app.msg_seleccionado == Some(*msg_idx) {
                    sel_rango_desde_abajo = Some((bot, top));
                }
                total_h = top + 1; // 1 línea de separación entre burbujas
            }
        }
    }

    let max_scroll = total_h.saturating_sub(view_h);
    if app.auto_centrar_seleccion {
        if let Some((bot, top)) = sel_rango_desde_abajo {
            let margen = 2usize;
            if top + margen > app.scroll_mensajes + view_h {
                app.scroll_mensajes = (top + margen).saturating_sub(view_h);
            } else if bot < app.scroll_mensajes + margen {
                app.scroll_mensajes = bot.saturating_sub(margen);
            }
        }
        app.auto_centrar_seleccion = false;
    }
    app.scroll_mensajes = app.scroll_mensajes.min(max_scroll);

    // Calcular altura total y pintar de abajo hacia arriba respetando `app.scroll_mensajes`
    let mut y_cursor: i32 = (inner.y + inner.height) as i32 - 1 + app.scroll_mensajes as i32;
    let y_min = inner.y as i32;
    let y_max = (inner.y + inner.height) as i32 - 1;

    for el in elementos.into_iter().rev() {
        match el {
            FilaHistorial::Fecha(fecha) => {
                y_cursor -= 1; // aire debajo
                if y_cursor >= y_min && y_cursor <= y_max {
                    let pill = format!("  {fecha}  ");
                    let px = inner.x + inner.width.saturating_sub(pill.width() as u16) / 2;
                    f.render_widget(
                        Paragraph::new(Span::styled(
                            pill,
                            Style::default()
                                .fg(p.tenue)
                                .bg(p.pildora)
                                .add_modifier(Modifier::BOLD),
                        )),
                        Rect::new(px, y_cursor as u16, inner.width.saturating_sub(px - inner.x), 1),
                    );
                }
                y_cursor -= 2;
            }
            FilaHistorial::Burbuja {
                msg_idx,
                saliente,
                seleccionado,
                ancho_burbuja,
                filas,
                reacciones,
            } => {
                let bg = if seleccionado {
                    p.burbuja_sel
                } else if saliente {
                    p.burbuja_env
                } else {
                    p.burbuja_rec
                };
                let borde_col = if seleccionado {
                    p.borde_activo
                } else if saliente {
                    Color::Rgb(0, 128, 105)
                } else {
                    p.borde
                };

                let bx = if saliente {
                    inner.x + inner.width.saturating_sub(ancho_burbuja as u16 + pad_h as u16)
                } else {
                    inner.x + pad_h as u16
                };

                // Reacciones debajo de la burbuja
                if let Some(reac_line) = reacciones {
                    if y_cursor >= y_min && y_cursor <= y_max {
                        let rw = reac_line.width() as u16;
                        let rx = if saliente {
                            bx + (ancho_burbuja as u16).saturating_sub(rw + 1)
                        } else {
                            bx + 1
                        };
                        f.render_widget(
                            Paragraph::new(reac_line),
                            Rect::new(rx, y_cursor as u16, rw.min(inner.width), 1),
                        );
                    }
                    y_cursor -= 1;
                }

                let y_fin_burbuja = y_cursor;

                // Tapa inferior: ╰───╯
                if y_cursor >= y_min && y_cursor <= y_max {
                    let bot = format!("╰{}╯", "─".repeat(ancho_burbuja.saturating_sub(2)));
                    f.render_widget(
                        Paragraph::new(Span::styled(
                            bot,
                            Style::default().fg(borde_col).bg(p.canvas),
                        )),
                        Rect::new(bx, y_cursor as u16, ancho_burbuja as u16, 1),
                    );
                }
                y_cursor -= 1;

                // Filas de contenido de abajo hacia arriba
                let inner_w = ancho_burbuja.saturating_sub(4);
                for linea in filas.into_iter().rev() {
                    if y_cursor >= y_min && y_cursor <= y_max {
                        let lw = linea.width();
                        let pad_der = inner_w.saturating_sub(lw);
                        let mut spans = Vec::with_capacity(linea.spans.len() + 4);
                        spans.push(Span::styled(
                            if seleccionado { "┃" } else { "│" },
                            Style::default().fg(borde_col).bg(p.canvas),
                        ));
                        spans.push(Span::styled(" ", Style::default().bg(bg)));
                        spans.extend(linea.spans);
                        if pad_der > 0 {
                            spans.push(Span::styled(" ".repeat(pad_der), Style::default().bg(bg)));
                        }
                        spans.push(Span::styled(" ", Style::default().bg(bg)));
                        spans.push(Span::styled(
                            if seleccionado { "┃" } else { "│" },
                            Style::default().fg(borde_col).bg(p.canvas),
                        ));
                        f.render_widget(
                            Paragraph::new(Line::from(spans)),
                            Rect::new(bx, y_cursor as u16, ancho_burbuja as u16, 1),
                        );
                    }
                    y_cursor -= 1;
                }

                // Tapa superior: ╭───╮
                if y_cursor >= y_min && y_cursor <= y_max {
                    let top = format!("╭{}╮", "─".repeat(ancho_burbuja.saturating_sub(2)));
                    f.render_widget(
                        Paragraph::new(Span::styled(
                            top,
                            Style::default().fg(borde_col).bg(p.canvas),
                        )),
                        Rect::new(bx, y_cursor as u16, ancho_burbuja as u16, 1),
                    );
                }

                let y_ini_burbuja = y_cursor;
                // Registrar hitbox visible para clics del ratón
                let vis_top = y_ini_burbuja.max(y_min);
                let vis_bot = y_fin_burbuja.min(y_max);
                if vis_top <= vis_bot {
                    app.hits_mensajes.push(HitMensaje {
                        rect: Rect::new(
                            bx,
                            vis_top as u16,
                            ancho_burbuja as u16,
                            (vis_bot - vis_top + 1) as u16,
                        ),
                        idx: msg_idx,
                    });
                }

                y_cursor -= 2; // separación limpia entre burbujas
            }
        }

        if y_cursor < y_min - 2 {
            break;
        }
    }
}

fn dibujar_entrada(f: &mut Frame, app: &mut App, area: Rect, p: &Paleta) {
    app.area_entrada = area;
    let activa = matches!(app.modo, Modo::Normal | Modo::SeleccionMensaje);
    let bloque = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(if activa { p.borde_activo } else { p.borde }))
        .style(Style::default().bg(p.panel).fg(p.texto));
    let inner = bloque.inner(area);
    f.render_widget(bloque, area);

    let mut y_texto = inner.y;
    let cita_opt = app.mensaje_cita_activo().cloned();
    let cant_sel = app.cantidad_seleccionados();
    if cant_sel > 1 {
        let banner = format!(
            " ┃ {cant_sel} mensajes seleccionados  ·  Shift+↑↓ ampliar  ·  ^Y copiar todo  ·  Esc cancelar"
        );
        f.render_widget(
            Paragraph::new(Span::styled(
                recortar_ancho(&banner, inner.width as usize),
                Style::default()
                    .fg(p.acento)
                    .bg(p.cita_rec)
                    .add_modifier(Modifier::BOLD),
            ))
            .style(Style::default().bg(p.cita_rec)),
            Rect::new(inner.x, inner.y, inner.width, 1),
        );
        y_texto += 1;
    } else if let Some(cita) = &cita_opt {
        let autor = if cita.saliente {
            "Tú"
        } else {
            &cita.remitente_nombre
        };
        let prev = if !cita.texto.is_empty() {
            cita.texto.replace('\n', " ")
        } else if let Some(m) = &cita.media {
            crate::app::etiqueta_media_corta(&m.tipo).into()
        } else {
            "Mensaje".into()
        };
        let sufijo = if app.modo == Modo::SeleccionMensaje {
            "[^Y copiar · Esc]"
        } else {
            "[Esc]"
        };
        let banner = recortar_ancho(
            &format!("┃ Respondiendo a {autor}: {prev}"),
            (inner.width as usize).saturating_sub(sufijo.width() + 4),
        );
        let linea = Line::from(vec![
            Span::styled(
                format!(" {banner}  "),
                Style::default()
                    .fg(p.acento)
                    .bg(p.cita_rec)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(sufijo, Style::default().fg(p.tenue).bg(p.cita_rec)),
        ]);
        f.render_widget(
            Paragraph::new(linea).style(Style::default().bg(p.cita_rec)),
            Rect::new(inner.x, inner.y, inner.width, 1),
        );
        y_texto += 1;
    }

    let rect_txt = Rect::new(
        inner.x + 1,
        y_texto,
        inner.width.saturating_sub(2),
        1,
    );
    if app.entrada.is_empty() {
        let ph = if cita_opt.is_some() {
            "Escribe para responder a este mensaje… (o ⏎ abrir · ^Y copiar · ^E reacción)"
        } else {
            "Escribe un mensaje…  (Enter enviar · ↑ elegir mensajes · Tab menú lateral)"
        };
        f.render_widget(
            Paragraph::new(Span::styled(
                recortar_ancho(ph, rect_txt.width as usize),
                Style::default().fg(p.tenue).bg(p.panel),
            )),
            rect_txt,
        );
        if activa {
            f.set_cursor_position(Position::new(rect_txt.x, rect_txt.y));
        }
    } else {
        let display = app.entrada.replace('\n', " ↵ ");
        let ancho_max = rect_txt.width as usize;
        let prefijo: String = app.entrada.chars().take(app.cursor_entrada).collect();
        let prefijo_w = prefijo.replace('\n', " ↵ ").width();
        let scroll_x = prefijo_w.saturating_sub(ancho_max.saturating_sub(1));
        let visible = cortar_desde_ancho(&display, scroll_x, ancho_max);
        f.render_widget(
            Paragraph::new(Span::styled(
                visible,
                Style::default().fg(p.texto).bg(p.panel),
            )),
            rect_txt,
        );
        if activa {
            let cx = rect_txt.x + (prefijo_w - scroll_x) as u16;
            f.set_cursor_position(Position::new(
                cx.min(rect_txt.x + rect_txt.width.saturating_sub(1)),
                rect_txt.y,
            ));
        }
    }
}

fn dibujar_barra_inferior(f: &mut Frame, app: &App, area: Rect, p: &Paleta) {
    let st = Style::default().bg(p.sidebar).fg(p.tenue);
    let items: &[(&str, &str)] = match app.modo {
        Modo::Cuentas => &[
            ("1", "WhatsApp"),
            ("2", "Telegram"),
            ("w / t", "Cerrar sesión WA / TG"),
            ("Esc", "Volver"),
            ("^Q", "Salir"),
        ],
        Modo::LoginTelegram => &[
            ("Tab / ↑↓", "Cambiar campo"),
            ("⏎", "Continuar"),
            ("Esc", "Volver a Cuentas"),
            ("^Q", "Salir"),
        ],
        Modo::Sidebar => &[
            ("↑↓", "Chat"),
            ("←→", "Archivados"),
            ("r / R", "Leer / Todos"),
            ("p", "WA / TG"),
            ("⏎ / Tab", "Abrir"),
            ("a", "Archivar"),
            ("/", "Buscar"),
            ("F3", "Cuentas"),
            ("^Q", "Salir"),
        ],
        Modo::SeleccionMensaje => &[
            ("↑↓", "Mensaje"),
            ("Shift+↑↓", "Seleccionar varios"),
            ("Escribe", "Responder"),
            ("⏎", "Abrir/Repr."),
            ("^Y / Clic der.", "Copiar"),
            ("^K", "Copiar ruta"),
            ("^E", "Reacción"),
            ("^S", "Vel.1.5x"),
            ("^O", "Sistema"),
            ("Esc", "Salir"),
        ],
        Modo::BuscarChat => &[("↑↓", "Elegir"), ("⏎", "Abrir chat"), ("Esc", "Limpiar")],
        Modo::VisorImagen => &[("o", "Abrir en Vista Previa"), ("Esc", "Volver")],
        Modo::GrabarVoz => &[("⏎", "Enviar nota de voz"), ("Esc", "Cancelar")],
        _ => &[
            ("⏎", "Enviar"),
            ("↑", "Mensajes"),
            ("Tab", "Menú lateral"),
            ("^A", "Archivados"),
            ("^Y", "Copiar últ."),
            ("^G", "Voz"),
            ("^T", "Archivo"),
            ("F3", "Cuentas"),
            ("F2", "Tema"),
            ("?", "Ayuda"),
            ("^Q", "Salir"),
        ],
    };

    let mut spans = vec![Span::styled(" ", st)];
    for (i, (tecla, desc)) in items.iter().enumerate() {
        if i > 0 {
            spans.push(Span::styled(" · ", Style::default().fg(p.borde).bg(p.sidebar)));
        }
        spans.push(Span::styled(
            *tecla,
            Style::default()
                .fg(p.acento)
                .bg(p.sidebar)
                .add_modifier(Modifier::BOLD),
        ));
        spans.push(Span::styled(format!(" {desc}"), st));
    }
    f.render_widget(Paragraph::new(Line::from(spans)).style(st), area);
}

fn dibujar_modal_grabacion(f: &mut Frame, app: &App, area: Rect, p: &Paleta) {
    let r = centrar_rect(area, 54.min(area.width.saturating_sub(4)), 9);
    f.render_widget(Clear, r);
    let bloque = Block::default()
        .title(" 🎤 Grabando nota de voz ")
        .title_alignment(Alignment::Center)
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(p.peligro))
        .style(Style::default().bg(p.panel).fg(p.texto));
    let inner = bloque.inner(r);
    f.render_widget(bloque, r);

    const ONDAS: [&str; 4] = [
        "▁▂▄▆█▆▄▂▁▃▅▇▅▃▂▁",
        "▂▄▆█▆▄▂▁▃▅▇▅▃▂▁▃",
        "▄▆█▆▄▂▁▃▅▇▅▃▂▁▃▅",
        "▆█▆▄▂▁▃▅▇▅▃▂▁▃▅▇",
    ];
    let seg = app.grabador.as_ref().map(|g| g.segundos()).unwrap_or(0);
    let pulso = if (app.tick / 8).is_multiple_of(2) {
        "●"
    } else {
        "○"
    };
    let onda = ONDAS[((app.tick / 4) as usize) % ONDAS.len()];

    let lineas = vec![
        Line::from(""),
        Line::from(vec![
            Span::styled(
                format!("{pulso} "),
                Style::default()
                    .fg(p.peligro)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                format!("{}   ", formato_mmss(seg as f64)),
                Style::default()
                    .fg(p.texto)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(onda, Style::default().fg(p.acento)),
        ]),
        Line::from(""),
        Line::from(vec![
            Span::styled("[⏎] ", Style::default().fg(p.acento).add_modifier(Modifier::BOLD)),
            Span::styled("Enviar nota de voz   ·   ", Style::default().fg(p.texto)),
            Span::styled("[Esc] ", Style::default().fg(p.peligro).add_modifier(Modifier::BOLD)),
            Span::styled("Cancelar", Style::default().fg(p.tenue)),
        ]),
    ];
    f.render_widget(Paragraph::new(lineas).alignment(Alignment::Center), inner);
}

fn dibujar_modal_reaccion(f: &mut Frame, area: Rect, p: &Paleta) {
    let r = centrar_rect(area, 64.min(area.width.saturating_sub(4)), 5);
    f.render_widget(Clear, r);
    let bloque = Block::default()
        .title(" Reaccionar al mensaje ")
        .title_alignment(Alignment::Center)
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(p.acento))
        .style(Style::default().bg(p.panel).fg(p.texto));
    let inner = bloque.inner(r);
    f.render_widget(bloque, r);

    let mut spans = Vec::new();
    for (i, e) in REACCIONES_RAPIDAS.iter().enumerate() {
        spans.push(Span::styled(
            format!("[{}]", i + 1),
            Style::default().fg(p.acento).add_modifier(Modifier::BOLD),
        ));
        spans.push(Span::styled(format!("{e}  "), Style::default().fg(p.texto)));
    }
    let lineas = vec![
        Line::from(spans),
        Line::from(Span::styled(
            "[0] Quitar reacción   ·   [Esc] Cancelar",
            Style::default().fg(p.tenue),
        )),
    ];
    f.render_widget(Paragraph::new(lineas).alignment(Alignment::Center), inner);
}

fn dibujar_modal_visor(f: &mut Frame, app: &App, area: Rect, p: &Paleta) {
    let r = centrar_rect(
        area,
        area.width.saturating_sub(4),
        area.height.saturating_sub(2),
    );
    f.render_widget(Clear, r);
    let bloque = Block::default()
        .title(format!(" 🖼  {} ", app.visor_titulo))
        .title_alignment(Alignment::Center)
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(p.acento))
        .style(Style::default().bg(p.canvas).fg(p.texto));
    let inner = bloque.inner(r);
    f.render_widget(bloque, r);

    if let Some(img) = app.imagenes.get(&app.visor_clave) {
        let lineas = imagen_a_lineas(img);
        let top_pad = inner.height.saturating_sub(lineas.len() as u16) / 2;
        let rect_img = Rect::new(
            inner.x,
            inner.y + top_pad,
            inner.width,
            inner.height.saturating_sub(top_pad),
        );
        f.render_widget(
            Paragraph::new(lineas).alignment(Alignment::Center),
            rect_img,
        );
    } else {
        f.render_widget(
            Paragraph::new(Span::styled(
                "Cargando imagen en alta resolución…",
                Style::default().fg(p.aviso),
            ))
            .alignment(Alignment::Center),
            Rect::new(inner.x, inner.y + inner.height / 2, inner.width, 1),
        );
    }
}

fn dibujar_modal_archivos(f: &mut Frame, app: &App, area: Rect, p: &Paleta) {
    let r = centrar_rect(
        area,
        (area.width * 7 / 10).clamp(44, 80),
        (area.height * 7 / 10).clamp(12, 26),
    );
    f.render_widget(Clear, r);
    let titulo = format!(
        " Enviar archivo · {} ",
        recortar_ancho(&app.dir_archivos.to_string_lossy(), 42)
    );
    let bloque = Block::default()
        .title(titulo)
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(p.acento))
        .style(Style::default().bg(p.panel).fg(p.texto));
    let inner = bloque.inner(r);
    f.render_widget(bloque, r);

    let visibles = inner.height.saturating_sub(1) as usize;
    let offset = app
        .sel_archivo
        .saturating_sub(visibles / 2)
        .min(app.entradas_archivos.len().saturating_sub(visibles));

    let mut lineas: Vec<Line> = Vec::new();
    for (idx, (etiqueta, _, es_dir)) in app
        .entradas_archivos
        .iter()
        .enumerate()
        .skip(offset)
        .take(visibles)
    {
        let sel = idx == app.sel_archivo;
        let style = if sel {
            Style::default()
                .fg(p.acento_oscuro)
                .bg(p.acento)
                .add_modifier(Modifier::BOLD)
        } else if *es_dir {
            Style::default().fg(p.check_leido).bg(p.panel)
        } else {
            Style::default().fg(p.texto).bg(p.panel)
        };
        lineas.push(Line::from(Span::styled(
            format!(" {} ", recortar_ancho(etiqueta, inner.width as usize - 2)),
            style,
        )));
    }
    f.render_widget(Paragraph::new(lineas), inner);

    if inner.height >= 2 {
        let pie = format!(
            " Filtro: {}  ·  ⏎ Elegir  ·  ← Subir  ·  Esc Cancelar",
            app.filtro_archivo
        );
        f.render_widget(
            Paragraph::new(Span::styled(pie, Style::default().fg(p.tenue).bg(p.sidebar))),
            Rect::new(inner.x, inner.y + inner.height - 1, inner.width, 1),
        );
    }
}

fn dibujar_modal_cuentas(f: &mut Frame, app: &App, area: Rect, p: &Paleta) {
    let w = 72u16.min(area.width.saturating_sub(4)).max(46);
    let h = 16u16.min(area.height.saturating_sub(2)).max(13);
    let r = centrar_rect(area, w, h);
    f.render_widget(Clear, r);

    let bloque = Block::default()
        .title(" ◈ Cuentas · WhatsApp + Telegram ")
        .title_alignment(Alignment::Center)
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(p.acento))
        .style(Style::default().bg(p.sidebar).fg(p.texto));
    let inner = bloque.inner(r);
    f.render_widget(bloque, r);

    let filas = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(2), // Subtítulo
            Constraint::Min(8),    // Tarjetas WA y TG
            Constraint::Length(2), // Pie
        ])
        .split(inner);

    f.render_widget(
        Paragraph::new(Line::from(Span::styled(
            "Conecta solo WhatsApp, solo Telegram o ambas cuentas a la vez",
            Style::default().fg(p.tenue),
        )))
        .alignment(Alignment::Center),
        filas[0],
    );

    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
        .split(filas[1]);

    // Tarjeta WhatsApp
    let col_wa = Color::Rgb(37, 211, 102);
    let wa_bloque = Block::default()
        .title(" [1] WhatsApp ")
        .title_alignment(Alignment::Center)
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(if app.cuenta_wa.en_linea() {
            col_wa
        } else {
            p.borde
        }))
        .style(Style::default().bg(p.panel).fg(p.texto));
    let wa_inner = wa_bloque.inner(cols[0]);
    f.render_widget(wa_bloque, cols[0]);

    let (wa_estado, wa_col) = match app.cuenta_wa.estado.as_str() {
        "online" => ("● Conectado", col_wa),
        "connecting" => ("◌ Conectando…", p.aviso),
        "qr" | "pair_code" => ("◌ Esperando vinculación", p.aviso),
        "offline" => ("○ Reconectando…", p.aviso),
        _ => ("○ No vinculado", p.tenue),
    };
    let wa_info = if !app.cuenta_wa.etiqueta.is_empty() {
        app.cuenta_wa.etiqueta.clone()
    } else if !app.cuenta_wa.telefono.is_empty() {
        app.cuenta_wa.telefono.clone()
    } else {
        "Escaneo QR o código telefónico".into()
    };
    let wa_accion = if app.cuenta_wa.activa() {
        Line::from(vec![
            Span::styled("[w] ", Style::default().fg(p.peligro).add_modifier(Modifier::BOLD)),
            Span::styled("Cerrar sesión", Style::default().fg(p.tenue)),
        ])
    } else {
        Line::from(vec![
            Span::styled("[1] ", Style::default().fg(col_wa).add_modifier(Modifier::BOLD)),
            Span::styled("Vincular WhatsApp", Style::default().fg(p.texto)),
        ])
    };
    f.render_widget(
        Paragraph::new(vec![
            Line::from(""),
            Line::from(Span::styled(
                wa_estado,
                Style::default().fg(wa_col).add_modifier(Modifier::BOLD),
            )),
            Line::from(Span::styled(wa_info, Style::default().fg(p.tenue))),
            Line::from(""),
            wa_accion,
        ])
        .alignment(Alignment::Center),
        wa_inner,
    );

    // Tarjeta Telegram
    let col_tg = Color::Rgb(42, 171, 238);
    let tg_bloque = Block::default()
        .title(" [2] Telegram ")
        .title_alignment(Alignment::Center)
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(if app.cuenta_tg.en_linea() {
            col_tg
        } else {
            p.borde
        }))
        .style(Style::default().bg(p.panel).fg(p.texto));
    let tg_inner = tg_bloque.inner(cols[1]);
    f.render_widget(tg_bloque, cols[1]);

    let (tg_estado, tg_col) = match app.cuenta_tg.estado.as_str() {
        "online" => ("● Conectado", col_tg),
        "connecting" => ("◌ Conectando…", p.aviso),
        "need_code" => ("◌ Esperando código", p.aviso),
        "need_password" => ("◌ Esperando clave 2FA", p.aviso),
        "offline" => ("○ Reconectando…", p.aviso),
        _ => ("○ No vinculado", p.tenue),
    };
    let tg_info = if !app.cuenta_tg.etiqueta.is_empty() {
        app.cuenta_tg.etiqueta.clone()
    } else if !app.cuenta_tg.telefono.is_empty() {
        app.cuenta_tg.telefono.clone()
    } else {
        "MTProto nativo (my.telegram.org)".into()
    };
    let tg_accion = if app.cuenta_tg.activa() {
        Line::from(vec![
            Span::styled("[t] ", Style::default().fg(p.peligro).add_modifier(Modifier::BOLD)),
            Span::styled("Cerrar sesión", Style::default().fg(p.tenue)),
        ])
    } else {
        Line::from(vec![
            Span::styled("[2] ", Style::default().fg(col_tg).add_modifier(Modifier::BOLD)),
            Span::styled("Conectar Telegram", Style::default().fg(p.texto)),
        ])
    };
    f.render_widget(
        Paragraph::new(vec![
            Line::from(""),
            Line::from(Span::styled(
                tg_estado,
                Style::default().fg(tg_col).add_modifier(Modifier::BOLD),
            )),
            Line::from(Span::styled(tg_info, Style::default().fg(p.tenue))),
            Line::from(""),
            tg_accion,
        ])
        .alignment(Alignment::Center),
        tg_inner,
    );

    let pie = if app.es_demo || app.cuenta_wa.activa() || app.cuenta_tg.activa() || !app.chats.is_empty() {
        "[1] WhatsApp  ·  [2] Telegram  ·  [Esc] Volver  ·  [^Q] Salir"
    } else {
        "[1] Vincular WhatsApp  ·  [2] Conectar Telegram  ·  [^Q] Salir"
    };
    f.render_widget(
        Paragraph::new(Line::from(Span::styled(pie, Style::default().fg(p.tenue))))
            .alignment(Alignment::Center),
        filas[2],
    );
}

fn dibujar_modal_login_telegram(f: &mut Frame, app: &App, area: Rect, p: &Paleta) {
    let col_tg = Color::Rgb(42, 171, 238);
    let w = 64u16.min(area.width.saturating_sub(4)).max(44);
    let h = match app.tg_paso {
        PasoLoginTg::Credenciales => 17,
        PasoLoginTg::Codigo | PasoLoginTg::Password2FA => 10,
    };
    let r = centrar_rect(area, w, h.min(area.height.saturating_sub(2)));
    f.render_widget(Clear, r);

    let titulo = match app.tg_paso {
        PasoLoginTg::Credenciales => " Conectar Telegram · Paso 1/2 ",
        PasoLoginTg::Codigo => " Conectar Telegram · Código ",
        PasoLoginTg::Password2FA => " Conectar Telegram · Verificación 2FA ",
    };
    let bloque = Block::default()
        .title(titulo)
        .title_alignment(Alignment::Center)
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(col_tg))
        .style(Style::default().bg(p.panel).fg(p.texto));
    let inner = bloque.inner(r);
    f.render_widget(bloque, r);

    match app.tg_paso {
        PasoLoginTg::Credenciales => {
            let campo = |idx: usize, etiqueta: &str, val: &str, placeholder: &str| {
                let activo = app.tg_campo == idx;
                let pref = if activo { "▸ " } else { "  " };
                let col_lbl = if activo { col_tg } else { p.tenue };
                let texto = if val.is_empty() && !activo {
                    Span::styled(placeholder.to_string(), Style::default().fg(p.tenue))
                } else {
                    Span::styled(
                        format!("{val}{}", if activo { "▍" } else { "" }),
                        Style::default()
                            .fg(p.texto)
                            .add_modifier(if activo { Modifier::BOLD } else { Modifier::empty() }),
                    )
                };
                Line::from(vec![
                    Span::styled(
                        format!("{pref}{etiqueta:<12}"),
                        Style::default().fg(col_lbl).add_modifier(Modifier::BOLD),
                    ),
                    texto,
                ])
            };

            let lineas = vec![
                Line::from(Span::styled(
                    "Obtén API ID y API Hash gratis en https://my.telegram.org/apps",
                    Style::default().fg(p.tenue),
                )),
                Line::from(Span::styled(
                    "(Se guardan localmente para no pedirlos de nuevo)",
                    Style::default().fg(p.tenue),
                )),
                Line::from(""),
                campo(0, "API ID:", &app.tg_api_id, "ej. 12345678"),
                Line::from(""),
                campo(1, "API Hash:", &app.tg_api_hash, "32 caracteres hexadecimales"),
                Line::from(""),
                campo(2, "Teléfono:", &app.tg_telefono, "ej. +584121234567"),
                Line::from(""),
                Line::from(Span::styled(
                    "[Tab / ↑↓] Cambiar campo  ·  [⏎] Enviar código  ·  [Esc] Volver",
                    Style::default().fg(p.tenue),
                )),
            ];
            f.render_widget(Paragraph::new(lineas), inner);
        }
        PasoLoginTg::Codigo => {
            let lineas = vec![
                Line::from(""),
                Line::from(Span::styled(
                    "Telegram envió un código a tu app o SMS. Escríbelo aquí:",
                    Style::default().fg(p.tenue),
                )),
                Line::from(""),
                Line::from(Span::styled(
                    format!("  {}▍", app.tg_codigo),
                    Style::default()
                        .fg(col_tg)
                        .add_modifier(Modifier::BOLD),
                )),
                Line::from(""),
                Line::from(Span::styled(
                    "[⏎] Confirmar código   ·   [Esc] Cancelar",
                    Style::default().fg(p.tenue),
                )),
            ];
            f.render_widget(Paragraph::new(lineas).alignment(Alignment::Center), inner);
        }
        PasoLoginTg::Password2FA => {
            let masked = "•".repeat(app.tg_password.chars().count());
            let lineas = vec![
                Line::from(""),
                Line::from(Span::styled(
                    "Tu cuenta tiene verificación en dos pasos (2FA):",
                    Style::default().fg(p.tenue),
                )),
                Line::from(""),
                Line::from(Span::styled(
                    format!("  {masked}▍"),
                    Style::default()
                        .fg(col_tg)
                        .add_modifier(Modifier::BOLD),
                )),
                Line::from(""),
                Line::from(Span::styled(
                    "[⏎] Iniciar sesión   ·   [Esc] Cancelar",
                    Style::default().fg(p.tenue),
                )),
            ];
            f.render_widget(Paragraph::new(lineas).alignment(Alignment::Center), inner);
        }
    }
}

fn dibujar_modal_telefono(f: &mut Frame, app: &App, area: Rect, p: &Paleta) {
    let r = centrar_rect(area, 56.min(area.width.saturating_sub(4)), 7);
    f.render_widget(Clear, r);
    let bloque = Block::default()
        .title(" Vincular con número de teléfono ")
        .title_alignment(Alignment::Center)
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(p.acento))
        .style(Style::default().bg(p.panel).fg(p.texto));
    let inner = bloque.inner(r);
    f.render_widget(bloque, r);

    let lineas = vec![
        Line::from(Span::styled(
            "Ingresa tu número con código de país (ej. +584121234567):",
            Style::default().fg(p.tenue),
        )),
        Line::from(""),
        Line::from(Span::styled(
            format!("  {}▍", app.telefono_input),
            Style::default()
                .fg(p.texto)
                .add_modifier(Modifier::BOLD),
        )),
        Line::from(""),
        Line::from(Span::styled(
            "[⏎] Obtener código de 8 dígitos   ·   [Esc] Volver al QR",
            Style::default().fg(p.tenue),
        )),
    ];
    f.render_widget(Paragraph::new(lineas).alignment(Alignment::Center), inner);
}

fn dibujar_modal_ayuda(f: &mut Frame, area: Rect, p: &Paleta) {
    let r = centrar_rect(area, 78.min(area.width.saturating_sub(4)), 25);
    f.render_widget(Clear, r);
    let bloque = Block::default()
        .title(" Atajos de termi-chat ")
        .title_alignment(Alignment::Center)
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(p.acento))
        .style(Style::default().bg(p.panel).fg(p.texto));
    let inner = bloque.inner(r);
    f.render_widget(bloque, r);

    let atajos = [
        ("F3", "Gestor de cuentas (WhatsApp, Telegram o ambos)"),
        ("Tab", "Alternar foco entre Menú Lateral y Chat"),
        ("↑ / ↓ (en Sidebar)", "Desplazarse entre chats · ← / → Chats / Archivados"),
        ("p (en Sidebar)", "Filtrar plataforma: Todos / WhatsApp / Telegram"),
        ("r / R (en Sidebar)", "Marcar chat como leído / Marcar todos como leídos"),
        ("a (en Sidebar) / ^A", "Archivar chat / Alternar pestaña Archivados"),
        ("↑ / ↓ (en Chat)", "Seleccionar mensaje uno por uno (con auto-scroll)"),
        ("Shift+↑ / Shift+↓", "Seleccionar varios mensajes o archivos a la vez"),
        ("Escribir sobre msg", "Responder citando el mensaje seleccionado"),
        ("Ctrl+Y / Alt+C", "Copiar (texto, imagen, archivo o lote compilado)"),
        ("Clic derecho en msg", "Copiar directo al portapapeles"),
        ("Ctrl+K / Alt+P", "Copiar ruta del archivo o hilo como texto plano"),
        ("Enter (caja vacía)", "Reproducir nota de voz / ampliar foto / ver video"),
        ("Ctrl+E / Alt+R", "Reaccionar al mensaje seleccionado"),
        ("Ctrl+S / Alt+V", "Cambiar velocidad de nota de voz (1x / 1.5x / 2x)"),
        ("Ctrl+O / Ctrl+D", "Abrir en Vista Previa / Eliminar mensaje propio"),
        ("Ctrl+G / Ctrl+T", "Grabar nota de voz / Adjuntar archivo"),
        ("/  o  Ctrl+F", "Buscar conversaciones (activas y archivadas)"),
        ("Ctrl+U / Ctrl+L", "Siguiente no leído / Ocultar sidebar"),
        ("F2 / ^N / ^Q", "Cambiar tema / Notificaciones / Salir"),
    ];

    let mut lineas: Vec<Line> = Vec::new();
    for (k, d) in atajos {
        lineas.push(Line::from(vec![
            Span::styled(
                format!("  {k:<22}"),
                Style::default().fg(p.acento).add_modifier(Modifier::BOLD),
            ),
            Span::styled(d, Style::default().fg(p.texto)),
        ]));
    }
    lineas.push(Line::from(""));
    lineas.push(Line::from(Span::styled(
        "  Pulsa Esc o Enter para cerrar",
        Style::default().fg(p.tenue),
    )));
    f.render_widget(Paragraph::new(lineas), inner);
}

fn centrar_rect(area: Rect, w: u16, h: u16) -> Rect {
    let x = area.x + area.width.saturating_sub(w) / 2;
    let y = area.y + area.height.saturating_sub(h) / 2;
    Rect::new(x, y, w.min(area.width), h.min(area.height))
}

fn recortar_ancho(s: &str, max_w: usize) -> String {
    if max_w == 0 {
        return String::new();
    }
    if s.width() <= max_w {
        return s.to_string();
    }
    let mut out = String::new();
    let mut w = 0;
    let limite = max_w.saturating_sub(1);
    for ch in s.chars() {
        let cw = ch.width().unwrap_or(0);
        if w + cw > limite {
            break;
        }
        out.push(ch);
        w += cw;
    }
    out.push('…');
    out
}

fn cortar_desde_ancho(s: &str, skip_w: usize, max_w: usize) -> String {
    let mut out = String::new();
    let mut visto = 0;
    let mut tomado = 0;
    for ch in s.chars() {
        let cw = ch.width().unwrap_or(0);
        if visto + cw <= skip_w {
            visto += cw;
            continue;
        }
        if tomado + cw > max_w {
            break;
        }
        out.push(ch);
        tomado += cw;
    }
    out
}

fn envolver_texto(texto: &str, max_w: usize) -> Vec<String> {
    let max_w = max_w.max(8);
    let mut out = Vec::new();
    for parrafo in texto.split('\n') {
        if parrafo.is_empty() {
            out.push(String::new());
            continue;
        }
        let mut linea = String::new();
        let mut w = 0;
        for palabra in parrafo.split_whitespace() {
            let pw = palabra.width();
            if w > 0 && w + 1 + pw > max_w {
                out.push(linea);
                linea = String::new();
                w = 0;
            }
            if pw > max_w {
                if !linea.is_empty() {
                    out.push(linea);
                    linea = String::new();
                    w = 0;
                }
                for ch in palabra.chars() {
                    let cw = ch.width().unwrap_or(0);
                    if w + cw > max_w && !linea.is_empty() {
                        out.push(linea);
                        linea = String::new();
                        w = 0;
                    }
                    linea.push(ch);
                    w += cw;
                }
            } else {
                if w > 0 {
                    linea.push(' ');
                    w += 1;
                }
                linea.push_str(palabra);
                w += pw;
            }
        }
        if !linea.is_empty() {
            out.push(linea);
        }
    }
    if out.is_empty() {
        out.push(String::new());
    }
    out
}
