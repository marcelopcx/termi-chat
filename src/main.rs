mod app;
mod audio;
mod estado;
mod medios;
mod portapapeles;
mod puente;
mod tipos;
mod ui;

use app::App;
use ratatui::{
    backend::CrosstermBackend,
    crossterm::{
        event::{
            self, DisableFocusChange, DisableMouseCapture, EnableFocusChange, EnableMouseCapture,
            Event, KeyEventKind,
        },
        execute,
        terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
    },
    Terminal,
};
use std::{io, time::Duration};

fn main() -> io::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "-h" || a == "--help") {
        println!(
            "termi-chat {} — Cliente de WhatsApp y Telegram para la terminal\n\n\
             Uso:\n  termi-chat              Inicia termi-chat (F3 para conectar WhatsApp y/o Telegram)\n  \
             termi-chat --demo       Abre una vista previa interactiva multi-cuenta\n  \
             termi-chat --logout     Cierra todas las sesiones guardadas (WhatsApp y Telegram)\n  \
             termi-chat --logout-wa  Cierra solo la sesión de WhatsApp\n  \
             termi-chat --logout-tg  Cierra solo la sesión de Telegram\n",
            env!("CARGO_PKG_VERSION")
        );
        return Ok(());
    }

    if args.iter().any(|a| a == "--logout") {
        let dir = tipos::data_dir();
        let _ = std::fs::remove_file(dir.join("session.db"));
        let _ = std::fs::remove_file(dir.join("tg_session.json"));
        println!("Sesiones de WhatsApp y Telegram cerradas. Ejecuta 'termi-chat' para vincular de nuevo.");
        return Ok(());
    }
    if args.iter().any(|a| a == "--logout-wa") {
        let dir = tipos::data_dir();
        let _ = std::fs::remove_file(dir.join("session.db"));
        println!("Sesión de WhatsApp cerrada.");
        return Ok(());
    }
    if args.iter().any(|a| a == "--logout-tg") {
        let dir = tipos::data_dir();
        let _ = std::fs::remove_file(dir.join("tg_session.json"));
        println!("Sesión de Telegram cerrada.");
        return Ok(());
    }

    let demo = args.iter().any(|a| a == "--demo");

    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(
        stdout,
        EnterAlternateScreen,
        EnableMouseCapture,
        EnableFocusChange
    )?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;
    terminal.clear()?;

    let mut app = App::nuevo(demo);

    let res = ejecutar_bucle(&mut terminal, &mut app);

    disable_raw_mode()?;
    execute!(
        terminal.backend_mut(),
        LeaveAlternateScreen,
        DisableMouseCapture,
        DisableFocusChange
    )?;
    terminal.show_cursor()?;

    res
}

fn ejecutar_bucle(
    terminal: &mut Terminal<CrosstermBackend<io::Stdout>>,
    app: &mut App,
) -> io::Result<()> {
    loop {
        app.procesar_eventos_async();

        if let Some(meta) = app.visor_hd_pendiente.take() {
            let accion = medios::mostrar_imagen_hd_terminal(&meta);
            app.completar_visor_hd(meta.ruta, meta.tipo, accion);
            terminal.clear()?;
        }

        if let Some(meta) = app.video_pendiente.take() {
            disable_raw_mode()?;
            execute!(
                terminal.backend_mut(),
                DisableMouseCapture,
                DisableFocusChange
            )?;
            let accion = medios::reproducir_video_en_terminal(&meta);
            enable_raw_mode()?;
            execute!(
                terminal.backend_mut(),
                EnableMouseCapture,
                EnableFocusChange
            )?;
            app.completar_visor_hd(meta.ruta, meta.tipo, accion);
            terminal.clear()?;
        }

        terminal.draw(|f| ui::dibujar(f, app))?;

        if app.salir {
            break;
        }

        if event::poll(Duration::from_millis(33))? {
            match event::read()? {
                Event::Key(k) if k.kind == KeyEventKind::Press => app.manejar_tecla(k),
                Event::Mouse(m) => app.manejar_raton(m),
                Event::FocusGained => app.set_foco_terminal(true),
                Event::FocusLost => app.set_foco_terminal(false),
                _ => {}
            }
        }
    }
    Ok(())
}
