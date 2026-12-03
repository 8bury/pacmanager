mod app;
mod design;
use pacmanager::backend;
use pacmanager::i18n::LangPreference;

fn main() -> eframe::Result {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if backend::transaction_helper(&args) {
        return Ok(());
    }
    if args.iter().any(|arg| arg == "--help" || arg == "-h") {
        println!(
            "PacManager\n\nUso: pacmanager [--theme light|dark|system] [--lang pt|en|system] [--demo] [--demo-app NOME] [--demo-tab ABA] [--demo-search TEXTO] [--demo-expand IDS] [--demo-confirm] [--demo-select] [--demo-settings] [--demo-toast ESTADO] [--check] [--help]\n  --theme Escolhe o tema nesta execução, sem salvar.\n  --lang  Escolhe o idioma nesta execução, sem salvar.\n  --check Verifica o backend sem alterar pacotes.\n  --demo  Abre uma prévia com dados fictícios, sem consultar ou alterar o sistema.\n  --demo-tab ABA Abre a prévia em explore, installed, updates, news, categories ou maintenance.\n  --demo-expand IDS Abre seções e notícias na prévia, separadas por vírgula: orphans, cache, pacnew, history, news1, news2, comments (os comentários do pacote do AUR aberto).\n  --demo-select Seleciona as duas primeiras atualizações do AUR na prévia.\n  --demo-settings Abre o popover de ajustes na prévia.\n  --demo-toast ESTADO Mostra o aviso de status na prévia: running, done ou failed."
        );
        return Ok(());
    }
    if args.iter().any(|arg| arg == "--check") && !args.iter().any(|arg| arg == "--demo") {
        let capabilities = backend::capabilities();
        println!(
            "pacman={} yay={} paru={} checkupdates={} paccache={} terminal={}",
            capabilities.pacman,
            capabilities.yay,
            capabilities.paru,
            capabilities.checkupdates,
            capabilities.paccache,
            capabilities.terminal
        );
        println!("terminais: {}", capabilities.terminals.join(", "));
        let mut failed = false;
        match pacmanager::catalog::load() {
            Ok(catalog) => {
                println!("catálogo: {} aplicativos", catalog.packages.len());
                println!("popularidade disponível: {}", catalog.popularity_available);
                for warning in catalog.warnings {
                    eprintln!("catálogo: {warning}");
                }
            }
            Err(error) => {
                eprintln!("catálogo: {error}");
                failed = true;
            }
        }
        for (name, result) in [
            ("instalados", backend::installed()),
            ("busca firefox", backend::search("firefox", false)),
            ("atualizações", backend::updates()),
        ] {
            match result {
                Ok(packages) => println!("{name}: {} pacotes", packages.len()),
                Err(error) => {
                    eprintln!("{name}: {error}");
                    failed = true;
                }
            }
        }
        if failed {
            std::process::exit(1);
        }
        return Ok(());
    }
    let demo = args.iter().any(|arg| arg == "--demo");
    let theme = args.iter().position(|arg| arg == "--theme").map(|index| {
        match args.get(index + 1).map(String::as_str) {
            Some("light") => pacmanager::config::ThemeSetting::Light,
            Some("dark") => pacmanager::config::ThemeSetting::Dark,
            Some("system") => pacmanager::config::ThemeSetting::System,
            _ => {
                eprintln!("--theme espera light, dark ou system");
                std::process::exit(2);
            }
        }
    });
    let demo_app = args
        .iter()
        .position(|arg| arg == "--demo-app")
        .and_then(|index| args.get(index + 1))
        .cloned();
    let demo_tab = args
        .iter()
        .position(|arg| arg == "--demo-tab")
        .and_then(|index| args.get(index + 1))
        .cloned();
    let demo_search = args
        .iter()
        .position(|arg| arg == "--demo-search")
        .and_then(|index| args.get(index + 1))
        .cloned();
    let demo_expand = args
        .iter()
        .position(|arg| arg == "--demo-expand")
        .and_then(|index| args.get(index + 1))
        .cloned();
    let demo_confirm = args.iter().any(|arg| arg == "--demo-confirm");
    let demo_select = args.iter().any(|arg| arg == "--demo-select");
    let demo_settings = args.iter().any(|arg| arg == "--demo-settings");
    let demo_toast = args
        .iter()
        .position(|arg| arg == "--demo-toast")
        .and_then(|index| args.get(index + 1))
        .cloned();
    let lang = args.iter().position(|arg| arg == "--lang").map(|index| {
        match args.get(index + 1).map(String::as_str) {
            Some("pt") => LangPreference::PtBr,
            Some("en") => LangPreference::En,
            Some("system") => LangPreference::System,
            _ => {
                eprintln!("--lang espera pt, en ou system");
                std::process::exit(2);
            }
        }
    });
    if demo_tab.as_deref().is_some_and(|tab| {
        ![
            "explore",
            "installed",
            "updates",
            "news",
            "categories",
            "maintenance",
        ]
        .contains(&tab)
    }) {
        eprintln!("--demo-tab espera explore, installed, updates, news, categories ou maintenance");
        std::process::exit(2);
    }
    if demo_toast
        .as_deref()
        .is_some_and(|state| !["running", "done", "failed"].contains(&state))
    {
        eprintln!("--demo-toast espera running, done ou failed");
        std::process::exit(2);
    }
    if (demo_app.is_some()
        || demo_tab.is_some()
        || demo_search.is_some()
        || demo_expand.is_some()
        || demo_confirm
        || demo_select
        || demo_settings
        || demo_toast.is_some())
        && !demo
    {
        eprintln!(
            "--demo-app, --demo-tab, --demo-search, --demo-expand, --demo-confirm, --demo-select, --demo-settings e --demo-toast requerem --demo"
        );
        std::process::exit(2);
    }
    let icon = image::load_from_memory(include_bytes!("../assets/icons/pacmanager.png"))
        .expect("bundled application icon must be a valid PNG")
        .into_rgba8();
    let icon = eframe::egui::IconData {
        width: icon.width(),
        height: icon.height(),
        rgba: icon.into_raw(),
    };
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("PacManager")
            .with_app_id("pacmanager")
            .with_icon(icon)
            .with_inner_size([1100.0, 760.0])
            .with_min_inner_size([800.0, 520.0]),
        // No Wayland, o compositor pode reter callbacks de frames de janelas
        // sem foco ou ocultas. Esperar VSync em eglSwapBuffers bloqueia a
        // thread que precisa responder aos pings do compositor, e a janela
        // aparece como "não respondendo".
        glow_options: eframe::egui_glow::GlowConfiguration {
            vsync: false,
            ..Default::default()
        },
        ..Default::default()
    };
    eframe::run_native(
        "PacManager",
        options,
        Box::new(move |cc| {
            let mut store = app::Store::new(cc, demo);
            if let Some(lang) = lang {
                store.apply_language(lang, false);
            }
            if let Some(theme) = theme {
                store.apply_theme(theme, false);
            }
            if let Some(tab) = &demo_tab {
                store.open_demo_tab(tab);
            }
            if let Some(list) = &demo_expand {
                store.open_demo_expand(list);
            }
            if let Some(query) = &demo_search {
                store.open_demo_search(query);
            }
            if let Some(name) = &demo_app {
                store.open_demo_package(name);
            }
            if demo_confirm {
                store.open_demo_confirmation();
            }
            if demo_select {
                store.open_demo_select();
            }
            if demo_settings {
                store.open_demo_settings();
            }
            if let Some(state) = &demo_toast {
                store.open_demo_toast(state);
            }
            Ok(Box::new(store))
        }),
    )
}
