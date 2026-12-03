use crate::design;
use eframe::egui::{self, Color32, Rect, RichText};
use pacmanager::{
    aur_comments, backend, catalog, config,
    i18n::{self, Lang, LangPreference},
    maintenance,
    model::{
        AurInfo, AurPopularity, CacheTarget, Capabilities, Operation, OptionalDep, Package,
        PackageDetails, Source,
    },
    news,
};
use std::{
    collections::{HashMap, HashSet},
    sync::mpsc::{self, Receiver, Sender},
    time::{Duration, Instant},
};

/// How many screenshots the package page keeps in memory at once.
const SCREENSHOT_LIMIT: usize = 4;
/// Maximum width of the sidebar preferences menu.
/// Maximum height of the sidebar preferences menu before it scrolls.
/// Stable ids of the Maintenance sections, in page order. They are stored in
/// the configuration to remember which sections the user keeps open.
const MAINTENANCE_SECTIONS: [&str; 4] = ["orphans", "cache", "pacnew", "history"];
/// Altura do cabeçalho de uma seção da manutenção, como no protótipo.
const MAINTENANCE_HEADER_HEIGHT: f32 = 56.0;
/// Altura das linhas abertas de uma seção.
const MAINTENANCE_ROW_HEIGHT: f32 = 44.0;
/// Recuo das linhas abertas e dos separadores dentro de uma seção.
const MAINTENANCE_ROW_INDENT: f32 = 54.0;
/// Espaço entre duas seções da manutenção.
const MAINTENANCE_GROUP_GAP: f32 = 12.0;
/// How many read news links the configuration remembers.
const NEWS_READ_LIMIT: usize = 200;
/// Largura da coluna da lista na página de Notícias.
const NEWS_LIST_WIDTH: f32 = 300.0;
/// Largura máxima do texto de um artigo de notícia, em pontos.
const NEWS_READING_WIDTH: f32 = 620.0;
/// Abaixo desta largura a página de Notícias mostra a lista ou o artigo, um
/// por vez, porque as duas colunas não cabem lado a lado.
const NEWS_SPLIT_WIDTH: f32 = 700.0;
/// Altura de linha do corpo de um artigo.
const NEWS_BODY_LINE: f32 = 20.0;
/// Altura de linha do título de um artigo.
const NEWS_TITLE_LINE: f32 = 28.0;
/// Altura de linha do título de um item da lista.
const NEWS_ITEM_LINE: f32 = 17.0;
/// Recuo de um item de lista dentro do artigo.
const NEWS_LIST_INDENT: f32 = 20.0;
/// Centro do marcador de um item de lista, medido da margem do texto.
const NEWS_BULLET_CENTER: f32 = 7.0;
/// Raio do marcador de um item de lista do artigo.
const NEWS_BULLET_RADIUS: f32 = 1.7;
/// Faixa de informações da página do pacote: os dois fios de 1 px, 14 px de
/// recuo no topo e na base e três linhas de 13, 22 e 14 px.
const INFO_STRIP_HEIGHT: f32 = 85.0;
/// Largura fixa da coluna de informação da página do pacote.
const INFO_COLUMN_WIDTH: f32 = 240.0;
/// Espaço entre as duas colunas do corpo da página do pacote.
const COLUMN_GAP: f32 = 40.0;
/// Abaixo desta largura a coluna de informação desce para baixo da descrição.
const STACKED_COLUMNS_WIDTH: f32 = 760.0;
/// Quantos nomes aparecem antes do atalho que mostra todas as dependências.
const COLLAPSE_LIMIT: usize = 16;
/// Recuo à direita do comando de instalação: os 24 px do glifo de copiar e 8 px
/// de respiro até o texto.
const INSTALL_COPY_WIDTH: f32 = 32.0;
/// Respiro lateral mínimo dos valores da faixa: nenhum encosta nos fios.
const STAT_SIDE_PADDING: f32 = 16.0;
/// Abaixo desta largura por coluna a faixa dispensa as colunas opcionais, para
/// o valor não ser cortado numa janela estreita.
const STAT_MIN_COLUMN_WIDTH: f32 = 112.0;
/// Deslocamento da primeira linha de um texto com entrelinha maior que a fonte:
/// o egui alinha os glifos no topo da caixa de linha, o protótipo no meio dela.
const BODY_FIRST_LINE_OFFSET: f32 = 2.0;
/// Quanto tempo o aviso de status fica na tela antes de sumir sozinho.
const TOAST_LIFETIME: f64 = 4.0;
/// Duração do surgimento do aviso: aparecer some por fade e sobe 8 px.
const TOAST_APPEAR: f32 = 0.18;
/// Distância do aviso até a borda inferior da janela.
const TOAST_MARGIN: f32 = 24.0;
/// Acima disso o texto do aviso é cortado com reticências.
const TOAST_MAX_WIDTH: f32 = 420.0;

/// Estado do aviso flutuante do rodapé.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ToastKind {
    /// Uma operação está no terminal e o aviso fica até ela terminar.
    Running,
    /// A operação terminou bem e o aviso some sozinho.
    Done,
    /// A operação falhou: o aviso espera o usuário fechar, porque o detalhe
    /// do erro aparece na própria página.
    Failed,
    /// Aviso sem operação, como o da prévia; some sozinho.
    Info,
}

impl ToastKind {
    /// Avisos que somem sozinhos depois de [`TOAST_LIFETIME`].
    fn auto_dismiss(self) -> bool {
        matches!(self, Self::Done | Self::Info)
    }
}

/// Aviso curto sobre a coluna de conteúdo, no lugar do antigo rodapé.
struct Toast {
    kind: ToastKind,
    text: String,
    /// Tempo do egui do primeiro quadro em que o aviso apareceu; mede a
    /// animação de entrada e o fechamento automático.
    shown_at: Option<f64>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Tab {
    Explore,
    Installed,
    Updates,
    News,
    Categories,
    Maintenance,
}
enum Message {
    Capabilities(Capabilities),
    Catalog(Result<catalog::Catalog, String>),
    Installed(Result<Vec<Package>, String>),
    Updates(Result<backend::Updates, String>),
    Search(u64, Result<(Vec<Package>, Option<String>), String>),
    Operation(Result<(), String>),
    News(Result<news::NewsFeed, String>),
    Details(u64, Result<PackageDetails, String>),
    /// Comentários do AUR, com o pedido e o deslocamento que os pediu.
    AurComments(u64, usize, Result<aur_comments::AurCommentsPage, String>),
    Screenshot(String, String, Result<Vec<u8>, String>),
    OptionalDep(String, Option<Package>),
    Maintenance(maintenance::MaintenanceReport),
}
pub struct Store {
    demo: bool,
    ctx: egui::Context,
    config: config::Config,
    /// Idioma gravado em disco. `--lang` muda só `config.language`, para que
    /// outras gravações (seções abertas, notícias lidas) não o tornem permanente.
    saved_language: LangPreference,
    /// Tema gravado em disco. `--theme` muda só `config.theme`, para que o
    /// popover mostre o tema em uso sem tornar a escolha permanente.
    saved_theme: config::ThemeSetting,
    lang: Lang,
    tab: Tab,
    query: String,
    aur: bool,
    all: bool,
    installed: Vec<Package>,
    installed_versions: HashMap<String, String>,
    updates: Vec<Package>,
    /// Atualizações que o `pacman.conf` manda ignorar: a atualização do sistema
    /// não as cumpre, então ficam fora da lista e da contagem.
    ignored_updates: Vec<Package>,
    /// Nomes das atualizações do AUR escolhidas para atualizar de uma vez.
    aur_selection: HashSet<String>,
    update_by_name: HashMap<String, Package>,
    demo_packages: Vec<Package>,
    catalog: catalog::Catalog,
    catalog_loading: bool,
    catalog_error: Option<String>,
    collection: Option<String>,
    results: Vec<Package>,
    expanded_packages: HashSet<String>,
    capabilities: Option<Capabilities>,
    sender: Sender<Message>,
    receiver: Receiver<Message>,
    search_id: u64,
    searching: bool,
    search_due: Option<Instant>,
    installed_loading: bool,
    updates_loading: bool,
    running: bool,
    /// Aviso flutuante de status; `None` quando não há nada a avisar.
    status: Option<Toast>,
    error: Option<String>,
    selected: Option<Package>,
    confirm: Option<Operation>,
    remove_recursive: bool,
    queue_install: Vec<Package>,
    queue_remove: Vec<Package>,
    queue_review: bool,
    /// Abre o popover de ajustes no próximo frame (Ctrl+, ou --demo-settings).
    settings_open: bool,
    pending_batch: bool,
    /// A operação em execução é a atualização em lote do AUR, cuja seleção
    /// some quando ela termina bem.
    pending_aur_updates: bool,
    news: news::NewsFeed,
    news_loading: bool,
    news_error: Option<String>,
    /// Link da notícia selecionada na página de Notícias.
    news_selected: Option<String>,
    /// Em janela estreita o artigo ocupa a coluna no lugar da lista.
    news_reading: bool,
    /// Link da notícia que o próximo frame deve trazer para o topo da tela.
    news_scroll_to: Option<String>,
    /// Seções abertas da página de manutenção, pelos ids de `MAINTENANCE_SECTIONS`.
    maintenance_open: HashSet<&'static str>,
    /// Filtro do histórico: 0 todas, 1 instalações, 2 atualizações, 3 remoções.
    history_filter: usize,
    /// Quantas transações do histórico aparecem antes de "Mostrar mais".
    history_limit: usize,
    maintenance: Option<maintenance::MaintenanceReport>,
    maintenance_loading: bool,
    details: Option<PackageDetails>,
    details_error: Option<String>,
    details_loading: bool,
    details_request_id: u64,
    /// Comentários do AUR do pacote aberto, na ordem em que a página os mostra.
    aur_comments: Vec<aur_comments::AurComment>,
    aur_comments_loading: bool,
    aur_comments_error: Option<String>,
    /// Deslocamento da próxima página de comentários a pedir ao AUR.
    aur_comments_next: usize,
    aur_comments_has_more: bool,
    aur_comments_request_id: u64,
    /// Traz os comentários para o topo no próximo frame (`--demo-expand
    /// comments`), para a captura mostrá-los.
    aur_comments_scroll: bool,
    deps_expanded: bool,
    screenshots: Vec<(String, egui::TextureHandle)>,
    screenshots_pending: HashSet<String>,
}
impl Store {
    pub fn new(cc: &eframe::CreationContext<'_>, demo: bool) -> Self {
        egui_extras::install_image_loaders(&cc.egui_ctx);
        design::install(&cc.egui_ctx);
        let config = config::load();
        let lang = i18n::resolve_lang(config.language);
        i18n::set_active_lang(lang);
        let _ = design::set_theme(&cc.egui_ctx, theme_preference(config.theme), false);
        let mut app = Self::state(demo);
        app.ctx = cc.egui_ctx.clone();
        app.saved_language = config.language;
        app.saved_theme = config.theme;
        app.config = config;
        if demo {
            discard_user_config(&mut app.config);
        }
        app.lang = lang;
        // Opens the sections the user left expanded, ignoring unknown ids.
        app.maintenance_open = MAINTENANCE_SECTIONS
            .iter()
            .copied()
            .filter(|id| app.config.maintenance_open.iter().any(|saved| saved == id))
            .collect();
        if demo {
            app.capabilities = Some(demo_capabilities());
            app.catalog = catalog::demo(
                app.demo_packages
                    .iter()
                    .filter(|p| p.source != Source::Aur && p.is_app)
                    .cloned()
                    .collect(),
            );
            app.results = app
                .demo_packages
                .clone()
                .into_iter()
                .filter(|p| p.source != Source::Aur)
                .collect();
            // Um pacote do AUR também instalado, para a prévia mostrar a
            // atualização por pacote ao lado das dos repositórios oficiais.
            if let Some(aur) = app
                .demo_packages
                .iter_mut()
                .find(|p| p.source == Source::Aur && p.is_app)
            {
                aur.installed_version = Some("0.9".into());
            }
            app.installed = app
                .demo_packages
                .clone()
                .into_iter()
                .filter(|p| p.installed_version.is_some())
                .collect();
            app.installed_versions = app
                .installed
                .iter()
                .filter_map(|p| p.installed_version.clone().map(|v| (p.name.clone(), v)))
                .collect();
            app.updates = app.installed.iter().filter(|p| p.is_app).cloned().collect();
            app.reindex_updates();
            // Um pacote que o `pacman.conf` ignora, para a prévia mostrar o grupo
            // separado do rodapé.
            app.ignored_updates = app
                .installed
                .iter()
                .find(|p| !p.is_app)
                .cloned()
                .into_iter()
                .collect();
            app.news = news::demo();
            app.maintenance = Some(maintenance::demo());
        } else {
            app.worker(|| Message::Capabilities(backend::capabilities()));
            app.catalog_loading = true;
            let prefer_pt = app.lang.is_pt();
            app.worker(move || Message::Catalog(catalog::load_for_lang(prefer_pt)));
            app.load_news();
            app.refresh();
        }
        app
    }
    fn state(demo: bool) -> Self {
        let (sender, receiver) = mpsc::channel();
        Self {
            demo,
            ctx: egui::Context::default(),
            config: config::Config::default(),
            saved_language: LangPreference::System,
            saved_theme: config::ThemeSetting::System,
            lang: i18n::resolve_lang(LangPreference::System),
            tab: Tab::Explore,
            query: String::new(),
            aur: false,
            all: false,
            installed: vec![],
            installed_versions: HashMap::new(),
            updates: vec![],
            ignored_updates: vec![],
            aur_selection: HashSet::new(),
            update_by_name: HashMap::new(),
            demo_packages: if demo { fixtures() } else { vec![] },
            catalog: catalog::Catalog::default(),
            catalog_loading: false,
            catalog_error: None,
            collection: None,
            results: vec![],
            expanded_packages: HashSet::new(),
            capabilities: None,
            sender,
            receiver,
            search_id: 0,
            searching: false,
            search_due: None,
            installed_loading: false,
            updates_loading: false,
            running: false,
            status: None,
            error: None,
            selected: None,
            confirm: None,
            remove_recursive: false,
            queue_install: vec![],
            queue_remove: vec![],
            queue_review: false,
            settings_open: false,
            pending_batch: false,
            pending_aur_updates: false,
            news: news::NewsFeed::default(),
            news_loading: false,
            news_error: None,
            news_selected: None,
            news_reading: false,
            news_scroll_to: None,
            maintenance_open: HashSet::new(),
            history_filter: 0,
            history_limit: 30,
            maintenance: None,
            maintenance_loading: false,
            details: None,
            details_error: None,
            details_loading: false,
            details_request_id: 0,
            aur_comments: vec![],
            aur_comments_loading: false,
            aur_comments_error: None,
            aur_comments_next: 0,
            aur_comments_has_more: false,
            aur_comments_request_id: 0,
            aur_comments_scroll: false,
            deps_expanded: false,
            screenshots: vec![],
            screenshots_pending: HashSet::new(),
        }
    }
    /// Interface text for the language in use.
    fn s(&self) -> &'static i18n::Strings {
        self.lang.strings()
    }
    /// Troca o aviso de status; o relógio da animação começa no próximo quadro.
    fn toast(&mut self, kind: ToastKind, text: &str) {
        self.status = Some(Toast {
            kind,
            text: text.into(),
            shown_at: None,
        });
    }
    /// Texto do aviso de status, para os testes.
    #[cfg(test)]
    fn toast_text(&self) -> Option<&str> {
        self.status.as_ref().map(|toast| toast.text.as_str())
    }
    /// Applies a language, optionally persisting it, and reloads the catalog
    /// when it is not running against demo fixtures.
    pub fn apply_language(&mut self, preference: LangPreference, persist: bool) {
        self.config.language = preference;
        if persist {
            self.saved_language = preference;
        }
        self.lang = i18n::resolve_lang(preference);
        i18n::set_active_lang(self.lang);
        if persist {
            self.save_config();
        }
        if !self.demo {
            self.catalog_loading = true;
            let prefer_pt = self.lang.is_pt();
            self.worker(move || Message::Catalog(catalog::load_for_lang(prefer_pt)));
        }
    }
    /// Applies a theme, optionally persisting it, so `--theme` changes only
    /// the current run.
    pub fn apply_theme(&mut self, theme: config::ThemeSetting, persist: bool) {
        self.config.theme = theme;
        if persist {
            self.saved_theme = theme;
        }
        if let Err(error) = design::set_theme(&self.ctx, theme_preference(theme), false) {
            self.error = Some(error);
        }
        if persist {
            self.save_config();
        }
    }
    fn save_config(&mut self) {
        if self.demo {
            return;
        }
        if let Err(error) = config::save(&self.config_to_save()) {
            self.error = Some(error);
        }
    }
    /// The configuration as it should be written: the theme and language
    /// chosen in Preferences, never a one-run `--theme`/`--lang` override.
    fn config_to_save(&self) -> config::Config {
        config::Config {
            language: self.saved_language,
            theme: self.saved_theme,
            ..self.config.clone()
        }
    }
    /// Opens a confirmation dialog; a new action always starts from the
    /// default, non recursive removal.
    fn ask(&mut self, operation: Operation) {
        self.remove_recursive = false;
        self.confirm = Some(operation);
    }
    fn is_installed(&self, package: &Package) -> bool {
        package.installed_version.is_some() || self.installed_versions.contains_key(&package.name)
    }
    fn queued_install(&self, name: &str) -> bool {
        self.queue_install.iter().any(|p| p.name == name)
    }
    fn queued_remove(&self, name: &str) -> bool {
        self.queue_remove.iter().any(|p| p.name == name)
    }
    fn queue_len(&self) -> usize {
        self.queue_install.len() + self.queue_remove.len()
    }
    /// Adds the package to the queue or removes it again. A package never ends
    /// up queued for install and removal at the same time.
    fn toggle_queue(&mut self, package: &Package) {
        let had_install = self.queued_install(&package.name);
        let had_remove = self.queued_remove(&package.name);
        self.queue_install.retain(|p| p.name != package.name);
        self.queue_remove.retain(|p| p.name != package.name);
        if self.is_installed(package) {
            if !had_remove {
                self.queue_remove.push(package.clone());
            }
        } else if !had_install {
            self.queue_install.push(package.clone());
        }
    }
    fn queue_operation(&self) -> Operation {
        Operation::Batch {
            install: self.queue_install.clone(),
            remove: self.queue_remove.clone(),
            remove_recursive: self.remove_recursive,
        }
    }
    pub fn open_demo_package(&mut self, name: &str) {
        if self.demo
            && let Some(package) = self.demo_packages.iter().find(|p| p.name == name).cloned()
        {
            self.open_package(package);
        }
    }
    pub fn open_demo_search(&mut self, query: &str) {
        if self.demo {
            self.tab = Tab::Explore;
            self.query = query.into();
            self.aur = true;
            self.search();
        }
    }
    /// Abre a confirmação da ação principal do aplicativo aberto ou, sem
    /// aplicativo, a atualização completa.
    /// Abre o popover de ajustes na prévia (`--demo-settings`).
    pub fn open_demo_settings(&mut self) {
        self.settings_open = true;
    }
    /// Abre um aviso de status na prévia (`--demo-toast`), para conferir o
    /// cartão flutuante em execução, concluído e falha.
    pub fn open_demo_toast(&mut self, kind: &str) {
        if !self.demo {
            return;
        }
        let s = self.s();
        match kind {
            "running" => self.toast(ToastKind::Running, s.status_terminal),
            "done" => self.toast(ToastKind::Done, s.status_done),
            "failed" => self.toast(ToastKind::Failed, s.status_failed),
            _ => {}
        }
    }

    pub fn open_demo_confirmation(&mut self) {
        if !self.demo {
            return;
        }
        let operation = match self.selected.clone() {
            Some(package) => match self.single_update(&package) {
                Some(update) => update,
                None if self.available_update(&package).is_some() => Operation::Upgrade,
                None if package.installed_version.is_some() => Operation::Remove(package),
                None => Operation::Install(package),
            },
            None => Operation::Upgrade,
        };
        self.ask(operation);
    }
    fn close_package(&mut self) {
        self.selected = None;
        self.details = None;
        self.details_error = None;
        self.details_loading = false;
        self.details_request_id += 1;
        self.reset_comments();
        self.deps_expanded = false;
        self.screenshots.clear();
        self.screenshots_pending.clear();
    }
    /// Esquece os comentários do pacote anterior: um pacote novo nunca herda a
    /// lista, o erro nem o deslocamento do outro.
    fn reset_comments(&mut self) {
        self.aur_comments.clear();
        self.aur_comments_loading = false;
        self.aur_comments_error = None;
        self.aur_comments_next = 0;
        self.aur_comments_has_more = false;
        self.aur_comments_request_id += 1;
    }
    /// Pede uma página de comentários do AUR. A primeira substitui a lista; as
    /// seguintes entram depois dela.
    fn load_comments(&mut self, name: String, offset: usize) {
        if self.demo {
            return;
        }
        self.aur_comments_loading = true;
        if offset == 0 {
            self.aur_comments_error = None;
        }
        self.aur_comments_request_id += 1;
        let request_id = self.aur_comments_request_id;
        self.worker(move || {
            Message::AurComments(request_id, offset, aur_comments::fetch(&name, offset))
        });
    }
    fn open_package(&mut self, mut package: Package) {
        package.installed_version = self.installed_versions.get(&package.name).cloned();
        let name = package.name.clone();
        let aur = package.source == Source::Aur;
        self.selected = Some(package.clone());
        self.details = None;
        self.details_error = None;
        self.details_loading = true;
        self.details_request_id += 1;
        self.reset_comments();
        self.deps_expanded = false;
        self.screenshots.clear();
        self.screenshots_pending.clear();
        if self.demo {
            self.details = Some(demo_details(&package));
            self.details_loading = false;
            if aur {
                self.aur_comments = demo_comments();
            }
            return;
        }
        let request_id = self.details_request_id;
        self.worker(move || Message::Details(request_id, backend::package_details(&package)));
        if aur {
            self.load_comments(name.clone(), 0);
        }
        let urls: Vec<String> = self
            .catalog
            .metadata
            .get(&name)
            .map(|metadata| metadata.screenshots.clone())
            .unwrap_or_default();
        let pngs: Vec<String> = urls
            .into_iter()
            .filter(|url| url.to_ascii_lowercase().ends_with(".png"))
            .take(SCREENSHOT_LIMIT)
            .collect();
        for url in pngs {
            let package_name = name.clone();
            let request = url.clone();
            self.screenshots_pending.insert(url);
            self.worker(move || {
                Message::Screenshot(
                    package_name.clone(),
                    request.clone(),
                    catalog::load_screenshot(&request),
                )
            });
        }
    }
    fn reindex_updates(&mut self) {
        self.update_by_name = self
            .updates
            .iter()
            .map(|p| (update_key(p), p.clone()))
            .collect();
        // A seleção guarda nomes: o que deixou de ser atualização do AUR sai
        // dela, para o botão nunca contar um pacote que não está mais na lista.
        let aur: HashSet<&str> = self
            .updates
            .iter()
            .filter(|p| matches!(p.source, Source::Aur))
            .map(|p| p.name.as_str())
            .collect();
        self.aur_selection
            .retain(|name| aur.contains(name.as_str()));
    }
    /// Marca ou desmarca uma atualização do AUR.
    fn toggle_aur_selection(&mut self, name: &str) {
        if !self.aur_selection.remove(name) {
            self.aur_selection.insert(name.to_owned());
        }
    }
    /// Marca ou desmarca as atualizações do AUR da lista visível.
    fn select_aur_updates(&mut self, names: impl IntoIterator<Item = String>, selected: bool) {
        for name in names {
            if selected {
                self.aur_selection.insert(name);
            } else {
                self.aur_selection.remove(&name);
            }
        }
    }
    fn available_update(&self, package: &Package) -> Option<&Package> {
        self.update_by_name.get(&update_key(package)).or_else(|| {
            if package.source == Source::Local {
                self.update_by_name.get(&format!("{}:aur", package.name))
            } else {
                None
            }
        })
    }
    /// Atualização de um único pacote, que só existe no AUR: pacotes dos
    /// repositórios oficiais são atualizados junto com o sistema.
    fn single_update(&self, package: &Package) -> Option<Operation> {
        let update = self.available_update(package)?;
        matches!(update.source, Source::Aur).then(|| Operation::Update(update.clone()))
    }
    /// Abre na prévia as seções pedidas por `--demo-expand`, para capturas de
    /// tela: ids da manutenção (`orphans`, `cache`, `pacnew`, `history`),
    /// notícias por posição (`news1`, `news2`, ...) e os comentários do pacote
    /// do AUR aberto (`comments`).
    pub fn open_demo_expand(&mut self, list: &str) {
        if !self.demo {
            return;
        }
        for id in list.split(',').map(str::trim) {
            if let Some(section) = MAINTENANCE_SECTIONS.iter().find(|section| **section == id) {
                self.maintenance_open.insert(section);
                continue;
            }
            if id == "comments" {
                self.aur_comments_scroll = true;
                continue;
            }
            let index = id
                .strip_prefix("news")
                .and_then(|rest| rest.parse::<usize>().ok())
                .and_then(|position| position.checked_sub(1));
            if let Some(item) = index.and_then(|index| self.news.items.get(index)).cloned() {
                self.select_news(&item);
            }
        }
    }
    pub fn open_demo_tab(&mut self, tab: &str) {
        if self.demo {
            self.tab = match tab {
                "installed" => Tab::Installed,
                "updates" => Tab::Updates,
                "news" => Tab::News,
                "categories" => Tab::Categories,
                "maintenance" => Tab::Maintenance,
                _ => Tab::Explore,
            };
        }
    }
    /// Marca as duas primeiras atualizações do AUR na prévia, para a captura de
    /// tela mostrar a seleção em uso (`--demo-select`).
    pub fn open_demo_select(&mut self) {
        if !self.demo {
            return;
        }
        self.aur_selection = self
            .updates
            .iter()
            .filter(|package| matches!(package.source, Source::Aur))
            .take(2)
            .map(|package| package.name.clone())
            .collect();
    }
    /// Título da página de onde o pacote foi aberto, para o botão de voltar.
    fn origin_title(&self) -> &'static str {
        let s = self.s();
        match self.tab {
            Tab::Explore => s.title_explore,
            Tab::Installed => s.title_installed,
            Tab::Updates => s.title_updates,
            Tab::News => s.title_news,
            Tab::Categories => s.title_categories,
            Tab::Maintenance => s.title_maintenance,
        }
    }
    /// Comando de terminal que a instalação deste pacote executaria.
    fn install_command(&self, package: &Package) -> Option<String> {
        let operation = Operation::Install(package.clone());
        let commands = backend::operation_commands(&operation, &self.config).ok()?;
        let lines: Vec<String> = commands
            .into_iter()
            .map(|(program, args)| {
                std::iter::once(program)
                    .chain(args)
                    .collect::<Vec<String>>()
                    .join(" ")
            })
            .collect();
        (!lines.is_empty()).then(|| lines.join(" && "))
    }
    /// Página do aplicativo: volta para a página de origem, cabeçalho com as
    /// ações, faixa de informações e as colunas de descrição e de informação.
    fn package_page(&mut self, ui: &mut egui::Ui, package: &Package) {
        let s = self.s();
        let update = self.available_update(package).cloned();
        let installed = self.is_installed(package);
        let queued = self.queued_install(&package.name) || self.queued_remove(&package.name);
        let origin = self.origin_title();
        let command = self.install_command(package);
        let details = self.details.clone();
        let homepage = details
            .as_ref()
            .and_then(|details| details.url.clone())
            .or_else(|| {
                self.catalog
                    .metadata
                    .get(&package.name)
                    .and_then(|metadata| metadata.homepage.clone())
            });
        let column = ui.max_rect();
        // A linha de volta fica 8 px acima da coluna de conteúdo, como no protótipo.
        let mut back_ui = ui.new_child(
            egui::UiBuilder::new()
                .id_salt("package_back")
                .max_rect(egui::Rect::from_min_size(
                    egui::pos2(column.left(), column.top() - 8.0),
                    egui::vec2(column.width(), 28.0),
                ))
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        let back = design::back_button_labeled(&mut back_ui, origin)
            .on_hover_text(s.back_tooltip)
            .clicked();
        let mut body = ui.new_child(
            egui::UiBuilder::new()
                .id_salt("package_body")
                .max_rect(egui::Rect::from_min_max(
                    egui::pos2(column.left(), column.top() + 32.0),
                    column.max,
                ))
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        let mut action: Option<PageAction> = None;
        egui::ScrollArea::vertical()
            .id_salt("package_page")
            .auto_shrink([false, false])
            .show(&mut body, |ui| {
                ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                self.package_header(
                    ui,
                    package,
                    update.as_ref(),
                    installed,
                    queued,
                    command.as_deref(),
                    homepage.as_deref(),
                    &mut action,
                );
                ui.add_space(24.0);
                info_strip(
                    ui,
                    &info_columns(package, details.as_ref(), update.as_ref(), self.lang, s),
                );
                // Avisos de origem e de estado ficam entre a faixa e as colunas.
                ui.add_space(12.0);
                let mut notice = false;
                if package.source == Source::Local {
                    design::callout(ui, design::Notice::Info, s.local_origin_notice);
                    notice = true;
                }
                if package.source == Source::Aur {
                    aur_notice_card(
                        ui,
                        details.as_ref().and_then(|details| details.aur.as_ref()),
                        s,
                    );
                    notice = true;
                }
                if let Some(error) = self.error.clone() {
                    design::callout(ui, design::Notice::Error, &error);
                    notice = true;
                }
                if notice {
                    ui.add_space(12.0);
                }
                // Sem avisos, os 12 px acima somam os 24 px do protótipo entre a
                // faixa e o corpo; com avisos, cada um ganha o seu respiro.
                ui.add_space(12.0);
                if self.details_loading && details.is_none() {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        ui.add(egui::Spinner::new().size(13.0));
                        ui.label(
                            design::text(design::TextRole::Callout, s.loading_details)
                                .color(design::palette(ui.ctx()).secondary),
                        );
                    });
                    ui.add_space(12.0);
                }
                self.package_columns(
                    ui,
                    package,
                    details.as_ref(),
                    homepage.as_deref(),
                    command.as_deref(),
                    &mut action,
                );
                if let Some(error) = self.details_error.clone() {
                    ui.add_space(12.0);
                    ui.add(
                        egui::Label::new(
                            RichText::new(error)
                                .size(design::TextRole::Callout.size())
                                .color(design::palette(ui.ctx()).secondary),
                        )
                        .wrap(),
                    );
                }
                let related = related_indices(&self.catalog, &package.name);
                if !related.is_empty() {
                    ui.add_space(32.0);
                    section_title(ui, s.section_related);
                    ui.add_space(10.0);
                    self.catalog_grid(ui, &related, "related", true);
                }
                ui.add_space(32.0);
            });
        if back {
            self.close_package();
            return;
        }
        match action {
            Some(PageAction::Ask(operation)) => self.ask(*operation),
            Some(PageAction::Queue) => self.toggle_queue(package),
            Some(PageAction::OpenLink(url)) => self.open_link(&url),
            Some(PageAction::Launch(desktop)) => self.launch(&desktop),
            None => {}
        }
    }
    /// Cabeçalho da página: ícone de 96 px, nome, resumo e as ações em cápsulas.
    #[allow(clippy::too_many_arguments)]
    fn package_header(
        &self,
        ui: &mut egui::Ui,
        package: &Package,
        update: Option<&Package>,
        installed: bool,
        queued: bool,
        command: Option<&str>,
        homepage: Option<&str>,
        action: &mut Option<PageAction>,
    ) {
        let s = self.s();
        let colors = design::palette(ui.ctx());
        let (rect, _) =
            ui.allocate_exact_size(egui::vec2(ui.available_width(), 96.0), egui::Sense::hover());
        let mut icon_ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(egui::Rect::from_min_size(rect.min, egui::Vec2::splat(96.0))),
        );
        design::app_icon_static(&mut icon_ui, package, 96.0);
        let text_left = rect.left() + 96.0 + 20.0;
        let text_width = (rect.right() - text_left).max(0.0);
        let mut text_ui = ui.new_child(
            egui::UiBuilder::new()
                .id_salt("package_title")
                .max_rect(egui::Rect::from_min_size(
                    egui::pos2(text_left, rect.top()),
                    egui::vec2(text_width, 54.0),
                ))
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        text_ui.spacing_mut().item_spacing.y = 2.0;
        text_ui.add(
            egui::Label::new(design::text(
                design::TextRole::LargeTitle,
                display_name(package),
            ))
            .truncate()
            .selectable(false),
        );
        text_ui.add(
            egui::Label::new(
                RichText::new(tagline(package))
                    .size(15.0)
                    .color(colors.secondary),
            )
            .truncate()
            .selectable(false),
        );
        // As cápsulas ficam 14 px abaixo do resumo, na altura fixa do protótipo.
        let mut actions = ui.new_child(
            egui::UiBuilder::new()
                .id_salt("package_actions")
                .max_rect(egui::Rect::from_min_size(
                    egui::pos2(text_left, rect.top() + 68.0),
                    egui::vec2(text_width, 28.0),
                ))
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        actions.spacing_mut().item_spacing.x = 8.0;
        // Sem atualização por pacote nos repositórios oficiais: a ação principal
        // passa a ser a atualização do sistema, que é como o Arch atualiza.
        let primary = match update {
            Some(available) => match self.single_update(package) {
                Some(update) => Some(update),
                None if matches!(available.source, Source::Official(_)) => Some(Operation::Upgrade),
                None => None,
            },
            None if installed => None,
            None => Some(Operation::Install(package.clone())),
        };
        match &primary {
            Some(operation) => {
                let label = match operation {
                    Operation::Update(_) => s.update,
                    Operation::Upgrade => s.upgrade_system,
                    _ => s.install,
                };
                let enabled = self.allowed(operation) && !self.updates_loading;
                if design::Button::new(label)
                    .kind(design::ButtonKind::Primary)
                    .active(queued)
                    .enabled(enabled)
                    .show(&mut actions)
                    .clicked()
                {
                    *action = Some(PageAction::Ask(Box::new(operation.clone())));
                }
            }
            // Instalado e sem atualização: remover é a única ação principal.
            None => {
                let operation = Operation::Remove(package.clone());
                if design::Button::new(s.remove)
                    .kind(design::ButtonKind::Destructive)
                    .active(queued)
                    .enabled(self.allowed(&operation))
                    .show(&mut actions)
                    .clicked()
                {
                    *action = Some(PageAction::Ask(Box::new(operation)));
                }
            }
        }
        if let Some(desktop) = package.desktop_file.clone()
            && design::Button::new(s.open)
                .kind(design::ButtonKind::Neutral)
                .enabled(!self.running)
                .show(&mut actions)
                .on_hover_text(s.open_app)
                .clicked()
        {
            *action = Some(PageAction::Launch(desktop));
        }
        let more =
            design::bordered_icon_button(&mut actions, design::NavIcon::More, s.more_actions);
        let remove = installed && primary.is_some();
        let mut chosen: Option<PageAction> = None;
        egui::Popup::menu(&more)
            .align(egui::RectAlign::BOTTOM_END)
            .gap(6.0)
            .frame(
                egui::Frame::popup(&ui.ctx().style_of(ui.ctx().theme()))
                    .inner_margin(egui::Margin::ZERO),
            )
            .show(|ui| {
                chosen = self.package_actions_menu(ui, package, remove, queued, command, homepage);
            });
        if chosen.is_some() {
            *action = chosen;
        }
    }
    /// Ações secundárias do cabeçalho: remover, fila, comando e site.
    fn package_actions_menu(
        &self,
        ui: &mut egui::Ui,
        package: &Package,
        remove: bool,
        queued: bool,
        command: Option<&str>,
        homepage: Option<&str>,
    ) -> Option<PageAction> {
        let s = self.s();
        let colors = design::palette(ui.ctx());
        let mut chosen = None;
        ui.set_width(232.0);
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.add_space(6.0);
        if remove && action_menu_row(ui, s.remove, colors.red_text).clicked() {
            chosen = Some(PageAction::Ask(Box::new(Operation::Remove(
                package.clone(),
            ))));
            ui.close();
        }
        let queue = if queued {
            s.remove_from_queue
        } else {
            s.add_to_queue
        };
        if action_menu_row(ui, queue, colors.text).clicked() {
            chosen = Some(PageAction::Queue);
            ui.close();
        }
        if let Some(command) = command
            && action_menu_row(ui, s.action_copy_command, colors.text).clicked()
        {
            ui.ctx().copy_text(command.to_owned());
            ui.close();
        }
        if let Some(url) = homepage
            && action_menu_row(ui, s.link_homepage, colors.text).clicked()
        {
            chosen = Some(PageAction::OpenLink(url.to_owned()));
            ui.close();
        }
        ui.add_space(6.0);
        chosen
    }
    /// Duas colunas: descrição e dependências à esquerda, informações à
    /// direita. Abaixo de 760 px a coluna da direita desce para baixo.
    fn package_columns(
        &mut self,
        ui: &mut egui::Ui,
        package: &Package,
        details: Option<&PackageDetails>,
        homepage: Option<&str>,
        command: Option<&str>,
        action: &mut Option<PageAction>,
    ) {
        let width = ui.available_width();
        if width < STACKED_COLUMNS_WIDTH {
            self.package_description(ui, package, details, width);
            ui.add_space(32.0);
            self.package_information(ui, package, details, homepage, command, action);
            return;
        }
        let left = (width - INFO_COLUMN_WIDTH - COLUMN_GAP).max(0.0);
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.allocate_ui_with_layout(
                egui::vec2(left, 0.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| self.package_description(ui, package, details, left),
            );
            ui.add_space(COLUMN_GAP);
            ui.allocate_ui_with_layout(
                egui::vec2(INFO_COLUMN_WIDTH, 0.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| self.package_information(ui, package, details, homepage, command, action),
            );
        });
    }
    /// Coluna da esquerda: descrição longa, capturas e dependências opcionais.
    fn package_description(
        &mut self,
        ui: &mut egui::Ui,
        package: &Package,
        details: Option<&PackageDetails>,
        width: f32,
    ) {
        let s = self.s();
        let colors = design::palette(ui.ctx());
        ui.spacing_mut().item_spacing.y = 0.0;
        let description = self
            .catalog
            .metadata
            .get(&package.name)
            .and_then(|metadata| metadata.long_description.clone())
            .filter(|text| !text.trim().is_empty())
            // Sem descrição longa a seção mostra a curta: nada é inventado.
            .or_else(|| Some(package.description.clone()))
            .filter(|text| !text.trim().is_empty());
        if let Some(description) = description {
            section_title(ui, s.section_description);
            // O egui coloca os glifos no topo da caixa de linha e o protótipo os
            // centraliza nela: a primeira linha desce meio espaço de entrelinha.
            ui.add_space(8.0 + BODY_FIRST_LINE_OFFSET);
            let measure = width.min(620.0);
            // Corpo de 13 px com 20 px de entrelinha, como no protótipo.
            let galley = ui.painter().layout_job(row_text(
                &description,
                design::font(design::TextRole::Body),
                colors.text,
                20.0,
                usize::MAX,
                measure,
            ));
            ui.add(egui::Label::new(egui::WidgetText::Galley(galley)).selectable(true));
        }
        if !self.screenshots.is_empty() {
            ui.add_space(24.0);
            section_title(ui, s.section_screenshots);
            ui.add_space(8.0);
            let textures: Vec<&egui::TextureHandle> = self
                .screenshots
                .iter()
                .map(|(_, texture)| texture)
                .collect();
            egui::ScrollArea::horizontal()
                .id_salt("screenshots")
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 12.0;
                        for texture in textures {
                            egui::Frame::new()
                                .stroke(egui::Stroke::new(1.0, colors.separator))
                                .corner_radius(10)
                                .show(ui, |ui| {
                                    ui.add(
                                        egui::Image::new((texture.id(), texture.size_vec2()))
                                            .max_height(220.0)
                                            .corner_radius(10),
                                    );
                                });
                        }
                    });
                    ui.add_space(6.0);
                });
        }
        if let Some(details) = details
            && !details.optional_deps.is_empty()
        {
            ui.add_space(24.0);
            section_title(ui, s.section_optional_deps);
            ui.add_space(8.0);
            let mut install: Option<String> = None;
            let last = details.optional_deps.len() - 1;
            design::group(ui, |ui| {
                for (index, dependency) in details.optional_deps.iter().enumerate() {
                    design::row(
                        ui,
                        ("optional_dependency", &dependency.package),
                        40.0,
                        14.0,
                        index == last,
                        |ui| {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(&dependency.package)
                                        .monospace()
                                        .size(12.0)
                                        .color(colors.text),
                                )
                                .selectable(false),
                            );
                            // A descrição ocupa o meio e o selo ou a cápsula
                            // ficam na ponta direita da linha.
                            let description = (ui.available_width() - 118.0).max(40.0);
                            if !dependency.description.is_empty() {
                                ui.allocate_ui_with_layout(
                                    egui::vec2(description, 20.0),
                                    egui::Layout::left_to_right(egui::Align::Center),
                                    |ui| {
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(&dependency.description)
                                                    .size(12.0)
                                                    .color(colors.secondary),
                                            )
                                            .truncate(),
                                        );
                                    },
                                );
                            }
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if dependency.installed {
                                        dependency_installed(ui, s.installed_label);
                                    } else if design::Button::new(s.install)
                                        .small()
                                        .show(ui)
                                        .clicked()
                                    {
                                        install = Some(dependency.package.clone());
                                    }
                                },
                            );
                        },
                    );
                }
            });
            if let Some(name) = install {
                self.install_optional(&name);
            }
        }
        // Só o AUR tem comentários de usuários: os repositórios oficiais não
        // fornecem nada parecido.
        if package.source == Source::Aur {
            ui.add_space(24.0);
            self.aur_comments_section(ui, package);
        }
    }
    /// Comentários do AUR: aviso de que não têm revisão oficial, a lista de
    /// comentários e o rodapé com "Carregar mais" e o link para o AUR.
    fn aur_comments_section(&mut self, ui: &mut egui::Ui, package: &Package) {
        let s = self.s();
        let colors = design::palette(ui.ctx());
        // A prévia (`--demo-expand comments`) traz a seção para o topo, para a
        // captura mostrá-la sem rolar até ela.
        let scroll = std::mem::take(&mut self.aur_comments_scroll);
        let anchor = ui.next_widget_position();
        section_title(ui, s.section_aur_comments);
        if scroll {
            ui.scroll_to_rect(
                egui::Rect::from_min_size(anchor, egui::Vec2::splat(1.0)),
                Some(egui::Align::TOP),
            );
        }
        ui.add_space(8.0);
        let comments = self.aur_comments.clone();
        let loading = self.aur_comments_loading;
        let error = self.aur_comments_error.clone();
        let has_more = self.aur_comments_has_more;
        let mut open: Option<String> = None;
        let mut retry = false;
        let mut more = false;
        if comments.is_empty() {
            if loading {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    ui.add(egui::Spinner::new().size(13.0));
                    ui.label(
                        design::text(design::TextRole::Callout, s.aur_comments_loading)
                            .color(colors.secondary),
                    );
                });
            } else if error.is_none() {
                ui.add(
                    egui::Label::new(
                        design::text(design::TextRole::Callout, s.aur_comments_empty)
                            .color(colors.secondary),
                    )
                    .wrap(),
                );
            }
        } else {
            design::group(ui, |ui| {
                for (index, comment) in comments.iter().enumerate() {
                    // O separador das listas agrupadas: 1 px no recuo de 14 px.
                    if index > 0 {
                        let width = ui.available_width();
                        let (rect, _) =
                            ui.allocate_exact_size(egui::vec2(width, 1.0), egui::Sense::hover());
                        ui.painter().rect_filled(
                            Rect::from_min_max(
                                egui::pos2(rect.left() + 14.0, rect.top()),
                                rect.max,
                            ),
                            0.0,
                            design::palette(ui.ctx()).separator,
                        );
                    }
                    aur_comment(ui, comment, s, &mut open);
                }
            });
        }
        if let Some(error) = &error {
            ui.add_space(12.0);
            ui.add(
                egui::Label::new(
                    RichText::new(error)
                        .size(design::TextRole::Callout.size())
                        .color(colors.secondary),
                )
                .wrap(),
            );
            ui.add_space(8.0);
            retry = design::subtle_button(ui, s.aur_comments_retry, true).clicked();
        }
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 16.0;
            if has_more && !loading && error.is_none() {
                more = design::Button::new(s.aur_comments_load_more)
                    .small()
                    .kind(design::ButtonKind::Neutral)
                    .show(ui)
                    .clicked();
            }
            if design::link_button(ui, s.aur_comments_view).clicked() {
                open = Some(aur_comments::page_url(&package.name));
            }
        });
        if let Some(url) = open {
            self.open_link(&url);
        }
        // Sem uma resposta anterior o próximo deslocamento é zero, então a
        // mesma repetição serve para a primeira página e para as seguintes.
        if retry || more {
            let offset = self.aur_comments_next;
            self.load_comments(package.name.clone(), offset);
        }
    }
    /// Coluna da direita: pacote, mantenedor, site e dependências.
    fn package_information(
        &mut self,
        ui: &mut egui::Ui,
        package: &Package,
        details: Option<&PackageDetails>,
        homepage: Option<&str>,
        command: Option<&str>,
        action: &mut Option<PageAction>,
    ) {
        let s = self.s();
        ui.spacing_mut().item_spacing.y = 0.0;
        section_title(ui, s.section_information);
        ui.add_space(8.0);
        let maintainer = if package.source == Source::Aur {
            details.and_then(|details| details.aur.as_ref()).map(|aur| {
                aur.maintainer
                    .clone()
                    .unwrap_or_else(|| s.aur_tag_orphan.to_owned())
            })
        } else {
            details.and_then(|details| details.packager.clone())
        };
        let depends_on = details
            .map(|details| details.depends_on.clone())
            .unwrap_or_default();
        let required_by = details
            .map(|details| details.required_by.clone())
            .unwrap_or_default();
        let rows = 1
            + usize::from(maintainer.is_some())
            + usize::from(homepage.is_some())
            + usize::from(!depends_on.is_empty())
            + usize::from(!required_by.is_empty())
            + usize::from(command.is_some());
        let mut index = 1;
        info_row(ui, s.label_package, rows == index, |ui| {
            mono_value(ui, &package.name);
        });
        if let Some(maintainer) = &maintainer {
            index += 1;
            info_row(ui, s.label_maintainer, rows == index, |ui| {
                info_value(ui, maintainer, design::font(design::TextRole::Body));
            });
        }
        if let Some(url) = homepage {
            index += 1;
            info_row(ui, s.link_homepage, rows == index, |ui| {
                let label = elide(
                    ui,
                    url.trim_start_matches("https://")
                        .trim_start_matches("http://"),
                    design::font(design::TextRole::Body),
                    ui.available_width() - 24.0,
                );
                if design::link_button(ui, &label).clicked() {
                    *action = Some(PageAction::OpenLink(url.to_owned()));
                }
            });
        }
        if !depends_on.is_empty() {
            index += 1;
            let last = rows == index;
            let mut toggle = false;
            info_row(ui, s.label_depends_on, last, |ui| {
                let total = depends_on.len();
                let visible = if self.deps_expanded {
                    total
                } else {
                    total.min(COLLAPSE_LIMIT)
                };
                let names = depends_on[..visible].join(", ");
                mono_value(ui, &names);
                if total > COLLAPSE_LIMIT {
                    ui.add_space(4.0);
                    let label = if self.deps_expanded {
                        s.arch_news_hide.to_owned()
                    } else {
                        format!("{} ({total})", s.arch_news_show_all)
                    };
                    if design::subtle_button(ui, &label, true).clicked() {
                        toggle = true;
                    }
                }
            });
            if toggle {
                self.deps_expanded = !self.deps_expanded;
            }
        }
        if !required_by.is_empty() {
            index += 1;
            info_row(ui, s.section_required_by, rows == index, |ui| {
                mono_value(ui, &required_by.join(", "));
            });
        }
        if let Some(command) = command {
            info_row(ui, s.label_install_command, true, |ui| {
                // O comando quebra na largura da coluna menos o glifo de copiar;
                // o glifo fica na borda direita, centrado na primeira linha.
                let text_width = (ui.available_width() - INSTALL_COPY_WIDTH).max(40.0);
                let text = ui.allocate_ui_with_layout(
                    egui::vec2(text_width, 0.0),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        ui.set_width(text_width);
                        mono_value(ui, command);
                    },
                );
                let rect = egui::Rect::from_min_size(
                    egui::pos2(
                        ui.max_rect().right() - 24.0,
                        text.response.rect.top() + (18.0 - 24.0) * 0.5,
                    ),
                    egui::vec2(24.0, 24.0),
                );
                let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect));
                design::copy_icon_button(&mut child, "install_command", command, s.copy, s.copied);
            });
        }
    }
    fn launch(&mut self, desktop_file: &str) {
        if self.demo {
            self.toast(ToastKind::Info, self.s().status_demo_noop);
            return;
        }
        if let Err(error) = backend::launch_app(desktop_file) {
            self.error = Some(error);
        }
    }
    fn open_link(&mut self, url: &str) {
        if self.demo {
            self.toast(ToastKind::Info, self.s().status_demo_noop);
            return;
        }
        if let Err(error) = backend::open_url(url) {
            let s = self.s();
            self.error = Some(format!("{}: {error}", s.open_link_failed));
        }
    }
    /// Resolves an optional dependency to its official package before asking
    /// for confirmation, so an invalid repository is never passed on.
    fn install_optional(&mut self, name: &str) {
        if self.installed_versions.contains_key(name) {
            return;
        }
        if self.demo {
            let package = self
                .demo_packages
                .iter()
                .find(|p| p.name == name)
                .cloned()
                .unwrap_or_else(|| demo_package(name));
            self.ask(Operation::Install(package));
            return;
        }
        let query = format!("^{name}$");
        let name = name.to_owned();
        self.worker(move || Message::OptionalDep(name.clone(), resolve_official(&query, &name)));
    }
    /// Mosaico de tiles de 76 px, sem espaço entre as linhas e com o fio
    /// separador a partir da coluna do texto. `completes_list` diz se a última
    /// linha de `indices` é também a última do mosaico todo, como nos pedaços
    /// visíveis da lista virtualizada.
    fn catalog_grid(
        &mut self,
        ui: &mut egui::Ui,
        indices: &[usize],
        section: &str,
        completes_list: bool,
    ) {
        let columns = columns(ui.available_width());
        let width = (ui.available_width() - (columns - 1) as f32 * TILE_GAP) / columns as f32;
        let rows = indices.len().div_ceil(columns);
        ui.spacing_mut().item_spacing.y = 0.0;
        for (row, indices) in indices.chunks(columns).enumerate() {
            let (row_rect, _) = ui.allocate_exact_size(
                egui::vec2(ui.available_width(), TILE_HEIGHT),
                egui::Sense::hover(),
            );
            let last = completes_list && row + 1 == rows;
            for (column, &index) in indices.iter().enumerate() {
                let rect = egui::Rect::from_min_size(
                    row_rect.min + egui::vec2(column as f32 * (width + TILE_GAP), 0.0),
                    egui::vec2(width, TILE_HEIGHT),
                );
                let package = self.catalog.packages[index].clone();
                let mut child = ui.new_child(
                    egui::UiBuilder::new()
                        .id_salt((section, index))
                        .max_rect(rect),
                );
                self.package_tile(&mut child, &package, last);
            }
        }
    }
    /// Tile do mosaico: ícone de 48 px, nome em headline, chamada em callout de
    /// até duas linhas e a cápsula de 24 px da ação.
    fn package_tile(&mut self, ui: &mut egui::Ui, package: &Package, last: bool) {
        let s = self.s();
        let colors = design::palette(ui.ctx());
        let (rect, _) = ui.allocate_exact_size(
            egui::vec2(ui.available_width(), TILE_HEIGHT),
            egui::Sense::hover(),
        );
        if !ui.is_rect_visible(rect) {
            return;
        }
        let installed = self.installed_versions.contains_key(&package.name)
            || package.installed_version.is_some();
        let op = self
            .single_update(package)
            .or_else(|| (!installed).then(|| Operation::Install(package.clone())));
        let label = match &op {
            Some(Operation::Update(_)) => s.update,
            Some(_) => s.install,
            None => s.details,
        };
        let queued = self.queued_install(&package.name) || self.queued_remove(&package.name);
        // The capsule keeps its width; the queue chip borrows room from the
        // tagline only while the pointer is over the tile.
        let action_rect = egui::Rect::from_min_max(
            egui::pos2(rect.right() - TILE_ACTION_WIDTH, rect.center().y - 12.0),
            egui::pos2(rect.right(), rect.center().y + 12.0),
        );
        let mut action_ui = ui.new_child(
            egui::UiBuilder::new()
                .id_salt(("tile_action", &package.name))
                .max_rect(action_rect)
                .layout(egui::Layout::right_to_left(egui::Align::Center)),
        );
        let action = design::Button::new(label)
            .small()
            .enabled(op.as_ref().is_none_or(|op| self.allowed(op)))
            .show(&mut action_ui);
        let queue_rect = egui::Rect::from_min_size(
            egui::pos2(action.rect.left() - 8.0 - 24.0, rect.center().y - 12.0),
            egui::vec2(24.0, 24.0),
        );
        let hovered = ui.rect_contains_pointer(rect);
        let text_left = rect.left() + 60.0;
        let text_right = ui.ctx().animate_value_with_time(
            ui.id().with(("tile_text_right", &package.name)),
            if hovered || queued {
                queue_rect.left() - 8.0
            } else {
                action.rect.left() - 12.0
            },
            0.12,
        );
        let icon_rect = egui::Rect::from_center_size(
            egui::pos2(rect.left() + 24.0, rect.center().y),
            egui::Vec2::splat(48.0),
        );
        let mut icon_ui = ui.new_child(
            egui::UiBuilder::new()
                .id_salt(("tile_icon", &package.name))
                .max_rect(icon_rect),
        );
        design::app_icon_static(&mut icon_ui, package, 48.0);
        let name = display_name(package).to_owned();
        let summary = tagline(package).to_owned();
        let text_width = (text_right - text_left).max(1.0);
        let name_galley = ui.painter().layout_job(row_text(
            &name,
            design::font(design::TextRole::Headline),
            colors.text,
            17.0,
            1,
            text_width,
        ));
        let summary_galley = ui.painter().layout_job(row_text(
            &summary,
            design::font(design::TextRole::Callout),
            colors.secondary,
            16.0,
            2,
            text_width,
        ));
        // Name and tagline are centered as one block on the 48 px icon, so one
        // and two line taglines both sit balanced in the tile.
        let name_height = name_galley.size().y;
        let block = name_height + summary_galley.size().y;
        let name_top = rect.center().y - block * 0.5;
        row_text_line(
            ui,
            ("tile_text", &package.name, 0),
            egui::pos2(text_left, name_top),
            name_galley,
            &name,
        );
        row_text_line(
            ui,
            ("tile_text", &package.name, 1),
            egui::pos2(text_left, name_top + name_height),
            summary_galley,
            &summary,
        );
        if !last {
            ui.painter().rect_filled(
                egui::Rect::from_min_max(
                    egui::pos2(rect.left() + 60.0, rect.bottom() - 1.0),
                    rect.right_bottom(),
                ),
                0.0,
                colors.separator,
            );
        }
        let body_rect =
            egui::Rect::from_min_max(rect.min, egui::pos2(queue_rect.left() - 8.0, rect.bottom()));
        let response = ui
            .interact(
                body_rect,
                ui.id().with(("tile", &package.name)),
                egui::Sense::click(),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        if action.clicked() {
            if let Some(op) = op {
                self.ask(op);
            } else {
                self.open_package(package.clone());
            }
        } else if response.clicked() {
            self.open_package(package.clone());
        }
        if queued || hovered {
            let mut queue_ui = ui.new_child(
                egui::UiBuilder::new()
                    .id_salt(("tile_queue", &package.name))
                    .max_rect(queue_rect),
            );
            let chip = design::small_pill(
                &mut queue_ui,
                if queued { "✓" } else { "+" },
                !self.running,
                queued,
            )
            .on_hover_text(if queued { s.in_queue } else { s.add_to_queue });
            if chip.clicked() {
                self.toggle_queue(package);
            }
        }
    }
    fn package_row(&mut self, ui: &mut egui::Ui, package: &Package, metadata: bool) {
        ui.push_id(("package_row", update_key(package)), |ui| {
            self.package_row_content(ui, package, metadata, None);
        });
    }
    fn package_group_row(&mut self, ui: &mut egui::Ui, package: &Package, repositories: usize) {
        ui.push_id(("package_group", &package.name), |ui| {
            self.package_row_content(ui, package, true, Some(repositories));
        });
    }
    fn package_repository_group(&mut self, ui: &mut egui::Ui, packages: &[Package]) {
        let package = &packages[0];
        let id = ui.id().with(("repository_expansion", &package.name));
        let mut state = egui::collapsing_header::CollapsingState::load_with_default_open(
            ui.ctx(),
            id,
            self.expanded_packages.contains(&package.name),
        );
        self.package_group_row(ui, package, packages.len());
        state.set_open(self.expanded_packages.contains(&package.name));
        state.show_body_unindented(ui, |ui| {
            for package in packages {
                ui.indent(("repository_option", update_key(package)), |ui| {
                    self.package_row(ui, package, true);
                });
            }
        });
    }
    fn package_row_content(
        &mut self,
        ui: &mut egui::Ui,
        package: &Package,
        metadata: bool,
        repositories: Option<usize>,
    ) {
        let s = self.s();
        let (rect, _) =
            ui.allocate_exact_size(egui::vec2(ui.available_width(), 80.0), egui::Sense::hover());
        if !ui.is_rect_visible(rect) {
            return;
        }
        let content_rect = rect.shrink2(egui::vec2(8.0, 0.0));
        if metadata {
            ui.painter().hline(
                rect.x_range(),
                rect.bottom(),
                egui::Stroke::new(1.0, design::palette(ui.ctx()).separator),
            );
        }
        let action_rect = egui::Rect::from_min_size(
            egui::pos2(
                content_rect.right() - if repositories.is_some() { 32.0 } else { 88.0 },
                rect.center().y - 14.0,
            ),
            egui::vec2(if repositories.is_some() { 32.0 } else { 88.0 }, 28.0),
        );
        let queue_rect = egui::Rect::from_min_size(
            egui::pos2(action_rect.left() - 60.0, rect.center().y - 12.0),
            egui::vec2(52.0, 24.0),
        );
        let body_rect = egui::Rect::from_min_max(
            rect.min,
            egui::pos2(
                if repositories.is_some() {
                    action_rect.left()
                } else {
                    queue_rect.left()
                } - 8.0,
                rect.bottom(),
            ),
        );
        let response = ui
            .interact(
                if repositories.is_some() {
                    rect
                } else {
                    body_rect
                },
                ui.id().with(("package", &package.name)),
                egui::Sense::click(),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        let hovered = ui.rect_contains_pointer(rect);
        if hovered {
            ui.painter()
                .rect_filled(rect, 10.0, design::palette(ui.ctx()).row_hover);
        }
        let queued = self.queued_install(&package.name) || self.queued_remove(&package.name);
        let icon_rect = egui::Rect::from_min_size(
            content_rect.min + egui::vec2(0.0, 16.0),
            egui::vec2(48.0, 48.0),
        );
        let mut icon_ui = ui.new_child(
            egui::UiBuilder::new()
                .id_salt(("icon", &package.name))
                .max_rect(icon_rect),
        );
        design::app_icon_static(&mut icon_ui, package, 48.0);
        let text_left = content_rect.left() + 60.0;
        let text_right = body_rect.right() - 4.0;
        let text_width = (text_right - text_left).max(1.0);
        for (line, text, size, color) in [
            (
                0,
                display_name(package).to_owned(),
                15.0,
                design::palette(ui.ctx()).text,
            ),
            (
                1,
                tagline(package).to_owned(),
                12.0,
                design::palette(ui.ctx()).secondary,
            ),
            (
                2,
                if let Some(count) = repositories {
                    format!("{count} {}", s.repo_available_many)
                } else if self.tab == Tab::Updates {
                    format!(
                        "{}  ›  {}",
                        package.installed_version.as_deref().unwrap_or("?"),
                        package.version
                    )
                } else if metadata {
                    format!("{} · {}", source_label(&package.source, s), package.version)
                } else {
                    String::new()
                },
                11.0,
                design::palette(ui.ctx()).secondary,
            ),
        ] {
            let line_rect = egui::Rect::from_min_size(
                egui::pos2(text_left, rect.top() + 14.0 + line as f32 * 18.0),
                egui::vec2(text_width, 18.0),
            );
            let mut line_ui = ui.new_child(
                egui::UiBuilder::new()
                    .id_salt(("text", &package.name, line))
                    .max_rect(line_rect),
            );
            let rich = if line == 0 {
                design::headline(&text, size)
            } else {
                RichText::new(&text).size(size).color(color)
            };
            line_ui
                .add(egui::Label::new(rich).truncate().selectable(false))
                .on_hover_text(text);
        }
        let installed = self.installed_versions.contains_key(&package.name)
            || package.installed_version.is_some();
        let op = repositories
            .is_none()
            .then(|| {
                self.single_update(package)
                    .or_else(|| (!installed).then(|| Operation::Install(package.clone())))
            })
            .flatten();
        let expanded = self.expanded_packages.contains(&package.name);
        let label = match &op {
            Some(Operation::Update(_)) => s.update,
            Some(_) => s.install,
            None => s.details,
        };
        let action_clicked = if repositories.is_some() {
            let openness = ui
                .ctx()
                .animate_bool_responsive(ui.id().with("disclosure_arrow"), expanded);
            let angle = openness * std::f32::consts::FRAC_PI_2;
            let points = [
                egui::vec2(-3.0, -5.0),
                egui::vec2(3.0, 0.0),
                egui::vec2(-3.0, 5.0),
            ]
            .map(|p| {
                action_rect.center()
                    + egui::vec2(
                        p.x * angle.cos() - p.y * angle.sin(),
                        p.x * angle.sin() + p.y * angle.cos(),
                    )
            });
            ui.painter().add(egui::Shape::line(
                points.to_vec(),
                egui::Stroke::new(2.0, design::palette(ui.ctx()).secondary),
            ));
            false // The whole group header, including the arrow, is clickable.
        } else {
            let mut action_ui = ui.new_child(
                egui::UiBuilder::new()
                    .id_salt(("action", &package.name))
                    .max_rect(action_rect),
            );
            design::pill(
                &mut action_ui,
                label,
                op.as_ref().is_none_or(|op| self.allowed(op)),
                false,
            )
            .clicked()
        };
        if repositories.is_some() && (action_clicked || response.clicked()) {
            if expanded {
                self.expanded_packages.remove(&package.name);
            } else {
                self.expanded_packages.insert(package.name.clone());
            }
            ui.ctx().request_repaint();
        } else if action_clicked {
            if let Some(op) = op {
                self.ask(op);
            } else {
                self.open_package(package.clone());
            }
        } else if response.clicked() {
            self.open_package(package.clone());
        }
        if repositories.is_none() && (queued || hovered) {
            let mut queue_ui = ui.new_child(
                egui::UiBuilder::new()
                    .id_salt(("queue", &package.name))
                    .max_rect(queue_rect),
            );
            let pill = design::small_pill(
                &mut queue_ui,
                if queued { "✓" } else { "+" },
                !self.running,
                queued,
            )
            .on_hover_text(if queued { s.in_queue } else { s.add_to_queue });
            if pill.clicked() {
                self.toggle_queue(package);
            }
        }
    }
    fn explore(&mut self, ui: &mut egui::Ui) {
        let s = self.s();
        if self.catalog_loading {
            design::loading_state(ui, s.loading);
            return;
        }
        if self.catalog.packages.is_empty() {
            self.catalog_state(
                ui,
                design::NavIcon::Discover,
                s.empty_explore_title,
                s.empty_explore_body,
            );
            return;
        }
        if let Some(error) = &self.error {
            design::callout(ui, design::Notice::Error, error);
            ui.add_space(10.0);
        }
        if let Some(error) = &self.catalog_error {
            design::callout(ui, design::Notice::Error, error);
            ui.add_space(10.0);
        }
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                let popular = if self.catalog.popularity_available {
                    s.section_popular
                } else {
                    s.section_applications
                };
                let indices: Vec<usize> = (0..self.catalog.packages.len()).take(12).collect();
                if !indices.is_empty() {
                    section_header(ui, popular, false, s.see_all);
                    self.catalog_grid(ui, &indices, "featured", true);
                    ui.add_space(28.0);
                }
                for category in catalog::CATEGORY_DEFINITIONS {
                    let indices = category_indices(&self.catalog, Some(category.id));
                    if indices.is_empty() {
                        continue;
                    }
                    if section_header(ui, self.lang.category_title(category.id), true, s.see_all) {
                        self.tab = Tab::Categories;
                        self.collection = Some(category.id.into());
                    }
                    self.catalog_grid(ui, &indices[..indices.len().min(12)], category.id, true);
                    ui.add_space(28.0);
                }
                for warning in &self.catalog.warnings {
                    ui.label(
                        RichText::new(warning)
                            .size(12.0)
                            .color(design::palette(ui.ctx()).secondary),
                    );
                }
                ui.add_space(12.0);
            });
    }
    /// Estado vazio ou de erro do catálogo, centralizado, para Explorar e
    /// Categorias.
    fn catalog_state(&self, ui: &mut egui::Ui, icon: design::NavIcon, title: &str, body: &str) {
        let s = self.s();
        match &self.catalog_error {
            Some(error) => design::state_block(
                ui,
                design::NavIcon::Close,
                design::Tint::Red,
                s.load_error_title,
                error,
            ),
            None => design::state_block(ui, icon, design::Tint::Gray, title, body),
        }
    }
    /// Resultados da busca: uma lista agrupada de linhas de 60 px.
    fn search_results(&mut self, ui: &mut egui::Ui, groups: &[Vec<usize>]) {
        let s = self.s();
        if groups.is_empty() {
            match &self.error {
                Some(error) => design::state_block(
                    ui,
                    design::NavIcon::Close,
                    design::Tint::Red,
                    s.load_error_title,
                    error,
                ),
                None => design::empty_state(
                    ui,
                    design::NavIcon::Search,
                    s.empty_search_title,
                    if self.aur {
                        s.empty_search_aur_body
                    } else {
                        s.empty_search_no_aur_body
                    },
                ),
            }
            return;
        }
        egui::ScrollArea::vertical()
            .id_salt("search_results")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                design::group(ui, |ui| {
                    for (position, group) in groups.iter().enumerate() {
                        let last = position + 1 == groups.len();
                        let packages: Vec<Package> = group
                            .iter()
                            .map(|&index| self.results[index].clone())
                            .collect();
                        if packages.len() == 1 {
                            if self.search_result_row(ui, &packages[0], last, None) {
                                self.open_package(packages[0].clone());
                            }
                        } else {
                            self.search_result_group(ui, &packages, last);
                        }
                    }
                });
                ui.add_space(20.0);
            });
    }
    /// Linha de 60 px dos resultados: ícone de 36 px, nome com a etiqueta de
    /// origem, chamada em uma linha, versão em mono e a cápsula da ação.
    /// Devolve se o corpo da linha foi clicado.
    fn search_result_row(
        &mut self,
        ui: &mut egui::Ui,
        package: &Package,
        last: bool,
        repositories: Option<usize>,
    ) -> bool {
        let s = self.s();
        let colors = design::palette(ui.ctx());
        let expanded = repositories.is_some() && self.expanded_packages.contains(&package.name);
        let installed = self.installed_versions.contains_key(&package.name)
            || package.installed_version.is_some();
        let op = repositories
            .is_none()
            .then(|| {
                self.single_update(package)
                    .or_else(|| (!installed).then(|| Operation::Install(package.clone())))
            })
            .flatten();
        let label = match &op {
            Some(Operation::Update(_)) => s.update,
            Some(_) => s.install,
            None => s.details,
        };
        let queued = self.queued_install(&package.name) || self.queued_remove(&package.name);
        let row_rect = egui::Rect::from_min_size(
            ui.cursor().min,
            egui::vec2(ui.available_width(), SEARCH_ROW_HEIGHT),
        );
        let body_rect = egui::Rect::from_min_max(
            row_rect.min,
            egui::pos2(row_rect.right() - SEARCH_ROW_ACTIONS, row_rect.bottom()),
        );
        let body = ui
            .interact(
                body_rect,
                ui.id().with(("search_body", &package.name)),
                egui::Sense::click(),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        let hovered = ui.rect_contains_pointer(row_rect);
        let mut action_clicked = false;
        let mut queue_clicked = false;
        design::row(
            ui,
            ("search_row", update_key(package)),
            SEARCH_ROW_HEIGHT,
            64.0,
            last,
            |ui| {
                design::app_icon_static(ui, package, 36.0);
                let text_width = (ui.available_width() - SEARCH_ROW_ACTIONS - 12.0).max(1.0);
                let (text_rect, response) = ui.allocate_exact_size(
                    egui::vec2(text_width, SEARCH_ROW_HEIGHT),
                    egui::Sense::hover(),
                );
                response.on_hover_text(display_name(package));
                let name = display_name(package);
                let mut column = ui.new_child(
                    egui::UiBuilder::new()
                        .id_salt(("search_text", &package.name))
                        .max_rect(egui::Rect::from_min_size(
                            egui::pos2(text_rect.left(), text_rect.center().y - 17.0),
                            egui::vec2(text_width, 34.0),
                        ))
                        .layout(egui::Layout::top_down(egui::Align::Min)),
                );
                column.spacing_mut().item_spacing = egui::vec2(8.0, 0.0);
                column.horizontal(|ui| {
                    let name_width = (ui.available_width() - SEARCH_ROW_TAG).max(1.0);
                    let galley = ui.painter().layout_job(row_text(
                        name,
                        design::font(design::TextRole::Headline),
                        colors.text,
                        17.0,
                        1,
                        name_width,
                    ));
                    let width = galley.size().x;
                    let (rect, _) =
                        ui.allocate_exact_size(egui::vec2(width, 18.0), egui::Sense::hover());
                    ui.painter().galley(
                        egui::pos2(rect.left(), rect.center().y - galley.size().y * 0.5),
                        galley,
                        colors.text,
                    );
                    match &package.source {
                        Source::Aur => {
                            design::tag(ui, s.aur_label, design::Notice::Warning)
                                .on_hover_text(s.aur_community_desc);
                        }
                        Source::Official(repo) => {
                            design::neutral_tag(ui, repo);
                        }
                        Source::Local => {
                            design::neutral_tag(ui, s.source_external);
                        }
                    }
                });
                column.add(
                    egui::Label::new(
                        RichText::new(tagline(package))
                            .font(design::font(design::TextRole::Callout))
                            .color(colors.secondary),
                    )
                    .truncate()
                    .selectable(false),
                );
                let mut right = ui.new_child(
                    egui::UiBuilder::new()
                        .id_salt(("search_action", &package.name))
                        .max_rect(ui.available_rect_before_wrap())
                        .layout(egui::Layout::right_to_left(egui::Align::Center)),
                );
                right.spacing_mut().item_spacing.x = 12.0;
                if repositories.is_some() {
                    let (rect, _) =
                        right.allocate_exact_size(egui::Vec2::splat(16.0), egui::Sense::hover());
                    let openness = ui.ctx().animate_bool_responsive(
                        ui.id().with(("search_disclosure", &package.name)),
                        expanded,
                    );
                    design::chevron(
                        right.painter(),
                        rect.center(),
                        16.0,
                        openness,
                        colors.secondary,
                    );
                }
                if let Some(count) = repositories {
                    right.label(
                        design::text(
                            design::TextRole::Callout,
                            format!("{count} {}", s.repo_available_many),
                        )
                        .color(colors.secondary),
                    );
                } else {
                    action_clicked = design::Button::new(label)
                        .small()
                        .enabled(op.as_ref().is_none_or(|op| self.allowed(op)))
                        .show(&mut right)
                        .clicked();
                    right.add(
                        egui::Label::new(
                            design::text(design::TextRole::Mono, package.version.clone())
                                .color(colors.secondary),
                        )
                        .selectable(false),
                    );
                }
                if queued || hovered {
                    queue_clicked = design::small_pill(
                        &mut right,
                        if queued { "✓" } else { "+" },
                        !self.running,
                        queued,
                    )
                    .on_hover_text(if queued { s.in_queue } else { s.add_to_queue })
                    .clicked();
                }
            },
        );
        if action_clicked {
            if let Some(op) = op {
                self.ask(op);
            } else {
                self.open_package(package.clone());
            }
        } else if queue_clicked {
            self.toggle_queue(package);
        }
        body.clicked() && !action_clicked && !queue_clicked
    }
    /// Grupo de um aplicativo com mais de um repositório, mantendo a mesma
    /// animação de expansão da lista de pacotes.
    fn search_result_group(&mut self, ui: &mut egui::Ui, packages: &[Package], last: bool) {
        let package = &packages[0];
        let id = ui.id().with(("search_repository_expansion", &package.name));
        let expanded = self.expanded_packages.contains(&package.name);
        let mut state = egui::collapsing_header::CollapsingState::load_with_default_open(
            ui.ctx(),
            id,
            expanded,
        );
        let clicked = self.search_result_row(ui, package, last && !expanded, Some(packages.len()));
        state.set_open(expanded);
        state.show_body_unindented(ui, |ui| {
            for (position, package) in packages.iter().enumerate() {
                let option_last = last && position + 1 == packages.len();
                ui.indent(("search_repository_option", update_key(package)), |ui| {
                    if self.search_result_row(ui, package, option_last, None) {
                        self.open_package(package.clone());
                    }
                });
            }
        });
        if clicked {
            if expanded {
                self.expanded_packages.remove(&package.name);
            } else {
                self.expanded_packages.insert(package.name.clone());
            }
            ui.ctx().request_repaint();
        }
    }
    fn worker(&self, task: impl FnOnce() -> Message + Send + 'static) {
        let tx = self.sender.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(task());
            ctx.request_repaint();
        });
    }
    /// Recarrega os dados da página atual, sem sair dela (Ctrl+R).
    fn reload_current(&mut self) {
        match self.tab {
            Tab::Explore => {
                if self.query.trim().is_empty() {
                    self.refresh();
                } else {
                    self.search();
                }
            }
            Tab::Categories => {
                if self.demo {
                    return;
                }
                self.catalog_loading = true;
                let prefer_pt = self.lang.is_pt();
                self.worker(move || Message::Catalog(catalog::load_for_lang(prefer_pt)));
            }
            Tab::Installed => self.refresh(),
            Tab::Updates => self.refresh_updates(),
            Tab::News => self.refresh_news(),
            Tab::Maintenance => {
                self.maintenance = None;
                self.load_maintenance();
            }
        }
    }
    fn refresh(&mut self) {
        if self.demo {
            return;
        }
        self.installed_loading = true;
        self.updates_loading = true;
        self.worker(|| Message::Installed(backend::installed()));
        self.load_updates();
    }
    /// Checks for updates without a terminal: `checkupdates` needs no sudo.
    fn load_updates(&mut self) {
        let config = self.config.clone();
        self.updates_loading = true;
        self.worker(move || Message::Updates(backend::updates_with_warnings_config(&config)));
    }
    fn refresh_updates(&mut self) {
        if self.demo {
            self.toast(ToastKind::Info, self.s().status_demo_noop);
            return;
        }
        self.load_updates();
    }
    fn load_news(&mut self) {
        if self.demo {
            self.news = news::demo();
            self.news_loading = false;
            self.news_error = None;
            return;
        }
        self.news_loading = true;
        self.news_error = None;
        self.worker(|| Message::News(news::load()));
    }
    /// Busca as notícias ignorando o cache, para o botão de recarregar.
    fn refresh_news(&mut self) {
        if self.demo {
            self.toast(ToastKind::Info, self.s().status_demo_noop);
            return;
        }
        self.news_loading = true;
        self.news_error = None;
        self.worker(|| Message::News(news::refresh()));
    }
    /// Notícia publicada depois da última atualização e ainda não aberta.
    fn news_is_unread(&self, item: &news::NewsItem) -> bool {
        item.is_new && !self.config.news_read.iter().any(|link| link == &item.link)
    }
    /// Notícias não lidas, da mais nova para a mais antiga.
    fn unread_news(&self) -> Vec<news::NewsItem> {
        let mut items: Vec<news::NewsItem> = self
            .news
            .items
            .iter()
            .filter(|item| self.news_is_unread(item))
            .cloned()
            .collect();
        items.sort_by_key(|item| std::cmp::Reverse(item.timestamp));
        items
    }
    /// Registra as notícias como lidas na configuração, guardando as 200 últimas.
    fn mark_news_read(&mut self, links: impl IntoIterator<Item = String>) {
        let mut changed = false;
        for link in links {
            if !self.config.news_read.contains(&link) {
                self.config.news_read.push(link);
                changed = true;
            }
        }
        if !changed {
            return;
        }
        let excess = self.config.news_read.len().saturating_sub(NEWS_READ_LIMIT);
        if excess > 0 {
            self.config.news_read.drain(..excess);
        }
        self.save_config();
    }
    /// Marks every unread item as read, for the notice on the Updates page.
    fn mark_all_news_read(&mut self) {
        let links: Vec<String> = self
            .unread_news()
            .into_iter()
            .map(|item| item.link)
            .collect();
        self.mark_news_read(links);
    }
    /// Abre a página de Notícias com o item já expandido e marcado como lido.
    fn open_news(&mut self, link: &str) {
        self.tab = Tab::News;
        self.selected = None;
        // The search box is shared by every tab: keep the text unless it would
        // hide the item being opened.
        let query = self.query.trim().to_lowercase();
        if !query.is_empty()
            && self
                .news
                .items
                .iter()
                .any(|item| item.link == link && !news_matches(item, &query))
        {
            self.query.clear();
        }
        self.news_selected = Some(link.to_owned());
        self.news_reading = true;
        self.news_scroll_to = Some(link.to_owned());
        self.mark_news_read([link.to_owned()]);
    }
    fn load_maintenance(&mut self) {
        if self.demo {
            self.maintenance = Some(maintenance::demo());
            self.maintenance_loading = false;
            return;
        }
        self.maintenance_loading = true;
        self.worker(|| Message::Maintenance(maintenance::load()));
    }
    fn search(&mut self) {
        self.search_due = None;
        self.searching = false;
        self.search_id += 1;
        self.error = None;
        if self.demo {
            let query = self.query.to_lowercase();
            self.results = self
                .demo_packages
                .clone()
                .into_iter()
                .filter(|p| {
                    (self.aur || p.source != Source::Aur)
                        && format!("{} {} {}", p.name, p.display_name, p.description)
                            .to_lowercase()
                            .contains(&query)
                })
                .collect();
            pacmanager::search::rank_results(&mut self.results, &self.query, Some(&self.catalog));
            return;
        }
        if self.query.trim().is_empty() {
            self.results.clear();
            self.searching = false;
            return;
        }
        self.searching = true;
        let id = self.search_id;
        let query = self.query.trim().to_owned();
        let aur = self.aur;
        self.worker(move || Message::Search(id, backend::search_with_warnings(&query, aur)));
    }
    fn schedule_search(&mut self, ctx: &egui::Context, now: Instant) {
        self.selected = None;
        self.expanded_packages.clear();
        self.search_id += 1;
        self.searching = false;
        self.results.clear();
        self.error = None;
        self.search_due =
            (!self.query.trim().is_empty()).then_some(now + Duration::from_millis(350));
        ctx.request_repaint_after(Duration::from_millis(350));
    }
    fn dispatch_due_search(&mut self, now: Instant) {
        if self.tab != Tab::Explore {
            self.search_due = None;
        } else if self.search_due.is_some_and(|due| now >= due) {
            self.search();
        }
    }
    fn receive(&mut self) {
        while let Ok(message) = self.receiver.try_recv() {
            match message {
                Message::Capabilities(c) => self.capabilities = Some(c),
                Message::Catalog(result) => {
                    self.catalog_loading = false;
                    match result {
                        Ok(packages) => {
                            self.catalog = packages;
                            pacmanager::search::rank_results(
                                &mut self.results,
                                &self.query,
                                Some(&self.catalog),
                            );
                        }
                        Err(error) => self.catalog_error = Some(error),
                    }
                }
                Message::Installed(result) => {
                    self.installed_loading = false;
                    match result {
                        Ok(p) => {
                            self.installed_versions = p
                                .iter()
                                .filter_map(|p| {
                                    p.installed_version.clone().map(|v| (p.name.clone(), v))
                                })
                                .collect();
                            self.installed = p;
                            for package in &mut self.results {
                                package.installed_version =
                                    self.installed_versions.get(&package.name).cloned();
                            }
                            if let Some(package) = &mut self.selected {
                                package.installed_version =
                                    self.installed_versions.get(&package.name).cloned();
                            }
                        }
                        Err(e) => self.error = Some(e),
                    }
                }
                Message::Updates(result) => {
                    self.updates_loading = false;
                    match result {
                        Ok(updates) => {
                            self.updates = updates.packages;
                            self.ignored_updates = updates.ignored;
                            self.reindex_updates();
                            if updates.warning.is_some() {
                                self.error = updates.warning;
                            }
                        }
                        Err(e) => self.error = Some(e),
                    }
                }
                Message::Search(id, result) if id == self.search_id => {
                    self.searching = false;
                    match result {
                        Ok((p, warning)) => {
                            if let Some(selected) = &mut self.selected
                                && let Some(package) = p.iter().find(|p| {
                                    p.name == selected.name && p.source == selected.source
                                })
                            {
                                *selected = package.clone();
                                selected.installed_version =
                                    self.installed_versions.get(&selected.name).cloned();
                            }
                            self.results = p;
                            pacmanager::search::rank_results(
                                &mut self.results,
                                &self.query,
                                Some(&self.catalog),
                            );
                            self.error = warning;
                        }
                        Err(e) => self.error = Some(e),
                    }
                }
                Message::Search(_, _) => {}
                Message::News(result) => {
                    self.news_loading = false;
                    match result {
                        Ok(feed) => {
                            self.news = feed;
                            self.news_error = None;
                        }
                        Err(error) => self.news_error = Some(error),
                    }
                }
                Message::Details(id, result) if id == self.details_request_id => {
                    self.details_loading = false;
                    match result {
                        Ok(details) => self.details = Some(details),
                        Err(error) => self.details_error = Some(error),
                    }
                }
                Message::Details(_, _) => {}
                Message::AurComments(id, offset, result) if id == self.aur_comments_request_id => {
                    self.aur_comments_loading = false;
                    match result {
                        Ok(page) => {
                            // A primeira página substitui a lista; as outras
                            // entram no fim, sem repetir um comentário.
                            if offset == 0 {
                                self.aur_comments.clear();
                            }
                            for comment in page.comments {
                                if !self.aur_comments.iter().any(|known| known.id == comment.id) {
                                    self.aur_comments.push(comment);
                                }
                            }
                            self.aur_comments_next = offset + aur_comments::PAGE_SIZE;
                            self.aur_comments_has_more = page.has_more;
                            self.aur_comments_error = None;
                        }
                        Err(error) => self.aur_comments_error = Some(error),
                    }
                }
                Message::AurComments(_, _, _) => {}
                Message::Screenshot(name, url, result) => {
                    self.screenshots_pending.remove(&url);
                    let context = self.ctx.clone();
                    if self.selected.as_ref().is_some_and(|p| p.name == name)
                        && self.screenshots.len() < SCREENSHOT_LIMIT
                        && let Ok(bytes) = result
                        && let Ok(texture) = decode_screenshot(&context, &url, &bytes)
                    {
                        self.screenshots.push((url, texture));
                    }
                }
                Message::OptionalDep(name, resolved) => {
                    if let Some(package) = resolved {
                        self.ask(Operation::Install(package));
                    } else {
                        let s = self.s();
                        self.error = Some(format!("{}: {name}", s.not_found));
                    }
                }
                Message::Maintenance(report) => {
                    self.maintenance_loading = false;
                    self.maintenance = Some(report);
                }
                Message::Operation(result) => {
                    self.running = false;
                    if self.pending_batch {
                        self.pending_batch = false;
                        if result.is_ok() {
                            self.queue_install.clear();
                            self.queue_remove.clear();
                        }
                    }
                    if self.pending_aur_updates {
                        self.pending_aur_updates = false;
                        if result.is_ok() {
                            self.aur_selection.clear();
                        }
                    }
                    match result {
                        Ok(()) => {
                            let s = self.s();
                            self.toast(ToastKind::Done, s.status_done);
                            self.maintenance = None;
                            self.refresh();
                            if self.tab == Tab::Explore {
                                self.search();
                            }
                        }
                        Err(e) => {
                            let s = self.s();
                            self.toast(ToastKind::Failed, s.status_failed);
                            self.error = Some(e);
                        }
                    }
                }
            }
        }
    }
    fn allowed(&self, operation: &Operation) -> bool {
        if self.running {
            return false;
        }
        let Some(capabilities) = &self.capabilities else {
            return false;
        };
        if !capabilities.pacman || !capabilities.terminal {
            return false;
        }
        let helper = |package: &Package| {
            !matches!(package.source, Source::Aur) || capabilities.has_aur_helper()
        };
        match operation {
            Operation::Install(package) => package.source != Source::Local && helper(package),
            // Um único pacote oficial não tem atualização própria: `pacman -S`
            // seria uma atualização parcial.
            Operation::Update(package) => matches!(package.source, Source::Aur) && helper(package),
            // A atualização em lote é só do AUR: as oficiais entram na
            // atualização do sistema.
            Operation::UpdateAur(packages) => {
                !packages.is_empty()
                    && capabilities.has_aur_helper()
                    && packages.iter().all(|package| {
                        matches!(package.source, Source::Aur) && package.installed_version.is_some()
                    })
            }
            Operation::Remove(_) | Operation::RemoveRecursive(_) | Operation::Upgrade => true,
            Operation::RemoveOrphans(names) => !names.is_empty(),
            Operation::CleanCache(CacheTarget::PacmanKeepRecent) => capabilities.paccache,
            Operation::CleanCache(CacheTarget::PacmanUnused) => true,
            Operation::CleanCache(CacheTarget::Aur) => capabilities.has_aur_helper(),
            Operation::Batch {
                install, remove, ..
            } => {
                (!install.is_empty() || !remove.is_empty())
                    && install
                        .iter()
                        .all(|package| package.source != Source::Local && helper(package))
            }
        }
    }
    fn execute(&mut self, operation: Operation) {
        if !self.allowed(&operation) {
            return;
        }
        let s = self.s();
        if self.demo {
            self.toast(ToastKind::Info, s.status_demo_noop);
            if matches!(operation, Operation::Batch { .. }) {
                self.queue_install.clear();
                self.queue_remove.clear();
            }
            return;
        }
        self.running = true;
        self.error = None;
        self.toast(ToastKind::Running, s.status_terminal);
        self.pending_batch = matches!(operation, Operation::Batch { .. });
        self.pending_aur_updates = matches!(operation, Operation::UpdateAur(_));
        let config = self.config.clone();
        self.worker(move || Message::Operation(backend::execute_with_config(&operation, &config)));
    }
    /// Posição dos controles do popover de ajustes: o tema e o idioma em uso
    /// nesta execução, inclusive quando `--theme` ou `--lang` os trocaram.
    fn settings_switches(&self) -> (usize, usize) {
        let theme = match self.config.theme {
            config::ThemeSetting::Light => 0,
            config::ThemeSetting::Dark => 1,
            config::ThemeSetting::System => 2,
        };
        (theme, usize::from(self.lang.is_pt()))
    }
    /// Secondary preferences live behind a click, never always visible.
    fn preferences_menu(&mut self, button: &egui::Response) {
        let s = self.s();
        let ctx = button.ctx.clone();
        let colors = design::palette(&ctx);
        let terminals = self
            .capabilities
            .as_ref()
            .map(|c| c.terminals.clone())
            .unwrap_or_default();
        let helpers = self
            .capabilities
            .as_ref()
            .map(|c| c.aur_helpers.clone())
            .unwrap_or_default();
        let terminal = self.config.terminal.clone();
        let helper = self.config.aur_helper.clone();
        let mut theme = self.config.theme;
        let mut language = self.config.language;
        let mut helper_choice = match &helper {
            Some(name) => helpers
                .iter()
                .position(|candidate| candidate == name)
                .unwrap_or(0),
            None => helpers.len(),
        };
        let mut theme_changed = false;
        let mut language_changed = false;
        let mut helper_changed = false;
        let mut menu_terminal: Option<Option<String>> = None;
        egui::Popup::menu(button)
            .align(egui::RectAlign::TOP_START)
            .gap(0.0)
            .frame(egui::Frame::popup(&ctx.style_of(ctx.theme())).inner_margin(egui::Margin::ZERO))
            .show(|ui| {
                ui.set_width(300.0);
                ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                // O popover do protótipo tem 300 px e 8 px de recuo vertical,
                // sem margem extra da moldura de menu.
                ui.add_space(8.0);
                let (title, _) =
                    ui.allocate_exact_size(egui::vec2(300.0, 29.0), egui::Sense::hover());
                ui.painter().text(
                    egui::pos2(title.left() + 12.0, title.center().y),
                    egui::Align2::LEFT_CENTER,
                    s.nav_settings,
                    design::semibold_font(design::TextRole::Headline.size()),
                    colors.text,
                );
                let (mut theme_index, mut language_index) = self.settings_switches();
                let theme_labels = [s.theme_light, s.theme_dark, s.theme_auto];
                settings_field(ui, s.pref_appearance, |ui| {
                    if design::segmented_control_width(
                        ui,
                        "settings_theme",
                        &theme_labels,
                        &mut theme_index,
                        168.0,
                    )
                    .changed()
                    {
                        theme = match theme_index {
                            0 => config::ThemeSetting::Light,
                            1 => config::ThemeSetting::Dark,
                            _ => config::ThemeSetting::System,
                        };
                        theme_changed = true;
                    }
                });
                let language_labels = [s.lang_en_short, s.lang_pt_short];
                settings_field(ui, s.pref_language, |ui| {
                    if design::segmented_control_width(
                        ui,
                        "settings_language",
                        &language_labels,
                        &mut language_index,
                        168.0,
                    )
                    .changed()
                    {
                        language = if language_index == 0 {
                            LangPreference::En
                        } else {
                            LangPreference::PtBr
                        };
                        language_changed = true;
                    }
                });
                if helpers.len() > 1 {
                    let mut labels: Vec<&str> =
                        helpers.iter().map(String::as_str).take(2).collect();
                    labels.push(s.theme_auto);
                    let auto_index = labels.len() - 1;
                    if helper_choice >= auto_index {
                        helper_choice = auto_index;
                    }
                    settings_field(ui, s.pref_aur_helper, |ui| {
                        if design::segmented_control_width(
                            ui,
                            "settings_helper",
                            &labels,
                            &mut helper_choice,
                            168.0,
                        )
                        .changed()
                        {
                            helper_changed = true;
                        }
                    });
                } else {
                    settings_field(ui, s.pref_aur_helper, |ui| {
                        ui.label(
                            RichText::new(helper.as_deref().unwrap_or(s.pref_auto))
                                .size(design::TextRole::Body.size())
                                .color(colors.secondary),
                        );
                    });
                }
                let value = terminal.as_deref().unwrap_or(s.pref_auto);
                let row = settings_menu_row(ui, s.pref_terminal, value);
                egui::Popup::menu(&row)
                    .align(egui::RectAlign::RIGHT_START)
                    .gap(6.0)
                    .show(|ui| {
                        ui.set_width(160.0);
                        for (label, choice) in std::iter::once((s.pref_auto, None)).chain(
                            terminals
                                .iter()
                                .map(|name| (name.as_str(), Some(name.clone()))),
                        ) {
                            if design::menu_item(ui, label, terminal == choice).clicked() {
                                menu_terminal = Some(choice);
                                ui.close();
                            }
                        }
                    });
                ui.add_space(8.0);
            });
        if theme_changed {
            let persist = !self.demo;
            self.apply_theme(theme, persist);
        }
        if language_changed {
            let persist = !self.demo;
            self.apply_language(language, persist);
        }
        if helper_changed {
            let auto = helpers.len().min(2);
            self.config.aur_helper = if helper_choice >= auto {
                None
            } else {
                helpers.get(helper_choice).cloned()
            };
            self.save_config();
        }
        if let Some(choice) = menu_terminal {
            self.config.terminal = choice;
            self.save_config();
        }
    }
    /// Compact notice on the Updates page, shown only while something is unread.
    fn news_notice(&mut self, ui: &mut egui::Ui) {
        let s = self.s();
        let unread = self.unread_news();
        let Some(newest) = unread.first().cloned() else {
            return;
        };
        let colors = design::palette(ui.ctx());
        let total = unread.len();
        let intervention = news::mentions_intervention(&newest.title);
        let today = i18n::today_utc();
        let mut meta = format!(
            "{} · {}",
            s.arch_news_title,
            relative_day_label(self.lang, newest.timestamp, today)
        );
        if total > 1 {
            meta.push_str(&format!(" · +{} {}", total - 1, s.news_unread_many));
        }
        let mut open = false;
        let mut mark_read = false;
        let read_width = design::Button::new(s.news_read)
            .small()
            .kind(design::ButtonKind::Neutral)
            .width(ui);
        // A faixa é um grupo laranja suave com uma linha de 56 px.
        egui::Frame::new()
            .fill(colors.orange_soft)
            .corner_radius(12)
            .inner_margin(egui::Margin::ZERO)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                design::row(ui, "news_notice", 56.0, 14.0, true, |ui| {
                    design::icon_tile(ui, design::NavIcon::News, design::Tint::Orange, 28.0);
                    let trailing = read_width + 8.0 + 24.0;
                    let text_width = (ui.available_width() - trailing - 12.0).max(80.0);
                    ui.allocate_ui_with_layout(
                        egui::vec2(text_width, 34.0),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            ui.spacing_mut().item_spacing.y = 0.0;
                            ui.add(
                                egui::Label::new(design::headline(&newest.title, 13.0))
                                    .truncate()
                                    .selectable(false),
                            );
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(&meta)
                                            .size(design::TextRole::Callout.size())
                                            .color(colors.secondary),
                                    )
                                    .truncate()
                                    .selectable(false),
                                );
                                if intervention {
                                    design::tag(
                                        ui,
                                        s.news_intervention_tag,
                                        design::Notice::Warning,
                                    );
                                }
                            });
                        },
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        mark_read =
                            design::small_icon_button(ui, design::NavIcon::Close, s.news_mark_read)
                                .clicked();
                        open = design::Button::new(s.news_read)
                            .small()
                            .kind(design::ButtonKind::Neutral)
                            .show(ui)
                            .clicked();
                    });
                });
            });
        ui.add_space(24.0);
        if mark_read {
            self.mark_all_news_read();
        }
        if open {
            self.open_news(&newest.link);
        }
    }
    /// Seleção da página de Notícias: a notícia escolhida pelo usuário, se a
    /// lista ainda a mostra, senão a mais recente ainda não lida e, por fim,
    /// a mais recente.
    fn news_selection(&self, items: &[news::NewsItem]) -> Option<String> {
        self.news_selected
            .as_ref()
            .filter(|link| items.iter().any(|item| &item.link == *link))
            .cloned()
            .or_else(|| {
                items
                    .iter()
                    .find(|item| self.news_is_unread(item))
                    .or_else(|| items.first())
                    .map(|item| item.link.clone())
            })
    }
    /// Seleciona uma notícia, marca como lida e traz a linha para a vista.
    fn select_news(&mut self, item: &news::NewsItem) {
        let unread = self.news_is_unread(item);
        self.news_selected = Some(item.link.clone());
        self.news_reading = true;
        self.news_scroll_to = Some(item.link.clone());
        if unread {
            self.mark_news_read([item.link.clone()]);
        }
    }
    /// Página de Notícias: lista à esquerda e artigo à direita, cada coluna com
    /// rolagem própria. Em janelas estreitas uma coluna substitui a outra.
    fn news_page(&mut self, ui: &mut egui::Ui) {
        let colors = design::palette(ui.ctx());
        // A página ocupa a coluna de conteúdo inteira, sem o recuo de 32 px e
        // sem a margem de 28 px no topo que as outras telas usam.
        let content = ui.max_rect();
        let page = egui::Rect::from_min_max(
            egui::pos2(content.left() - 32.0, content.top() - 28.0),
            egui::pos2(content.right() + 32.0, content.bottom() + 32.0),
        );
        let mut root = ui.new_child(
            egui::UiBuilder::new()
                .id_salt("news_page")
                .max_rect(page)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        let ui = &mut root;
        let today = i18n::today_utc();
        let query = self.query.trim().to_lowercase();
        let mut items: Vec<news::NewsItem> = self.news.items.clone();
        items.sort_by_key(|item| std::cmp::Reverse(item.timestamp));
        if !query.is_empty() {
            items.retain(|item| news_matches(item, &query));
        }
        let mut selected = self.news_selection(&items);
        // As setas mudam a seleção enquanto o foco está na lista.
        let focused = ui.ctx().memory(|memory| memory.focused());
        let list_focused =
            focused.is_some_and(|id| items.iter().any(|item| news_row_id(&item.link) == id));
        if list_focused
            && let Some(index) = selected
                .as_ref()
                .and_then(|link| items.iter().position(|item| &item.link == link))
        {
            let step = ui.input_mut(|input| {
                if input.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown) {
                    1
                } else if input.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp) {
                    -1
                } else {
                    0
                }
            });
            if step != 0 {
                let target = (index as isize + step).clamp(0, items.len() as isize - 1) as usize;
                if target != index {
                    let item = items[target].clone();
                    self.select_news(&item);
                    ui.ctx()
                        .memory_mut(|memory| memory.request_focus(news_row_id(&item.link)));
                    selected = Some(item.link);
                }
            }
        }
        let wide = page.width() >= NEWS_SPLIT_WIDTH;
        let selected_item = selected
            .as_ref()
            .and_then(|link| items.iter().find(|item| &item.link == link))
            .cloned();
        // Em janela estreita o artigo ocupa a coluna no lugar da lista.
        let reading = !wide && self.news_reading && selected_item.is_some();
        if wide {
            ui.painter().vline(
                page.left() + NEWS_LIST_WIDTH,
                page.y_range(),
                egui::Stroke::new(1.0, colors.separator),
            );
        }
        if wide || !reading {
            let list = if wide {
                egui::Rect::from_min_size(page.min, egui::vec2(NEWS_LIST_WIDTH, page.height()))
            } else {
                page
            };
            self.news_list(ui, list, &items, selected.as_deref(), today);
        }
        if let Some(item) = selected_item
            && (wide || reading)
        {
            let pane = if wide {
                egui::Rect::from_min_max(
                    egui::pos2(page.left() + NEWS_LIST_WIDTH, page.top()),
                    page.max,
                )
            } else {
                page
            };
            self.news_article_pane(ui, pane, &item, wide);
        }
    }
    /// Coluna da lista: cabeçalho com o título, a contagem e as duas ações,
    /// depois os itens, que rolam dentro da própria coluna.
    fn news_list(
        &mut self,
        ui: &mut egui::Ui,
        rect: egui::Rect,
        items: &[news::NewsItem],
        selected: Option<&str>,
        today: (i64, u32, u32),
    ) {
        let s = self.s();
        let colors = design::palette(ui.ctx());
        let unread = self.unread_news().len();
        let loading = self.news_loading;
        let mut column = ui.new_child(
            egui::UiBuilder::new()
                .id_salt("news_list")
                .max_rect(rect)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        let ui = &mut column;
        let header = egui::Rect::from_min_size(
            egui::pos2(rect.left() + 24.0, rect.top() + 28.0),
            egui::vec2((rect.width() - 40.0).max(0.0), 52.0),
        );
        // O título grande cabe na coluna até a caixa das ações; um título
        // longo, como "Notícias do Arch", quebra em duas linhas e empurra a
        // lista, em vez de passar por baixo dos ícones.
        let title = news_galley(
            ui,
            s.nav_news,
            design::bold_font(design::TextRole::LargeTitle.size()),
            colors.text,
            (header.width() - 68.0).max(80.0),
            32.0,
            2,
        );
        let title_height = title.size().y.max(32.0);
        ui.painter()
            .galley(egui::pos2(header.left(), header.top()), title, colors.text);
        let subtitle = if loading && self.news.items.is_empty() {
            s.loading.to_owned()
        } else if unread > 0 {
            self.lang
                .plural(unread, s.news_unread_one, s.news_unread_many)
        } else {
            s.news_all_read.to_owned()
        };
        paint_text_line(
            ui.painter(),
            &subtitle,
            design::font(design::TextRole::Body),
            colors.secondary,
            header.left(),
            header.top() + title_height + 2.0,
            18.0,
        );
        // As duas ações ficam na caixa de 32 px alinhada ao topo do título.
        let mut actions = ui.new_child(
            egui::UiBuilder::new()
                .id_salt("news_actions")
                .max_rect(egui::Rect::from_min_max(
                    egui::pos2(header.right() - 60.0, header.top()),
                    egui::pos2(header.right(), header.top() + 32.0),
                ))
                .layout(egui::Layout::right_to_left(egui::Align::Center)),
        );
        actions.spacing_mut().item_spacing.x = 4.0;
        if design::icon_button(
            &mut actions,
            design::NavIcon::Updates,
            s.news_reload_tooltip,
        )
        .clicked()
        {
            self.refresh_news();
        }
        if design::icon_button(&mut actions, design::NavIcon::Check, s.news_mark_all_read).clicked()
        {
            self.mark_all_news_read();
        }
        let mut list = ui.new_child(
            egui::UiBuilder::new()
                .id_salt("news_items")
                .max_rect(egui::Rect::from_min_max(
                    egui::pos2(
                        rect.left() + 10.0,
                        header.top() + title_height + 2.0 + 18.0 + 16.0,
                    ),
                    egui::pos2(rect.right() - 10.0, rect.bottom()),
                ))
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        // Avisos do feed ficam no alto da coluna, sem sair da lista.
        if let Some(error) = &self.error {
            design::callout(&mut list, design::Notice::Error, error);
            list.add_space(10.0);
        }
        if let Some(warning) = &self.news.warning {
            design::callout(&mut list, design::Notice::Warning, warning);
            list.add_space(10.0);
        }
        if items.is_empty() {
            if loading {
                centered_loader(&mut list);
            } else if let Some(error) = &self.news_error {
                design::empty_state(&mut list, design::NavIcon::News, s.news_error_title, error);
            } else if !self.news.items.is_empty() {
                design::empty_state(
                    &mut list,
                    design::NavIcon::Search,
                    s.empty_filter_title,
                    s.empty_filter_body,
                );
            } else {
                design::empty_state(
                    &mut list,
                    design::NavIcon::News,
                    s.news_empty_title,
                    s.news_empty_body,
                );
            }
            self.news_scroll_to = None;
            return;
        }
        egui::ScrollArea::vertical()
            .id_salt("news_list_scroll")
            .auto_shrink([false, false])
            .show(&mut list, |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                for (index, item) in items.iter().enumerate() {
                    let is_selected = selected == Some(item.link.as_str());
                    // O protótipo só separa itens que têm um vizinho depois e
                    // que não são o primeiro nem o selecionado.
                    let separator = !is_selected && index > 0 && index + 1 < items.len();
                    let response = self.news_list_item(ui, item, is_selected, separator, today);
                    if self.news_scroll_to.as_deref() == Some(item.link.as_str()) {
                        response.scroll_to_me(Some(egui::Align::TOP));
                        self.news_scroll_to = None;
                    }
                    if response.clicked() {
                        self.select_news(item);
                    }
                }
                ui.add_space(24.0);
            });
        // Um pedido de rolagem vive um frame: some quando a linha não foi
        // desenhada, por exemplo quando o filtro a esconde.
        self.news_scroll_to = None;
    }
    /// Um item da lista: fundo do item selecionado, ponto de não lida, título em
    /// até três linhas e a data com a etiqueta de intervenção.
    fn news_list_item(
        &self,
        ui: &mut egui::Ui,
        item: &news::NewsItem,
        selected: bool,
        separator: bool,
        today: (i64, u32, u32),
    ) -> egui::Response {
        let s = self.s();
        let colors = design::palette(ui.ctx());
        let unread = self.news_is_unread(item);
        let intervention = news::mentions_intervention(&item.title);
        let date = short_date_label(self.lang, item.timestamp, today);
        let text_color = if selected {
            Color32::WHITE
        } else {
            colors.text
        };
        let text_left = 24.0;
        let text_width = (ui.available_width() - text_left - 12.0).max(40.0);
        let title = news_galley(
            ui,
            &item.title,
            design::font(design::TextRole::Headline),
            text_color,
            text_width,
            NEWS_ITEM_LINE,
            3,
        );
        let height = 10.0 + title.size().y + 4.0 + 16.0 + 10.0;
        let (_, rect) = ui.allocate_space(egui::vec2(ui.available_width(), height));
        let response = ui.interact(rect, news_row_id(&item.link), egui::Sense::click());
        if selected {
            ui.painter().rect_filled(rect, 10.0, colors.accent);
        } else {
            let hover = ui.ctx().animate_bool_with_time(
                response.id.with("hover"),
                response.hovered(),
                0.12,
            );
            if hover > 0.0 {
                ui.painter().rect_filled(
                    rect,
                    10.0,
                    Color32::TRANSPARENT.lerp_to_gamma(colors.group_hover, hover),
                );
            }
        }
        if unread {
            ui.painter().circle_filled(
                egui::pos2(rect.left() + 12.5, rect.top() + 19.5),
                3.5,
                if selected {
                    Color32::WHITE
                } else {
                    colors.accent
                },
            );
        }
        ui.painter().galley(
            egui::pos2(rect.left() + text_left, rect.top() + 10.0),
            title.clone(),
            text_color,
        );
        let mut meta = ui.new_child(
            egui::UiBuilder::new()
                .id_salt(("news_meta", item.link.as_str()))
                .max_rect(egui::Rect::from_min_size(
                    egui::pos2(rect.left() + text_left, rect.top() + 14.0 + title.size().y),
                    egui::vec2(text_width, 16.0),
                ))
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        meta.spacing_mut().item_spacing.x = 6.0;
        let date_color = if selected {
            Color32::from_rgba_unmultiplied(255, 255, 255, 204)
        } else {
            colors.secondary
        };
        meta.add(
            egui::Label::new(RichText::new(&date).size(12.0).color(date_color)).selectable(false),
        );
        if intervention {
            if selected {
                design::tag_custom(
                    &mut meta,
                    s.news_intervention_tag,
                    Color32::WHITE,
                    Color32::from_rgba_unmultiplied(255, 255, 255, 56),
                );
            } else {
                design::tag(&mut meta, s.news_intervention_tag, design::Notice::Warning);
            }
        }
        if separator {
            ui.painter().rect_filled(
                egui::Rect::from_min_max(
                    egui::pos2(rect.left() + 24.0, rect.bottom()),
                    egui::pos2(rect.right() - 12.0, rect.bottom() + 1.0),
                ),
                0.0,
                colors.separator,
            );
        }
        response
    }
    /// Coluna do artigo: data, título, corpo e a ação de abrir a notícia no
    /// navegador, com rolagem própria.
    fn news_article_pane(
        &mut self,
        ui: &mut egui::Ui,
        rect: egui::Rect,
        item: &news::NewsItem,
        wide: bool,
    ) {
        let s = self.s();
        let colors = design::palette(ui.ctx());
        let today = i18n::today_utc();
        let meta = news_meta_label(self.lang, item.timestamp, today);
        let intervention = news::mentions_intervention(&item.title);
        let mut open_url: Option<String> = None;
        let mut back = false;
        let mut pane = ui.new_child(
            egui::UiBuilder::new()
                .id_salt("news_article")
                .max_rect(rect)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        egui::ScrollArea::vertical()
            .id_salt(("news_article_scroll", item.link.as_str()))
            .auto_shrink([false, false])
            .show(&mut pane, |ui| {
                if !wide {
                    // Numa janela estreita o artigo volta para a lista.
                    ui.add_space(12.0);
                    ui.horizontal(|ui| {
                        ui.add_space(20.0);
                        back = design::back_button_labeled(ui, s.nav_news).clicked();
                    });
                }
                egui::Frame::new()
                    .inner_margin(egui::Margin {
                        left: 32,
                        right: 32,
                        top: 28,
                        bottom: 32,
                    })
                    .show(ui, |ui| {
                        ui.set_max_width(NEWS_READING_WIDTH.min(ui.available_width()));
                        ui.spacing_mut().item_spacing.y = 0.0;
                        // A faixa de metadados tem a altura fixa de 16 px da
                        // etiqueta, para o título começar sempre no mesmo ponto.
                        ui.allocate_ui_with_layout(
                            egui::vec2(ui.available_width(), 16.0),
                            egui::Layout::left_to_right(egui::Align::Center),
                            |ui| {
                                ui.spacing_mut().item_spacing.x = 8.0;
                                if intervention {
                                    design::tag(
                                        ui,
                                        s.news_intervention_tag,
                                        design::Notice::Warning,
                                    );
                                }
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(&meta).size(12.0).color(colors.secondary),
                                    )
                                    .selectable(false),
                                );
                            },
                        );
                        ui.add_space(8.0);
                        let wrap = NEWS_READING_WIDTH.min(ui.available_width());
                        let title = news_galley(
                            ui,
                            &item.title,
                            design::bold_font(22.0),
                            colors.text,
                            wrap,
                            NEWS_TITLE_LINE,
                            usize::MAX,
                        );
                        let (rect, _) = ui.allocate_exact_size(title.size(), egui::Sense::hover());
                        ui.painter().galley(rect.min, title, colors.text);
                        ui.add_space(16.0);
                        news_article(ui, item, s, &mut open_url);
                        ui.add_space(24.0);
                        if design::Button::new(s.news_open_site)
                            .kind(design::ButtonKind::Neutral)
                            .icon(design::NavIcon::ExternalLink)
                            .show(ui)
                            .clicked()
                        {
                            open_url = Some(item.link.clone());
                        }
                    });
            });
        if back {
            self.news_reading = false;
        }
        if let Some(url) = open_url {
            self.open_link(&url);
        }
    }
    /// Resumo do espaço recuperável e as quatro seções que abrem: órfãos,
    /// cache, `.pacnew` e histórico.
    fn maintenance_page(&mut self, ui: &mut egui::Ui) {
        let s = self.s();
        let lang = self.lang;
        let today = i18n::today_utc();
        let report = self.maintenance.clone();
        let loading = self.maintenance_loading;
        let subtitle = match &report {
            Some(report) if !loading => {
                let attention = usize::from(!report.orphans.is_empty())
                    + usize::from(!report.pacnew_files.is_empty());
                let summary = if attention > 0 {
                    lang.plural(attention, s.maint_attention_one, s.maint_attention_many)
                } else {
                    s.maint_all_good.to_owned()
                };
                format!("{} · {summary}", s.subtitle_maintenance)
            }
            _ if loading => s.loading.to_owned(),
            _ => s.subtitle_maintenance.to_owned(),
        };
        let mut reload = false;
        page_header(ui, s.title_maintenance, &subtitle, |ui| {
            // A seta circular das atualizações é o mesmo glifo de recarregar.
            if design::bordered_icon_button(ui, design::NavIcon::Updates, s.reload_tooltip)
                .clicked()
            {
                reload = true;
            }
        });
        if reload {
            self.maintenance = None;
            self.load_maintenance();
        }
        if let Some(error) = &self.error {
            design::callout(ui, design::Notice::Error, error);
            ui.add_space(10.0);
        }
        let Some(report) = report else {
            if loading {
                egui::ScrollArea::vertical()
                    .id_salt("maintenance")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = MAINTENANCE_GROUP_GAP;
                        for (id, icon, tint, title, section_subtitle) in [
                            (
                                "orphans",
                                design::NavIcon::Package,
                                design::Tint::Orange,
                                s.maint_orphans_title,
                                s.maint_orphans_subtitle,
                            ),
                            (
                                "cache",
                                design::NavIcon::Archive,
                                design::Tint::Blue,
                                s.maint_cache_title,
                                s.maint_cache_subtitle,
                            ),
                            (
                                "pacnew",
                                design::NavIcon::Document,
                                design::Tint::Indigo,
                                s.maint_pacnew_title,
                                s.maint_pacnew_subtitle,
                            ),
                            (
                                "history",
                                design::NavIcon::Clock,
                                design::Tint::Gray,
                                s.maint_history_title,
                                s.maint_history_subtitle,
                            ),
                        ] {
                            maintenance_section(
                                ui,
                                egui::Id::new(("maintenance", id)),
                                title,
                                false,
                                false,
                                |ui| {
                                    maintenance_card_header(
                                        ui,
                                        icon,
                                        tint,
                                        title,
                                        section_subtitle,
                                        design::Status::Loading(s.maint_checking),
                                        false,
                                    );
                                },
                                |_| {},
                            );
                        }
                    });
            }
            return;
        };
        let orphans = &report.orphans;
        let cache = &report.cache;
        let pacnew = &report.pacnew_files;
        let history = &report.history;
        let cache_bytes = cache_total(cache);
        let orphans_size = maintenance::orphans_total(orphans);
        let orphans_summary = lang.plural(orphans.len(), s.package_one, s.package_many);
        let pacnew_summary = lang.plural(pacnew.len(), s.file_one, s.file_many);
        let cache_summary = maintenance::format_bytes(cache_bytes);
        let history_summary = match history.first() {
            Some(entry) => {
                let date = i18n::parse_iso_date(&entry.date)
                    .map(|date| lang.relative_day(date, today))
                    .unwrap_or_else(|| entry.date.clone());
                s.maint_history_last.replace("{date}", &date)
            }
            None => s.maint_history_none.to_owned(),
        };
        let mut operation = None;
        egui::ScrollArea::vertical()
            .id_salt("maintenance")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = MAINTENANCE_GROUP_GAP;
                if !report.warnings.is_empty() {
                    design::callout_with(ui, design::Notice::Warning, |ui| {
                        ui.spacing_mut().item_spacing.y = 4.0;
                        ui.add(
                            egui::Label::new(design::headline(s.maint_warnings_title, 12.5))
                                .selectable(false),
                        );
                        for warning in &report.warnings {
                            ui.add(
                                egui::Label::new(RichText::new(warning).size(12.5))
                                    .wrap()
                                    .selectable(false),
                            );
                        }
                    });
                }
                reclaim_card(
                    ui,
                    [
                        cache.pacman_reclaim_bytes,
                        cache.aur_reclaim_bytes,
                        orphans_size,
                    ],
                    s,
                );
                // A folga entre o resumo e a primeira seção é de 20 px.
                ui.add_space(8.0);
                let orphans_open = self.maintenance_open.contains("orphans");
                let orphans_expandable = !orphans.is_empty();
                let card = maintenance_section(
                    ui,
                    egui::Id::new(("maintenance", "orphans")),
                    s.maint_orphans_title,
                    orphans_open,
                    orphans_expandable,
                    |ui| {
                        maintenance_card_header(
                            ui,
                            design::NavIcon::Package,
                            design::Tint::Orange,
                            s.maint_orphans_title,
                            s.maint_orphans_subtitle,
                            if orphans_expandable {
                                design::Status::Attention(&orphans_summary)
                            } else {
                                design::Status::Success(s.maint_none)
                            },
                            orphans_expandable,
                        );
                    },
                    |ui| self.orphans_body(ui, orphans, &mut operation),
                );
                if card.toggled {
                    self.toggle_maintenance_section("orphans");
                }
                let cache_open = self.maintenance_open.contains("cache");
                let card = maintenance_section(
                    ui,
                    egui::Id::new(("maintenance", "cache")),
                    s.maint_cache_title,
                    cache_open,
                    true,
                    |ui| {
                        maintenance_card_header(
                            ui,
                            design::NavIcon::Archive,
                            design::Tint::Blue,
                            s.maint_cache_title,
                            s.maint_cache_subtitle,
                            if cache_bytes > 0 {
                                design::Status::Text(&cache_summary)
                            } else {
                                design::Status::Success(s.maint_reclaim_clean)
                            },
                            true,
                        );
                    },
                    |ui| self.cache_body(ui, cache, &mut operation),
                );
                if card.toggled {
                    self.toggle_maintenance_section("cache");
                }
                let pacnew_open = self.maintenance_open.contains("pacnew");
                let pacnew_expandable = !pacnew.is_empty();
                let card = maintenance_section(
                    ui,
                    egui::Id::new(("maintenance", "pacnew")),
                    s.maint_pacnew_title,
                    pacnew_open,
                    pacnew_expandable,
                    |ui| {
                        maintenance_card_header(
                            ui,
                            design::NavIcon::Document,
                            design::Tint::Indigo,
                            s.maint_pacnew_title,
                            s.maint_pacnew_subtitle,
                            if pacnew_expandable {
                                design::Status::Attention(&pacnew_summary)
                            } else {
                                design::Status::Success(s.maint_none)
                            },
                            pacnew_expandable,
                        );
                    },
                    |ui| self.pacnew_body(ui, pacnew),
                );
                if card.toggled {
                    self.toggle_maintenance_section("pacnew");
                }
                let history_open = self.maintenance_open.contains("history");
                let history_expandable = !history.is_empty();
                let card = maintenance_section(
                    ui,
                    egui::Id::new(("maintenance", "history")),
                    s.maint_history_title,
                    history_open,
                    history_expandable,
                    |ui| {
                        maintenance_card_header(
                            ui,
                            design::NavIcon::Clock,
                            design::Tint::Gray,
                            s.maint_history_title,
                            s.maint_history_subtitle,
                            if history_expandable {
                                design::Status::Text(&history_summary)
                            } else {
                                design::Status::Success(s.maint_history_none)
                            },
                            history_expandable,
                        );
                    },
                    |ui| self.history_body(ui, history),
                );
                if card.toggled {
                    self.toggle_maintenance_section("history");
                }
                ui.add_space(28.0);
            });
        if let Some(operation) = operation {
            self.ask(operation);
        }
    }
    /// Alterna uma seção da manutenção e guarda a escolha na configuração.
    fn toggle_maintenance_section(&mut self, section: &'static str) {
        if !self.maintenance_open.remove(section) {
            self.maintenance_open.insert(section);
        }
        let mut ids: Vec<&'static str> = MAINTENANCE_SECTIONS
            .iter()
            .copied()
            .filter(|id| self.maintenance_open.contains(id))
            .collect();
        ids.sort_unstable();
        self.config.maintenance_open = ids.into_iter().map(str::to_owned).collect();
        self.save_config();
    }
    /// Linhas dos órfãos e o comando que o aplicativo executa para removê-los.
    fn orphans_body(
        &mut self,
        ui: &mut egui::Ui,
        orphans: &[maintenance::OrphanPackage],
        operation: &mut Option<Operation>,
    ) {
        let s = self.s();
        let lang = self.lang;
        let colors = design::palette(ui.ctx());
        for (index, orphan) in orphans.iter().enumerate() {
            section_row(ui, MAINTENANCE_ROW_HEIGHT, index > 0, |row| {
                let size = orphan.installed_size.clone();
                let size_width = row
                    .painter()
                    .layout_no_wrap(
                        size.clone(),
                        design::font(design::TextRole::Callout),
                        colors.secondary,
                    )
                    .size()
                    .x;
                let block_height = text_block_height(
                    row,
                    [
                        (
                            orphan.name.clone(),
                            egui::FontId::monospace(12.0),
                            colors.text,
                        ),
                        (
                            orphan.description.clone(),
                            design::font(design::TextRole::Caption),
                            colors.secondary,
                        ),
                    ],
                    1.0,
                );
                let text_width = (row.available_width() - size_width - 8.0).max(140.0);
                text_block_cell(row, text_width, block_height, |cell| {
                    cell.spacing_mut().item_spacing.y = 1.0;
                    cell.horizontal(|cell| {
                        cell.spacing_mut().item_spacing.x = 8.0;
                        cell.add(
                            egui::Label::new(
                                RichText::new(&orphan.name)
                                    .monospace()
                                    .size(12.0)
                                    .color(colors.text),
                            )
                            .truncate()
                            .selectable(false),
                        );
                        cell.add(
                            egui::Label::new(
                                RichText::new(&orphan.version)
                                    .monospace()
                                    .size(11.0)
                                    .color(colors.tertiary),
                            )
                            .truncate()
                            .selectable(false),
                        );
                    });
                    cell.add(
                        egui::Label::new(
                            RichText::new(&orphan.description)
                                .size(11.0)
                                .color(colors.secondary),
                        )
                        .truncate()
                        .selectable(false),
                    );
                });
                row.with_layout(egui::Layout::right_to_left(egui::Align::Center), |row| {
                    row.add(
                        egui::Label::new(RichText::new(size).size(12.0).color(colors.secondary))
                            .selectable(false),
                    );
                });
            });
        }
        let names: Vec<String> = orphans.iter().map(|orphan| orphan.name.clone()).collect();
        let can_remove =
            !names.is_empty() && self.allowed(&Operation::RemoveOrphans(names.clone()));
        let command = orphan_remove_command(&names, &self.config);
        let label = s.maint_orphans_remove_count.replace(
            "{count}",
            &lang.plural(names.len(), s.package_one, s.package_many),
        );
        section_row(ui, MAINTENANCE_ROW_HEIGHT + 4.0, true, |row| {
            row.with_layout(egui::Layout::right_to_left(egui::Align::Center), |row| {
                if design::Button::new(&label)
                    .kind(design::ButtonKind::Destructive)
                    .small()
                    .enabled(can_remove)
                    .show(row)
                    .clicked()
                {
                    *operation = Some(Operation::RemoveOrphans(names.clone()));
                }
                row.with_layout(egui::Layout::left_to_right(egui::Align::Center), |row| {
                    row.add(
                        egui::Label::new(
                            RichText::new(&command)
                                .monospace()
                                .size(11.0)
                                .color(colors.secondary),
                        )
                        .truncate()
                        .selectable(false),
                    );
                });
            });
        });
    }
    /// Totais do cache e as três limpezas possíveis, com as explicações.
    fn cache_body(
        &mut self,
        ui: &mut egui::Ui,
        cache: &maintenance::CacheStats,
        operation: &mut Option<Operation>,
    ) {
        let s = self.s();
        let lang = self.lang;
        let colors = design::palette(ui.ctx());
        for (index, (label, bytes, files)) in [
            (s.maint_cache_pacman, cache.pacman_bytes, cache.pacman_files),
            (s.maint_cache_aur, cache.aur_bytes, cache.aur_files),
        ]
        .into_iter()
        .enumerate()
        {
            section_row(ui, MAINTENANCE_ROW_HEIGHT, index > 0, |row| {
                let size = maintenance::format_bytes(bytes);
                let usage = s
                    .maint_cache_usage
                    .replace("{files}", &lang.plural(files, s.file_one, s.file_many));
                let size_width = row
                    .painter()
                    .layout_no_wrap(
                        size.clone(),
                        design::font(design::TextRole::Callout),
                        colors.secondary,
                    )
                    .size()
                    .x;
                let block_height = text_block_height(
                    row,
                    [
                        (
                            label.to_owned(),
                            design::font(design::TextRole::Body),
                            colors.text,
                        ),
                        (
                            usage.clone(),
                            design::font(design::TextRole::Caption),
                            colors.secondary,
                        ),
                    ],
                    1.0,
                );
                let text_width = (row.available_width() - size_width - 8.0).max(140.0);
                text_block_cell(row, text_width, block_height, |cell| {
                    cell.spacing_mut().item_spacing.y = 1.0;
                    cell.add(
                        egui::Label::new(RichText::new(label).size(13.0).color(colors.text))
                            .truncate()
                            .selectable(false),
                    );
                    cell.add(
                        egui::Label::new(RichText::new(&usage).size(11.0).color(colors.secondary))
                            .truncate()
                            .selectable(false),
                    );
                });
                row.with_layout(egui::Layout::right_to_left(egui::Align::Center), |row| {
                    row.add(
                        egui::Label::new(RichText::new(size).size(12.0).color(colors.secondary))
                            .selectable(false),
                    );
                });
            });
        }
        let paccache = self
            .capabilities
            .as_ref()
            .is_some_and(|capabilities| capabilities.paccache);
        let aur_helper = self
            .capabilities
            .as_ref()
            .is_some_and(Capabilities::has_aur_helper);
        let keep_recent = Operation::CleanCache(CacheTarget::PacmanKeepRecent);
        let unused = Operation::CleanCache(CacheTarget::PacmanUnused);
        let aur = Operation::CleanCache(CacheTarget::Aur);
        let old_enabled = cache.old_bytes > 0 && self.allowed(&keep_recent);
        let unused_enabled = cache.unused_bytes > 0 && self.allowed(&unused);
        let aur_enabled = cache.aur_reclaim_bytes > 0 && self.allowed(&aur);
        // O que cada limpeza libera, ou o aviso de que não há nada para ela.
        let freed = |bytes: u64| {
            if bytes == 0 {
                s.maint_reclaim_clean.to_owned()
            } else {
                maintenance::format_bytes(bytes)
            }
        };
        let old_description = if paccache {
            s.maint_cache_old_desc
        } else {
            s.maint_cache_old_missing
        };
        let aur_description = if aur_helper {
            s.maint_cache_aur_desc
        } else {
            s.maint_cache_aur_missing
        };
        if cache_action_row(
            ui,
            s.maint_cache_clean_old,
            old_description,
            &freed(cache.old_bytes),
            old_enabled,
            s.maint_clean,
        ) {
            *operation = Some(keep_recent.clone());
        }
        if cache_action_row(
            ui,
            s.maint_cache_clean_unused,
            s.maint_cache_unused_desc,
            &freed(cache.unused_bytes),
            unused_enabled,
            s.maint_clean,
        ) {
            *operation = Some(unused.clone());
        }
        if cache_action_row(
            ui,
            s.maint_cache_clean_aur,
            aur_description,
            &freed(cache.aur_reclaim_bytes),
            aur_enabled,
            s.maint_clean,
        ) {
            *operation = Some(aur.clone());
        }
    }
    /// Arquivos `.pacnew` com o caminho copiável e o comando de mesclagem.
    fn pacnew_body(&mut self, ui: &mut egui::Ui, files: &[maintenance::PacnewFile]) {
        let s = self.s();
        let colors = design::palette(ui.ctx());
        for (index, file) in files.iter().enumerate() {
            let (name, directory) = maintenance::split_path(&file.path);
            let path = file.path.clone();
            let kind = file.kind.clone();
            section_row(ui, MAINTENANCE_ROW_HEIGHT, index > 0, |row| {
                let block_height = text_block_height(
                    row,
                    [
                        (
                            name.to_owned(),
                            design::font(design::TextRole::Mono),
                            colors.text,
                        ),
                        (
                            directory.to_owned(),
                            egui::FontId::monospace(11.0),
                            colors.tertiary,
                        ),
                    ],
                    1.0,
                );
                let text_width = (row.available_width() - 116.0).max(160.0);
                text_block_cell(row, text_width, block_height, |cell| {
                    cell.spacing_mut().item_spacing.y = 1.0;
                    cell.add(
                        egui::Label::new(
                            RichText::new(name)
                                .font(design::font(design::TextRole::Mono))
                                .color(colors.text),
                        )
                        .truncate()
                        .selectable(false),
                    );
                    cell.add(
                        egui::Label::new(
                            RichText::new(directory)
                                .monospace()
                                .size(11.0)
                                .color(colors.tertiary),
                        )
                        .truncate()
                        .selectable(false),
                    );
                });
                row.with_layout(egui::Layout::right_to_left(egui::Align::Center), |row| {
                    if design::icon_button(row, design::NavIcon::Copy, s.maint_pacnew_copy_path)
                        .clicked()
                    {
                        row.ctx().copy_text(path.clone());
                    }
                    design::aligned_tag(row, &kind, design::Notice::Warning, 64.0);
                });
            });
        }
        section_row(ui, MAINTENANCE_ROW_HEIGHT, true, |row| {
            row.add(
                egui::Label::new(
                    RichText::new(s.maint_pacnew_hint)
                        .size(11.0)
                        .color(colors.secondary),
                )
                .truncate()
                .selectable(false),
            );
        });
        section_row(ui, MAINTENANCE_ROW_HEIGHT + 4.0, true, |row| {
            row.with_layout(egui::Layout::right_to_left(egui::Align::Center), |row| {
                design::copy_button(row, "pacdiff_copy", "sudo pacdiff", s.copy, s.copied);
                row.with_layout(egui::Layout::left_to_right(egui::Align::Center), |row| {
                    let galley = row.painter().layout_no_wrap(
                        "sudo pacdiff".to_owned(),
                        egui::FontId::monospace(11.0),
                        colors.text,
                    );
                    let (rect, _) = row.allocate_exact_size(
                        egui::vec2(galley.size().x + 16.0, 22.0),
                        egui::Sense::hover(),
                    );
                    row.painter().rect_filled(rect, 6.0, colors.code_bg);
                    row.painter()
                        .galley(rect.center() - galley.size() / 2.0, galley, colors.text);
                });
            });
        });
    }
    /// Histórico agrupado por dia, com filtro por ação e paginação incremental.
    fn history_body(&mut self, ui: &mut egui::Ui, history: &[maintenance::HistoryEntry]) {
        let s = self.s();
        let lang = self.lang;
        let colors = design::palette(ui.ctx());
        let today = i18n::today_utc();
        let labels = [
            s.maint_history_all,
            s.maint_filter_installed,
            s.maint_filter_upgraded,
            s.maint_filter_removed,
        ];
        section_row(ui, 36.0, false, |row| {
            design::segmented_control(row, "maintenance_filter", &labels, &mut self.history_filter);
        });
        let filter = self.query.trim().to_lowercase();
        let mut entries: Vec<&maintenance::HistoryEntry> = history
            .iter()
            .filter(|entry| {
                let segment = match self.history_filter {
                    1 => entry.action == maintenance::HistoryAction::Installed,
                    2 => entry.action == maintenance::HistoryAction::Upgraded,
                    3 => entry.action == maintenance::HistoryAction::Removed,
                    _ => true,
                };
                segment
                    && (filter.is_empty()
                        || format!("{} {} {}", entry.date, entry.package, entry.details)
                            .to_lowercase()
                            .contains(&filter))
            })
            .collect();
        if entries.is_empty() {
            section_row(ui, MAINTENANCE_ROW_HEIGHT, true, |row| {
                row.add(
                    egui::Label::new(
                        RichText::new(s.maint_history_no_match)
                            .size(12.0)
                            .color(colors.secondary),
                    )
                    .truncate()
                    .selectable(false),
                );
            });
            return;
        }
        let more = entries.len() > self.history_limit;
        entries.truncate(self.history_limit.max(1));
        let mut current = String::new();
        let mut after_day = true;
        for entry in entries {
            let day = i18n::parse_iso_date(&entry.date)
                .map(|date| lang.relative_day(date, today))
                .unwrap_or_else(|| entry.date.clone());
            let new_day = day != current;
            if new_day {
                current = day.clone();
                after_day = true;
                section_row(ui, 28.0, false, |row| {
                    row.add(
                        egui::Label::new(
                            RichText::new(&day)
                                .font(design::semibold_font(11.0))
                                .color(colors.secondary),
                        )
                        .selectable(false),
                    );
                    let rect = row.max_rect();
                    row.painter().hline(
                        rect.x_range(),
                        rect.bottom() - 1.0,
                        egui::Stroke::new(1.0, colors.separator),
                    );
                });
            }
            history_row(ui, entry, &colors, !after_day);
            after_day = false;
        }
        if more {
            section_row(ui, 40.0, true, |row| {
                let width = row.available_width();
                row.allocate_ui_with_layout(
                    egui::vec2(width, 24.0),
                    egui::Layout::top_down(egui::Align::Center),
                    |row| {
                        if design::Button::new(s.maint_history_more)
                            .small()
                            .show(row)
                            .clicked()
                        {
                            self.history_limit += 30;
                        }
                    },
                );
            });
        }
    }
    /// Confirmação de uma operação: folha de 440 px com o ícone, o comando
    /// que o terminal vai executar e as ações da direita. Enter confirma e
    /// Esc cancela.
    fn confirmation_modal(&mut self, ctx: &egui::Context) {
        let Some(operation) = self.confirm.clone() else {
            return;
        };
        let s = self.s();
        let colors = design::palette(ctx);
        let dark = ctx.theme() == egui::Theme::Dark;
        let text = confirmation(&operation, s);
        let commands = backend::operation_command_lines(&operation, &self.config);
        let destructive = has_removal(&operation);
        let upgrading = matches!(operation, Operation::Upgrade);
        let allowed = self.allowed(&operation);
        let mut proceed = false;
        let mut cancel = false;
        let mut read_news: Option<String> = None;
        let modal = egui::Modal::new(egui::Id::new("confirm_operation"))
            .area(sheet_area("confirm_operation"))
            .backdrop_color(Color32::from_black_alpha(if dark { 150 } else { 80 }))
            .frame(design::sheet_frame(ctx))
            .show(ctx, |ui| {
                // 392 px de conteúdo mais as duas margens de 24 px.
                ui.set_width(392.0);
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 14.0;
                    modal_tile(ui, &operation);
                    ui.vertical(|ui| {
                        ui.set_width(ui.available_width());
                        ui.spacing_mut().item_spacing.y = 4.0;
                        ui.add(
                            egui::Label::new(design::text(
                                design::TextRole::Title3,
                                text.title.clone(),
                            ))
                            .wrap(),
                        );
                        ui.add(
                            egui::Label::new(
                                RichText::new(text.body).size(13.0).color(colors.secondary),
                            )
                            .wrap(),
                        );
                        if let Some(note) = text.note {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(note)
                                        .size(design::TextRole::Caption.size())
                                        .color(colors.secondary),
                                )
                                .wrap(),
                            );
                        }
                    });
                });
                // Um plano de várias etapas mostra cada comando na sua linha, na
                // ordem em que o terminal os executa.
                if !commands.is_empty() {
                    ui.add_space(16.0);
                    for (index, command) in commands.iter().enumerate() {
                        if index > 0 {
                            ui.add_space(6.0);
                        }
                        design::command_row(
                            ui,
                            ("confirm_command", index),
                            command,
                            s.copy,
                            s.copied,
                        );
                    }
                }
                if upgrading && let Some(newest) = self.unread_news().first().cloned() {
                    ui.add_space(12.0);
                    egui::Frame::new()
                        .fill(colors.orange_soft)
                        .corner_radius(10)
                        .inner_margin(egui::Margin::symmetric(12, 10))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal_top(|ui| {
                                ui.spacing_mut().item_spacing.x = 10.0;
                                let (rect, _) = ui.allocate_exact_size(
                                    egui::vec2(16.0, 17.0),
                                    egui::Sense::hover(),
                                );
                                design::symbol(
                                    ui.painter(),
                                    egui::Rect::from_min_size(
                                        egui::pos2(rect.left(), rect.top() + 1.0),
                                        egui::vec2(16.0, 16.0),
                                    ),
                                    design::NavIcon::Warning,
                                    colors.orange,
                                );
                                ui.vertical(|ui| {
                                    ui.set_width(ui.available_width());
                                    ui.spacing_mut().item_spacing.y = 2.0;
                                    ui.add(egui::Label::new(design::headline(
                                        s.confirm_news_headline,
                                        13.0,
                                    )));
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(&newest.title)
                                                .size(design::TextRole::Callout.size())
                                                .color(colors.secondary),
                                        )
                                        .wrap(),
                                    );
                                    ui.add_space(4.0);
                                    if design::in_app_link_button(ui, s.confirm_news_read).clicked()
                                    {
                                        read_news = Some(newest.link.clone());
                                    }
                                });
                            });
                        });
                }
                if destructive {
                    ui.add_space(8.0);
                    design::checkbox_row(
                        ui,
                        &mut self.remove_recursive,
                        s.confirm_remove_recursive,
                    );
                }
                if self.demo {
                    ui.add_space(10.0);
                    ui.add(
                        egui::Label::new(
                            RichText::new(s.demo_no_command_notice)
                                .size(design::TextRole::Caption.size())
                                .color(colors.tertiary),
                        )
                        .wrap(),
                    );
                }
                ui.add_space(20.0);
                ui.allocate_ui_with_layout(
                    egui::vec2(ui.available_width(), 28.0),
                    egui::Layout::right_to_left(egui::Align::Center),
                    |ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        proceed = design::Button::new(text.action)
                            .kind(tone_button(text.tone))
                            .enabled(allowed)
                            .min_width(80.0)
                            .show(ui)
                            .clicked();
                        cancel = design::Button::new(s.cancel)
                            .kind(design::ButtonKind::Neutral)
                            .min_width(80.0)
                            .show(ui)
                            .clicked();
                    },
                );
            });
        // Enter confirma a ação da folha e Esc a descarta.
        let enter = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
        let escape = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        if enter && allowed && self.confirm.is_some() {
            proceed = true;
        }
        if let Some(link) = read_news {
            self.confirm = None;
            self.open_news(&link);
        } else if proceed {
            self.confirm = None;
            self.execute(with_recursion(operation, self.remove_recursive));
        } else if cancel || escape || modal.should_close() {
            self.confirm = None;
        }
    }

    fn queue_modal(&mut self, ctx: &egui::Context) {
        let s = self.s();
        let colors = design::palette(ctx);
        let dark = ctx.theme() == egui::Theme::Dark;
        let empty = self.queue_install.is_empty() && self.queue_remove.is_empty();
        let allowed = !empty && self.allowed(&self.queue_operation());
        let mut run = false;
        let mut clear = false;
        let mut close = false;
        let modal = egui::Modal::new(egui::Id::new("queue_review"))
            .area(sheet_area("queue_review"))
            .backdrop_color(Color32::from_black_alpha(if dark { 150 } else { 80 }))
            .frame(design::sheet_frame(ctx))
            .show(ctx, |ui| {
                ui.set_width(392.0);
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 14.0;
                    design::icon_tile(ui, design::NavIcon::Queue, design::Tint::Blue, 44.0);
                    ui.vertical(|ui| {
                        ui.set_width(ui.available_width());
                        ui.spacing_mut().item_spacing.y = 4.0;
                        ui.add(
                            egui::Label::new(design::text(
                                design::TextRole::Title3,
                                s.queue_modal_title,
                            ))
                            .wrap(),
                        );
                        ui.add(
                            egui::Label::new(
                                RichText::new(s.queue_modal_body)
                                    .size(13.0)
                                    .color(colors.secondary),
                            )
                            .wrap(),
                        );
                    });
                });
                ui.add_space(16.0);
                if empty {
                    ui.add(
                        egui::Label::new(
                            RichText::new(s.queue_empty)
                                .size(13.0)
                                .color(colors.secondary),
                        )
                        .wrap(),
                    );
                } else {
                    egui::ScrollArea::vertical()
                        .id_salt("queue_list")
                        .max_height(300.0)
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 0.0;
                            queue_section(ui, s.queue_to_install, &mut self.queue_install, s);
                            queue_section(ui, s.queue_to_remove, &mut self.queue_remove, s);
                        });
                }
                if !self.queue_remove.is_empty() {
                    ui.add_space(8.0);
                    design::checkbox_row(
                        ui,
                        &mut self.remove_recursive,
                        s.confirm_remove_recursive,
                    );
                }
                if self.demo {
                    ui.add_space(10.0);
                    ui.add(
                        egui::Label::new(
                            RichText::new(s.demo_no_command_notice)
                                .size(design::TextRole::Caption.size())
                                .color(colors.tertiary),
                        )
                        .wrap(),
                    );
                }
                ui.add_space(20.0);
                ui.allocate_ui_with_layout(
                    egui::vec2(ui.available_width(), 28.0),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        if !empty {
                            clear = design::Button::new(s.queue_clear)
                                .kind(design::ButtonKind::Neutral)
                                .show(ui)
                                .clicked();
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;
                            run = design::Button::new(s.queue_run)
                                .kind(design::ButtonKind::Primary)
                                .enabled(allowed)
                                .min_width(80.0)
                                .show(ui)
                                .clicked();
                            close = design::Button::new(s.cancel)
                                .kind(design::ButtonKind::Neutral)
                                .min_width(80.0)
                                .show(ui)
                                .clicked();
                        });
                    },
                );
            });
        if run {
            let operation = self.queue_operation();
            self.queue_review = false;
            self.execute(operation);
        } else if clear {
            self.queue_install.clear();
            self.queue_remove.clear();
            self.queue_review = false;
        } else if close || modal.should_close() {
            self.queue_review = false;
        }
    }
}

/// Área da folha modal: centralizada na horizontal e 120 px do topo, como no
/// protótipo. O fundo escurecido cobre a janela inteira, incluindo a barra
/// lateral.
fn sheet_area(id: &str) -> egui::Area {
    egui::Modal::default_area(egui::Id::new(id))
        .anchor(egui::Align2::CENTER_TOP, egui::vec2(0.0, 120.0))
}

/// Glifo de 14 px que abre o aviso de status, na cor do estado.
fn toast_glyph(ui: &mut egui::Ui, kind: ToastKind, colors: design::Palette) {
    let (rect, _) = ui.allocate_exact_size(egui::Vec2::splat(14.0), egui::Sense::hover());
    match kind {
        ToastKind::Done => {
            design::symbol(ui.painter(), rect, design::NavIcon::Check, colors.success)
        }
        ToastKind::Failed => {
            design::symbol(ui.painter(), rect, design::NavIcon::Warning, colors.error)
        }
        // Aviso neutro: um "i" fino em círculo, no tom terciário.
        _ => {
            let center = rect.center();
            let stroke = egui::Stroke::new(1.4, colors.tertiary);
            ui.painter().circle_stroke(center, 6.0, stroke);
            ui.painter().line_segment(
                [
                    center + egui::vec2(0.0, -2.0),
                    center + egui::vec2(0.0, 2.4),
                ],
                stroke,
            );
            ui.painter()
                .circle_filled(center + egui::vec2(0.0, -4.0), 0.7, colors.tertiary);
        }
    }
}

/// Bloco de 44 px do topo de uma confirmação: o ícone do aplicativo ou o
/// bloco do glifo da operação.
fn modal_tile(ui: &mut egui::Ui, operation: &Operation) {
    match operation {
        Operation::Install(package)
        | Operation::Update(package)
        | Operation::Remove(package)
        | Operation::RemoveRecursive(package) => {
            design::app_icon_static(ui, package, 44.0);
        }
        Operation::Upgrade => {
            design::icon_tile(ui, design::NavIcon::Updates, design::Tint::Blue, 44.0);
        }
        Operation::Batch { .. } => {
            design::icon_tile(ui, design::NavIcon::Queue, design::Tint::Blue, 44.0);
        }
        Operation::UpdateAur(packages) => match packages.first() {
            Some(package) => {
                design::app_icon_static(ui, package, 44.0);
            }
            None => {
                design::icon_tile(ui, design::NavIcon::Updates, design::Tint::Blue, 44.0);
            }
        },
        Operation::RemoveOrphans(_) => {
            design::icon_tile(ui, design::NavIcon::Trash, design::Tint::Red, 44.0);
        }
        Operation::CleanCache(_) => {
            design::icon_tile(ui, design::NavIcon::Archive, design::Tint::Blue, 44.0);
        }
    }
}

/// Tipo de botão da ação principal da confirmação.
fn tone_button(tone: design::Tone) -> design::ButtonKind {
    match tone {
        design::Tone::Primary => design::ButtonKind::Primary,
        design::Tone::Danger => design::ButtonKind::Destructive,
        design::Tone::Secondary => design::ButtonKind::Secondary,
    }
}
impl eframe::App for Store {
    fn ui(&mut self, root: &mut egui::Ui, _frame: &mut eframe::Frame) {
        design::track_focus_visibility(root.ctx());
        let context = root.ctx().clone();
        let ctx = &context;
        self.ctx = context.clone();
        self.receive();
        self.dispatch_due_search(Instant::now());
        if self.tab == Tab::Maintenance && self.maintenance.is_none() && !self.maintenance_loading {
            self.load_maintenance();
        }
        if self.running
            || self.searching
            || self.installed_loading
            || self.updates_loading
            || self.catalog_loading
            || self.news_loading
            || self.maintenance_loading
            || self.details_loading
            || !self.screenshots_pending.is_empty()
        {
            ctx.request_repaint_after(Duration::from_millis(300));
        }
        let search_id = egui::Id::new("sidebar_search");
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::F)) {
            ctx.memory_mut(|m| m.request_focus(search_id));
        }
        // Ctrl+1..6 escolhe a página, Ctrl+R recarrega a atual e Ctrl+, abre
        // os ajustes; os mesmos atalhos aparecem nas dicas das ações.
        for (index, key) in [
            egui::Key::Num1,
            egui::Key::Num2,
            egui::Key::Num3,
            egui::Key::Num4,
            egui::Key::Num5,
            egui::Key::Num6,
        ]
        .into_iter()
        .enumerate()
        {
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, key)) {
                let tab = [
                    Tab::Explore,
                    Tab::Categories,
                    Tab::Installed,
                    Tab::Updates,
                    Tab::News,
                    Tab::Maintenance,
                ][index];
                let changed = self.tab != tab;
                self.tab = tab;
                self.selected = None;
                if tab != Tab::Explore {
                    self.search_due = None;
                }
                if changed && tab == Tab::Explore && !self.query.trim().is_empty() {
                    self.search();
                }
            }
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::R)) {
            self.reload_current();
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::Comma)) {
            self.settings_open = true;
        }
        if self.selected.is_some()
            && self.confirm.is_none()
            && !ctx.memory(|m| m.focused().is_some())
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
        {
            self.close_package();
        }
        let full = root.max_rect();
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(design::palette(ctx).background))
            .show(root, |ui| {
                self.sidebar(ui, full);
                let content = egui::Rect::from_min_max(
                    egui::pos2(full.left() + 264.0, full.top() + 28.0),
                    egui::pos2(full.right() - 32.0, full.bottom() - 32.0),
                );
                let mut child = ui.new_child(
                    egui::UiBuilder::new()
                        .id_salt("content")
                        .max_rect(content)
                        .layout(egui::Layout::top_down(egui::Align::Min)),
                );
                self.content(&mut child);
            });
        // O aviso de status flutua sobre o rodapé da coluna de conteúdo, sem
        // ocupar espaço no layout; fica abaixo das folhas modais.
        self.status_toast(ctx, full);
        self.confirmation_modal(ctx);
        if self.queue_review {
            self.queue_modal(ctx);
        }
    }
}

impl Store {
    /// Aviso de status: um cartão fino, centralizado sobre a coluna de
    /// conteúdo e 24 px acima da borda inferior da janela. Fica numa área de
    /// sobreposição, então não ocupa espaço nem empurra o conteúdo.
    fn status_toast(&mut self, ctx: &egui::Context, full: egui::Rect) {
        let now = ctx.input(|input| input.time);
        // O relógio da animação e do fechamento automático começa no primeiro
        // quadro em que o aviso aparece.
        let Some((kind, shown_at)) = self
            .status
            .as_mut()
            .map(|toast| (toast.kind, *toast.shown_at.get_or_insert(now)))
        else {
            return;
        };
        if kind.auto_dismiss() {
            let left = shown_at + TOAST_LIFETIME - now;
            if left <= 0.0 {
                self.status = None;
                return;
            }
            ctx.request_repaint_after(Duration::from_secs_f64(left));
        }
        let Some(text) = self.status.as_ref().map(|toast| toast.text.as_str()) else {
            return;
        };
        let colors = design::palette(ctx);
        let s = self.s();
        let appear = ctx.animate_bool_with_time(
            egui::Id::new(("status_toast", shown_at.to_bits())),
            true,
            TOAST_APPEAR,
        );
        // Centro da coluna de conteúdo: 264 px do topo da janela à esquerda e
        // 32 px de recuo à direita, como no painel central.
        let pivot = egui::pos2(
            (full.left() + 264.0 + full.right() - 32.0) * 0.5,
            full.bottom() - TOAST_MARGIN + (1.0 - appear) * 8.0,
        );
        let mut closed = false;
        egui::Area::new(egui::Id::new("status_toast"))
            .order(egui::Order::Foreground)
            .pivot(egui::Align2::CENTER_BOTTOM)
            .fixed_pos(pivot)
            .show(ctx, |ui| {
                ui.set_max_width(TOAST_MAX_WIDTH);
                ui.multiply_opacity(appear);
                egui::Frame::new()
                    .fill(colors.sheet)
                    .stroke(egui::Stroke::new(1.0, colors.separator))
                    .corner_radius(12)
                    // O botão de fechar tem 24 px com o glifo de 12 no meio; o
                    // recuo direito menor deixa o glifo a 14 px da borda, como o
                    // ícone à esquerda.
                    .inner_margin(egui::Margin {
                        left: 14,
                        right: if kind == ToastKind::Running { 14 } else { 8 },
                        top: 8,
                        bottom: 8,
                    })
                    .shadow(ui.visuals().popup_shadow)
                    .multiply_with_opacity(appear)
                    .show(ui, |ui| {
                        // Linha de altura fixa: ícone, texto e botão centrados
                        // no mesmo eixo, e não na altura padrão da linha.
                        ui.allocate_ui_with_layout(
                            egui::vec2(TOAST_MAX_WIDTH, 24.0),
                            egui::Layout::left_to_right(egui::Align::Center),
                            |ui| {
                                ui.set_min_height(24.0);
                                ui.spacing_mut().item_spacing.x = 8.0;
                                if kind == ToastKind::Running {
                                    ui.add(egui::Spinner::new().size(14.0).color(colors.secondary));
                                } else {
                                    toast_glyph(ui, kind, colors);
                                }
                                ui.add(
                                    egui::Label::new(
                                        design::text(design::TextRole::Body, text)
                                            .color(colors.text),
                                    )
                                    .truncate()
                                    .selectable(false),
                                );
                                if kind != ToastKind::Running
                                    && design::small_icon_button(
                                        ui,
                                        design::NavIcon::Close,
                                        s.dismiss,
                                    )
                                    .clicked()
                                {
                                    closed = true;
                                }
                            },
                        );
                    });
            });
        if closed {
            self.status = None;
        }
    }

    /// Barra lateral flutuante: painel arredondado de 216 px com 8 px de recuo.
    fn sidebar(&mut self, ui: &mut egui::Ui, full: egui::Rect) {
        let colors = design::palette(ui.ctx());
        let rect = egui::Rect::from_min_max(
            egui::pos2(full.left() + 8.0, full.top() + 8.0),
            egui::pos2(full.left() + 224.0, full.bottom() - 8.0),
        );
        let shadow = Color32::from_black_alpha(if ui.visuals().dark_mode { 60 } else { 10 });
        ui.painter()
            .rect_filled(rect.translate(egui::vec2(0.0, 1.0)), 14.0, shadow);
        ui.painter().rect_filled(rect, 14.0, colors.sidebar);
        ui.painter().rect_stroke(
            rect,
            14.0,
            egui::Stroke::new(1.0, colors.sidebar_stroke),
            egui::StrokeKind::Inside,
        );
        let inner = egui::Rect::from_min_max(
            egui::pos2(rect.left() + 10.0, rect.top() + 16.0),
            egui::pos2(rect.right() - 10.0, rect.bottom() - 10.0),
        );
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .id_salt("sidebar")
                .max_rect(inner)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        child.spacing_mut().item_spacing = egui::Vec2::ZERO;
        self.sidebar_content(&mut child);
    }

    /// Conteúdo da barra lateral: marca, busca, seções e rodapé.
    fn sidebar_content(&mut self, ui: &mut egui::Ui) {
        let s = self.s();
        let ctx = ui.ctx().clone();
        let colors = design::palette(&ctx);
        let width = ui.available_width();
        // Marca
        let (brand, _) = ui.allocate_exact_size(egui::vec2(width, 24.0), egui::Sense::hover());
        let mut brand_ui = ui.new_child(
            egui::UiBuilder::new()
                .id_salt("brand")
                .max_rect(egui::Rect::from_min_max(
                    egui::pos2(brand.left() + 6.0, brand.top()),
                    egui::pos2(brand.right() - 6.0, brand.bottom()),
                ))
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        brand_ui.spacing_mut().item_spacing.x = 8.0;
        design::pacman_logo(&mut brand_ui, 18.0);
        brand_ui.add(
            egui::Label::new(design::text(design::TextRole::Title3, "PacManager"))
                .selectable(false),
        );
        // Busca
        ui.add_space(14.0);
        let search_id = egui::Id::new("sidebar_search");
        let focused = ui.memory(|m| m.has_focus(search_id));
        let has_text = !self.query.trim().is_empty();
        let (field, field_response) =
            ui.allocate_exact_size(egui::vec2(width, 28.0), egui::Sense::click());
        ui.painter().rect_filled(field, 8.0, colors.field);
        if focused {
            ui.painter().rect_stroke(
                field,
                8.0,
                egui::Stroke::new(1.5, colors.accent.gamma_multiply(0.9)),
                egui::StrokeKind::Inside,
            );
        }
        if field_response.clicked() {
            ui.memory_mut(|m| m.request_focus(search_id));
        }
        let mut row = ui.new_child(
            egui::UiBuilder::new()
                .id_salt("sidebar_search_row")
                .max_rect(egui::Rect::from_min_max(
                    egui::pos2(field.left() + 8.0, field.top()),
                    egui::pos2(field.right() - 6.0, field.bottom()),
                ))
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        row.spacing_mut().item_spacing.x = 6.0;
        row.scope(|ui| {
            ui.visuals_mut().override_text_color = Some(colors.secondary);
            design::line_icon(ui, design::NavIcon::Search, 14.0);
        });
        let hint = match self.tab {
            Tab::Installed => s.search_filter_installed,
            Tab::Updates => s.search_filter_updates,
            Tab::News => s.search_filter_news,
            Tab::Maintenance => s.search_filter_maintenance,
            _ => s.search_packages,
        };
        let keycap_font = design::font(design::TextRole::Caption);
        let keycap_width = row
            .painter()
            .layout_no_wrap("Ctrl F".into(), keycap_font.clone(), colors.tertiary)
            .size()
            .x
            + 10.0;
        let trail = if focused || has_text {
            24.0
        } else {
            keycap_width
        };
        let text_width = (row.available_width() - trail - 6.0).max(24.0);
        let response = row.add(
            egui::TextEdit::singleline(&mut self.query)
                .id(search_id)
                .font(design::font(design::TextRole::Body))
                .frame(egui::Frame::NONE)
                .margin(egui::Margin::ZERO)
                .hint_text(hint)
                .desired_width(text_width),
        );
        if response.changed() && self.tab == Tab::Categories && !self.query.trim().is_empty() {
            self.tab = Tab::Explore;
        }
        if response.changed() && self.tab == Tab::Explore {
            self.schedule_search(&ctx, Instant::now());
        }
        if response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            self.selected = None;
            if self.tab == Tab::Explore {
                self.search();
            }
        }
        let mut filters = None;
        if focused || has_text {
            filters = Some(design::filter_button_labeled(&mut row, self.aur, s.filters));
        } else {
            let keycap = egui::Rect::from_min_size(
                egui::pos2(field.right() - 6.0 - keycap_width, field.center().y - 8.0),
                egui::vec2(keycap_width, 16.0),
            );
            ui.painter().rect_stroke(
                keycap,
                4.0,
                egui::Stroke::new(1.0, colors.separator),
                egui::StrokeKind::Inside,
            );
            ui.painter().text(
                keycap.center(),
                egui::Align2::CENTER_CENTER,
                "Ctrl F",
                keycap_font,
                colors.tertiary,
            );
        }
        if let Some(filters) = filters {
            egui::Popup::menu(&filters)
                .anchor(field)
                .align(egui::RectAlign::BOTTOM_START)
                .gap(6.0)
                .show(|ui| {
                    ui.set_width(field.width() - 12.0);
                    ui.label(
                        RichText::new(s.search_also_in)
                            .size(11.0)
                            .color(design::palette(ui.ctx()).secondary),
                    );
                    let enabled = self
                        .capabilities
                        .as_ref()
                        .is_some_and(|c| c.has_aur_helper());
                    let mut aur = self.aur;
                    let changed = ui
                        .add_enabled_ui(enabled, |ui| {
                            design::switch_row(
                                ui,
                                &mut aur,
                                s.aur_label,
                                if enabled {
                                    s.aur_community_desc
                                } else {
                                    s.aur_install_helper_hint
                                },
                            )
                            .changed()
                        })
                        .inner;
                    if changed {
                        self.aur = aur;
                        if self.tab == Tab::Explore {
                            self.search();
                        }
                    }
                });
        }
        // Navegação
        let unread_news = self.unread_news().len();
        let discover = [
            (Tab::Explore, s.nav_explore, design::NavIcon::Discover),
            (
                Tab::Categories,
                s.nav_categories,
                design::NavIcon::Categories,
            ),
        ];
        let system = [
            (Tab::Installed, s.nav_installed, design::NavIcon::Installed),
            (Tab::Updates, s.nav_updates, design::NavIcon::Updates),
            (Tab::News, s.nav_news, design::NavIcon::News),
            (
                Tab::Maintenance,
                s.nav_maintenance,
                design::NavIcon::Maintenance,
            ),
        ];
        let mut index = 1;
        for (header, items) in [
            (s.nav_section_discover, &discover[..]),
            (s.nav_section_system, &system[..]),
        ] {
            ui.add_space(16.0);
            let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 20.0), egui::Sense::hover());
            ui.painter().text(
                egui::pos2(rect.left() + 8.0, rect.center().y),
                egui::Align2::LEFT_CENTER,
                header,
                design::semibold_font(design::TextRole::Caption.size()),
                colors.tertiary,
            );
            for (tab, label, icon) in items {
                let count = match tab {
                    Tab::Updates => self.updates.len(),
                    Tab::News => unread_news,
                    _ => 0,
                };
                self.nav_row(ui, *tab, label, *icon, index, count);
                index += 1;
            }
        }
        // Rodapé
        let has_queue = self.queue_len() > 0;
        let footer_height = if has_queue { 56.0 } else { 28.0 };
        let footer = egui::Rect::from_min_size(
            egui::pos2(ui.max_rect().left(), ui.max_rect().bottom() - footer_height),
            egui::vec2(width, footer_height),
        );
        let mut footer_ui = ui.new_child(
            egui::UiBuilder::new()
                .id_salt("sidebar_footer")
                .max_rect(footer)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        footer_ui.spacing_mut().item_spacing.y = 0.0;
        if has_queue {
            let queue =
                design::sidebar_button(&mut footer_ui, design::NavIcon::Queue, s.queue_label)
                    .on_hover_text(s.queue_review);
            let count = self.queue_len().to_string();
            footer_ui.painter().text(
                egui::pos2(footer_ui.max_rect().right() - 8.0, queue.rect.center().y),
                egui::Align2::RIGHT_CENTER,
                count,
                design::semibold_font(design::TextRole::Callout.size()),
                colors.secondary,
            );
            if queue.clicked() {
                self.queue_review = true;
            }
        }
        let preferences =
            design::sidebar_button(&mut footer_ui, design::NavIcon::Gear, s.nav_settings)
                .on_hover_text(s.nav_settings_tooltip);
        if std::mem::take(&mut self.settings_open) {
            egui::Popup::open_id(&ctx, egui::Popup::default_response_id(&preferences));
        }
        self.preferences_menu(&preferences);
    }

    /// Linha de navegação de 28 px, com ícone accent, rótulo e contagem simples.
    fn nav_row(
        &mut self,
        ui: &mut egui::Ui,
        tab: Tab,
        label: &str,
        icon: design::NavIcon,
        index: usize,
        count: usize,
    ) -> egui::Response {
        let colors = design::palette(ui.ctx());
        let (rect, response) =
            ui.allocate_exact_size(egui::vec2(ui.available_width(), 28.0), egui::Sense::click());
        let selected = self.tab == tab;
        let hover = ui.ctx().animate_bool_with_time(
            response.id.with("nav_hover"),
            response.hovered(),
            0.12,
        );
        let fill = if selected {
            colors.selection
        } else {
            Color32::TRANSPARENT.lerp_to_gamma(colors.control_hover, hover)
        };
        ui.painter().rect_filled(rect, 8.0, fill);
        design::focus_ring(ui, &response, rect, 8);
        design::line_icon_in(
            ui.painter(),
            egui::Rect::from_center_size(
                rect.left_center() + egui::vec2(16.0, 0.0),
                egui::Vec2::splat(16.0),
            ),
            icon,
            colors.accent,
        );
        ui.painter().text(
            rect.left_center() + egui::vec2(32.0, 0.0),
            egui::Align2::LEFT_CENTER,
            label,
            if selected {
                design::semibold_font(design::TextRole::Body.size())
            } else {
                design::font(design::TextRole::Body)
            },
            colors.text,
        );
        if count > 0 {
            ui.painter().text(
                rect.right_center() - egui::vec2(8.0, 0.0),
                egui::Align2::RIGHT_CENTER,
                count.to_string(),
                design::semibold_font(design::TextRole::Callout.size()),
                colors.secondary,
            );
        }
        response.widget_info(|| {
            egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, selected, label)
        });
        if response.clicked() {
            let changed = self.tab != tab;
            self.tab = tab;
            self.selected = None;
            if tab != Tab::Explore {
                self.search_due = None;
            }
            if changed && tab == Tab::Explore && !self.query.trim().is_empty() {
                self.search();
            }
        }
        response
            .on_hover_text(format!("{label}  Ctrl+{index}"))
            .on_hover_cursor(egui::CursorIcon::PointingHand)
    }

    /// Coluna de conteúdo: tudo o que aparece à direita da barra lateral.
    fn content(&mut self, ui: &mut egui::Ui) {
        let s = self.s();
        if let Some(package) = self.selected.clone() {
            self.package_page(ui, &package);
            return;
        }
        if self.tab == Tab::Maintenance {
            self.maintenance_page(ui);
            return;
        }
        if self.tab == Tab::News {
            self.news_page(ui);
            return;
        }
        if self.tab == Tab::Installed {
            self.installed_page(ui);
            return;
        }
        if self.tab == Tab::Updates {
            self.updates_page(ui);
            return;
        }
        let browsing = self.tab == Tab::Explore && self.query.trim().is_empty();
        let loading = match self.tab {
            Tab::Explore => self.searching || self.search_due.is_some(),
            Tab::Installed => self.installed_loading,
            Tab::Updates => self.updates_loading,
            Tab::News => self.news_loading,
            Tab::Categories => self.catalog_loading,
            Tab::Maintenance => self.maintenance_loading,
        };
        let query = self.query.to_lowercase();
        let groups = if matches!(self.tab, Tab::Categories) || browsing {
            Vec::new()
        } else {
            let source = match self.tab {
                Tab::Explore => &self.results,
                Tab::Installed => &self.installed,
                _ => &self.updates,
            };
            let indices: Vec<usize> = source
                .iter()
                .enumerate()
                .filter(|(_, p)| {
                    (self.tab != Tab::Installed || self.all || p.is_app)
                        && (self.tab == Tab::Explore
                            || query.is_empty()
                            || format!("{} {} {}", p.name, p.display_name, p.description)
                                .to_lowercase()
                                .contains(&query))
                })
                .map(|(i, _)| i)
                .collect();
            package_groups(source, &indices)
        };
        let category_title = match self.collection.as_deref() {
            Some(id) => self.lang.category_title(id),
            None => s.all_applications,
        };
        let filtered = !query.is_empty();
        let title = match self.tab {
            Tab::Explore if browsing => s.title_explore,
            Tab::Explore => s.title_search_results,
            Tab::Installed => s.title_installed,
            Tab::Updates => s.title_updates,
            Tab::News => s.title_news,
            Tab::Categories => s.title_categories,
            Tab::Maintenance => s.title_maintenance,
        };
        let n = groups.len();
        let subtitle = match self.tab {
            Tab::Explore if browsing => s.subtitle_explore.to_owned(),
            Tab::Explore if loading => {
                format!("{} “{}”", s.searching, self.query.trim())
            }
            Tab::Explore => format!(
                "{} · “{}”",
                plural(n, s.result_one, s.result_many),
                self.query.trim()
            ),
            _ if loading => s.loading.to_owned(),
            Tab::Installed if self.all => plural(n, s.package_one, s.package_many),
            Tab::Installed => plural(n, s.app_one, s.app_many),
            Tab::Updates if n == 0 && !filtered => s.up_to_date.to_owned(),
            Tab::Updates if n == 1 => s.one_update_available.to_owned(),
            Tab::Updates => format!("{n} {}", s.updates_available_suffix),
            Tab::Maintenance => s.subtitle_maintenance.to_owned(),
            Tab::News => s.subtitle_news.to_owned(),
            Tab::Categories => format!(
                "{} · {}",
                category_title,
                plural(
                    category_indices(&self.catalog, self.collection.as_deref()).len(),
                    s.app_one,
                    s.app_many
                )
            ),
        };
        let tab = self.tab;
        page_header(ui, title, &subtitle, |ui| match tab {
            Tab::Updates => {
                let upgrade = Operation::Upgrade;
                if design::pill_tone(
                    ui,
                    s.update_all,
                    self.allowed(&upgrade) && !self.updates_loading && !self.updates.is_empty(),
                    design::Tone::Primary,
                    110.0,
                )
                .clicked()
                {
                    self.ask(upgrade);
                }
                let refresh = design::pill_tone(
                    ui,
                    s.check_updates,
                    !self.running && !self.updates_loading,
                    design::Tone::Secondary,
                    0.0,
                );
                if refresh.on_hover_text(s.check_updates_tooltip).clicked() {
                    self.refresh_updates();
                }
            }
            Tab::Installed => {
                if design::pill_tone(
                    ui,
                    s.reload,
                    !self.running && !self.installed_loading && !self.updates_loading,
                    design::Tone::Secondary,
                    0.0,
                )
                .clicked()
                {
                    self.refresh();
                }
                ui.add_space(8.0);
                design::toggle(ui, &mut self.all, s.system_packages_toggle)
                    .on_hover_text(s.system_packages_tooltip);
            }
            _ => {}
        });
        if self.tab == Tab::Updates {
            self.news_notice(ui);
        }
        if browsing {
            self.explore(ui);
            return;
        }
        if self.tab == Tab::Categories {
            // Linha de fichas de 28 px; a caixa fixa evita o espaçamento extra
            // que o layout com quebra deixa depois da última linha.
            let chips = ui.allocate_ui_with_layout(
                egui::vec2(ui.available_width(), CHIP_HEIGHT),
                egui::Layout::left_to_right(egui::Align::Center).with_main_wrap(true),
                |ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
                    if design::chip(ui, s.all_chip, self.collection.is_none()).clicked() {
                        self.collection = None;
                    }
                    for collection in catalog::CATEGORY_DEFINITIONS {
                        if category_indices(&self.catalog, Some(collection.id)).is_empty() {
                            continue;
                        }
                        if design::chip(
                            ui,
                            self.lang.category_title(collection.id),
                            self.collection.as_deref() == Some(collection.id),
                        )
                        .clicked()
                        {
                            self.collection = Some(collection.id.into());
                        }
                    }
                },
            );
            // A linha de fichas deixa o espaçamento entre itens atrás de si;
            // o mosaico começa 16 px abaixo da última linha.
            let trailing = ui.cursor().min.y - chips.response.rect.bottom();
            ui.add_space((16.0 - trailing).max(0.0));
        }
        if let Some(error) = &self.error {
            design::callout(ui, design::Notice::Error, error);
            ui.add_space(10.0);
        }
        if loading {
            design::loading_state(ui, s.loading);
            return;
        }
        if self.tab == Tab::Categories {
            let indices = category_indices(&self.catalog, self.collection.as_deref());
            if indices.is_empty() {
                self.catalog_state(
                    ui,
                    design::NavIcon::Categories,
                    s.empty_category_title,
                    s.empty_category_body,
                );
                return;
            }
            let columns = columns(ui.available_width());
            let rows = indices.len().div_ceil(columns);
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show_rows(ui, TILE_HEIGHT, rows, |ui, range| {
                    let start = range.start * columns;
                    let end = (range.end * columns).min(indices.len());
                    self.catalog_grid(ui, &indices[start..end], "category", range.end >= rows);
                });
            return;
        }
        if self.tab == Tab::Explore {
            self.search_results(ui, &groups);
            return;
        }
        if groups.is_empty() {
            let (icon, title, message) = match self.tab {
                Tab::Explore => (
                    design::NavIcon::Search,
                    s.empty_filter_title,
                    if self.aur {
                        s.empty_search_aur_body
                    } else {
                        s.empty_search_no_aur_body
                    },
                ),
                _ if filtered => (
                    design::NavIcon::Search,
                    s.empty_filter_title,
                    s.empty_filter_body,
                ),
                Tab::Updates if self.error.is_none() => {
                    (design::NavIcon::Check, s.up_to_date, s.empty_updates_body)
                }
                Tab::Updates => (
                    design::NavIcon::Updates,
                    s.updates_error_title,
                    s.updates_error_body,
                ),
                _ => (
                    design::NavIcon::Installed,
                    s.empty_installed_title,
                    s.empty_installed_body,
                ),
            };
            design::empty_state(ui, icon, title, message);
            return;
        }
        ui.spacing_mut().item_spacing.y = 6.0;
        egui::ScrollArea::vertical()
            .id_salt(("package_list", self.tab as u8))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for group in &groups {
                    let packages: Vec<Package> = group
                        .iter()
                        .map(|&index| {
                            match self.tab {
                                Tab::Explore => &self.results[index],
                                Tab::Installed => &self.installed[index],
                                _ => &self.updates[index],
                            }
                            .clone()
                        })
                        .collect();
                    if packages.len() == 1 {
                        self.package_row(ui, &packages[0], true);
                    } else {
                        self.package_repository_group(ui, &packages);
                    }
                }
                ui.add_space(20.0);
            });
    }
}

/// Altura das linhas das listas de Instalados e Atualizações.
const APP_ROW_HEIGHT: f32 = 60.0;
/// Recuo do separador: 14 px de margem, 36 px do ícone e 12 px de respiro.
const APP_ROW_INSET: f32 = 62.0;
/// Respiro entre a coluna de texto e o bloco da direita.
const APP_ROW_GAP: f32 = 12.0;
/// Recuo extra das linhas de uma origem dentro do grupo de repositórios.
const APP_ROW_NEST: f32 = 16.0;
/// Espaço que o nome e a descrição da linha sempre mantêm à esquerda.
const APP_ROW_TEXT_MIN: f32 = 200.0;

/// A versão à direita só aparece quando sobra espaço para o texto da linha.
fn version_fits(available: f32, action_width: f32, version_width: f32) -> bool {
    action_width + APP_ROW_GAP + version_width <= available - APP_ROW_TEXT_MIN
}

/// De qual lista vem a linha: muda a versão e a ação mostradas à direita.
#[derive(Clone, Copy, PartialEq, Eq)]
enum AppRowKind {
    Installed,
    Update,
    /// Atualização que o `pacman.conf` ignora: só as versões, sem ação.
    Ignored,
}

impl AppRowKind {
    /// Sal separado por lista, para as mesmas linhas não dividirem ids.
    fn salt(self) -> u8 {
        match self {
            Self::Installed => 0,
            Self::Update => 1,
            Self::Ignored => 2,
        }
    }
}

/// O que a cápsula da linha faz quando é clicada.
enum RowActionKind {
    Ask(Box<Operation>),
    Launch(String),
}

/// Cápsula da linha, já com o estado medido antes de desenhar.
struct RowAction {
    label: &'static str,
    button: design::ButtonKind,
    enabled: bool,
    kind: RowActionKind,
}

impl RowAction {
    fn width(&self, ui: &egui::Ui) -> f32 {
        design::Button::new(self.label)
            .small()
            .kind(self.button)
            .width(ui)
    }

    fn show(&self, ui: &mut egui::Ui) -> bool {
        design::Button::new(self.label)
            .small()
            .kind(self.button)
            .enabled(self.enabled)
            .show(ui)
            .clicked()
    }
}

impl Store {
    /// Instalados: uma lista agrupada de linhas de 60 px, com as ações da
    /// página em botões de ícone e as opções da lista num popover.
    fn installed_page(&mut self, ui: &mut egui::Ui) {
        let s = self.s();
        // Espaçamento vertical explícito, como no protótipo.
        ui.spacing_mut().item_spacing.y = 0.0;
        let query = self.query.to_lowercase();
        let indices: Vec<usize> = self
            .installed
            .iter()
            .enumerate()
            .filter(|(_, package)| (self.all || package.is_app) && package_matches(package, &query))
            .map(|(index, _)| index)
            .collect();
        let groups = package_groups(&self.installed, &indices);
        let count = groups.len();
        let subtitle = if self.installed_loading {
            s.loading.to_owned()
        } else if self.all {
            plural(count, s.package_one, s.package_many)
        } else {
            plural(count, s.app_one, s.app_many)
        };
        let mut options = None;
        let mut reload = false;
        page_header(ui, s.title_installed, &subtitle, |ui| {
            reload = design::bordered_icon_button(ui, design::NavIcon::Updates, s.reload_tooltip)
                .clicked();
            options = Some(design::bordered_icon_button(
                ui,
                design::NavIcon::Sliders,
                s.installed_options,
            ));
        });
        if let Some(button) = options {
            self.installed_options(&button);
        }
        if reload {
            self.refresh();
        }
        if let Some(error) = &self.error {
            design::callout(ui, design::Notice::Error, error);
            ui.add_space(10.0);
        }
        if self.installed_loading {
            centered_loader(ui);
            return;
        }
        if groups.is_empty() {
            if query.is_empty() {
                design::empty_state(
                    ui,
                    design::NavIcon::Installed,
                    s.empty_installed_title,
                    s.empty_installed_body,
                );
            } else {
                design::empty_state(
                    ui,
                    design::NavIcon::Search,
                    s.empty_filter_title,
                    s.empty_filter_body,
                );
            }
            return;
        }
        egui::ScrollArea::vertical()
            .id_salt("installed_list")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                design::group(ui, |ui| {
                    let total = groups.len();
                    for (position, group) in groups.iter().enumerate() {
                        let last = position + 1 == total;
                        self.installed_group(ui, group, last);
                    }
                });
                ui.add_space(20.0);
            });
    }

    /// Um nome vindo de um repositório vira uma linha; vindo de vários, um
    /// cabeçalho que abre as origens, como antes.
    fn installed_group(&mut self, ui: &mut egui::Ui, group: &[usize], last: bool) {
        if group.len() == 1 {
            let package = self.installed[group[0]].clone();
            self.app_row(ui, &package, last, AppRowKind::Installed, 0.0);
            return;
        }
        self.repository_row(ui, group, last);
    }

    /// Cabeçalho de um nome disponível em mais de um repositório.
    fn repository_row(&mut self, ui: &mut egui::Ui, group: &[usize], last: bool) {
        let s = self.s();
        let colors = design::palette(ui.ctx());
        let first = self.installed[group[0]].clone();
        let name = first.name.clone();
        let open = self.expanded_packages.contains(&name);
        let count = format!("{} {}", group.len(), s.repo_available_many);
        let count_width = ui
            .painter()
            .layout_no_wrap(
                count.clone(),
                design::font(design::TextRole::Callout),
                colors.secondary,
            )
            .size()
            .x;
        let chevron_width = 20.0;
        let (response, ()) = design::clickable_row(
            ui,
            ("repository_row", &name),
            APP_ROW_HEIGHT,
            APP_ROW_INSET,
            last && !open,
            |ui| {
                design::app_icon_static(ui, &first, 36.0);
                let text_width =
                    (ui.available_width() - count_width - chevron_width - APP_ROW_GAP * 2.0)
                        .max(60.0);
                ui.allocate_ui_with_layout(
                    egui::vec2(text_width, 34.0),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        ui.add(
                            egui::Label::new(design::headline(display_name(&first), 13.0))
                                .truncate()
                                .selectable(false),
                        );
                        ui.add(
                            egui::Label::new(
                                design::text(design::TextRole::Callout, tagline(&first))
                                    .color(colors.secondary),
                            )
                            .truncate()
                            .selectable(false),
                        );
                    },
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = APP_ROW_GAP;
                    let (rect, _) = ui
                        .allocate_exact_size(egui::vec2(chevron_width, 20.0), egui::Sense::hover());
                    let openness = ui
                        .ctx()
                        .animate_bool_responsive(ui.id().with("repository_open"), open);
                    design::chevron(ui.painter(), rect.center(), 13.0, openness, colors.tertiary);
                    ui.add(
                        egui::Label::new(
                            RichText::new(&count)
                                .size(design::TextRole::Callout.size())
                                .color(colors.secondary),
                        )
                        .selectable(false),
                    );
                });
            },
        );
        if response.clicked() {
            if open {
                self.expanded_packages.remove(&name);
            } else {
                self.expanded_packages.insert(name);
            }
            ui.ctx().request_repaint();
        }
        if open {
            let total = group.len();
            for (position, &index) in group.iter().enumerate() {
                let package = self.installed[index].clone();
                let last = last && position + 1 == total;
                self.app_row(ui, &package, last, AppRowKind::Installed, APP_ROW_NEST);
            }
        }
    }

    /// Popover do botão de opções: as escolhas secundárias da lista.
    fn installed_options(&mut self, button: &egui::Response) {
        let s = self.s();
        let ctx = button.ctx.clone();
        egui::Popup::menu(button)
            .align(egui::RectAlign::BOTTOM_END)
            .gap(6.0)
            .frame(
                egui::Frame::popup(&ctx.style_of(ctx.theme()))
                    .inner_margin(egui::Margin::symmetric(12, 8)),
            )
            .show(|ui| {
                ui.set_width(236.0);
                ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                design::switch_row(
                    ui,
                    &mut self.all,
                    s.system_packages_toggle,
                    s.system_packages_tooltip,
                );
            });
    }

    /// Linha de 60 px das listas de Instalados e Atualizações.
    fn app_row(
        &mut self,
        ui: &mut egui::Ui,
        package: &Package,
        last: bool,
        kind: AppRowKind,
        indent: f32,
    ) {
        let s = self.s();
        let colors = design::palette(ui.ctx());
        let name = display_name(package).to_owned();
        let summary = tagline(package).to_owned();
        let installed = package
            .installed_version
            .clone()
            .or_else(|| self.installed_versions.get(&package.name).cloned());
        let action = self.row_action(package, kind);
        let tag = match kind {
            AppRowKind::Installed => Some(match &package.source {
                Source::Aur => (s.aur_label.to_owned(), true),
                Source::Official(repo) => (repo.clone(), false),
                Source::Local => (s.source_external.to_owned(), false),
            }),
            AppRowKind::Update | AppRowKind::Ignored => None,
        };
        // Sem atualização por pacote nos repositórios oficiais, a linha explica
        // de onde vem a versão nova em vez de oferecer um botão que não existe.
        let note = match (&package.source, kind, action.is_some()) {
            (Source::Official(_), AppRowKind::Update, false) => Some(s.update_system_only),
            _ => None,
        };
        let tag_width = tag
            .as_ref()
            .map_or(0.0, |(text, _)| design::tag_width(ui, text));
        let action_width = action.as_ref().map_or(0.0, |action| action.width(ui));
        let note_width = note.map_or(0.0, |note| {
            ui.painter()
                .layout_no_wrap(
                    note.to_owned(),
                    design::font(design::TextRole::Caption),
                    colors.tertiary,
                )
                .size()
                .x
        });
        let trailing_width = action_width.max(note_width);
        // Em janelas estreitas a versão cede lugar ao nome e à ação; nas
        // atualizações fica antes só a versão nova e, se nem ela couber,
        // nenhuma.
        let mut version_job = match kind {
            AppRowKind::Installed => installed
                .as_ref()
                .map(|version| single_version_job(version, colors.secondary)),
            AppRowKind::Update | AppRowKind::Ignored => Some(version_delta(package, &colors)),
        };
        let job_width = |job: &egui::text::LayoutJob| ui.painter().layout_job(job.clone()).size().x;
        let available = ui.available_width();
        let mut version_width = version_job.as_ref().map_or(0.0, job_width);
        if kind != AppRowKind::Installed && !version_fits(available, trailing_width, version_width)
        {
            let short = single_version_job(&package.version, colors.text);
            version_width = job_width(&short);
            version_job = Some(short);
        }
        let show_version =
            version_job.is_some() && version_fits(available, trailing_width, version_width);
        let trailing = if show_version {
            trailing_width + APP_ROW_GAP + version_width
        } else {
            trailing_width
        };
        let mut clicked_action = false;
        // Só as atualizações do AUR são escolhidas uma a uma: as oficiais
        // entram na atualização do sistema e as ignoradas não têm ação.
        let selectable = kind == AppRowKind::Update && matches!(package.source, Source::Aur);
        let mut selected = selectable && self.aur_selection.contains(&package.name);
        let mut clicked_selection = false;
        let (response, ()) = design::clickable_row(
            ui,
            ("app_row", update_key(package), kind.salt()),
            APP_ROW_HEIGHT,
            APP_ROW_INSET + indent,
            last,
            |ui| {
                if indent > 0.0 {
                    ui.add_space(indent);
                }
                if selectable && design::checkbox(ui, &mut selected, &name).changed() {
                    clicked_selection = true;
                }
                design::app_icon_static(ui, package, 36.0);
                let text_width = (ui.available_width() - trailing - APP_ROW_GAP).max(60.0);
                ui.allocate_ui_with_layout(
                    egui::vec2(text_width, 34.0),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;
                            // O nome ocupa a largura natural, truncando quando o
                            // espaço reservado para a etiqueta acaba.
                            let name_width = ui
                                .painter()
                                .layout_no_wrap(
                                    name.clone(),
                                    design::semibold_font(13.0),
                                    colors.text,
                                )
                                .size()
                                .x
                                .min((text_width - tag_width - 8.0).max(24.0));
                            ui.allocate_ui_with_layout(
                                egui::vec2(name_width, 17.0),
                                egui::Layout::left_to_right(egui::Align::Center),
                                |ui| {
                                    ui.add(
                                        egui::Label::new(design::headline(&name, 13.0))
                                            .truncate()
                                            .selectable(false),
                                    );
                                },
                            );
                            if let Some((text, aur)) = &tag {
                                if *aur {
                                    design::tag(ui, text, design::Notice::Warning)
                                        .on_hover_text(s.aur_community_desc);
                                } else {
                                    design::neutral_tag(ui, text);
                                }
                            }
                        });
                        ui.add(
                            egui::Label::new(
                                design::text(design::TextRole::Callout, &summary)
                                    .color(colors.secondary),
                            )
                            .truncate()
                            .selectable(false),
                        );
                    },
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = APP_ROW_GAP;
                    if let Some(action) = &action {
                        clicked_action = action.show(ui);
                    }
                    if show_version && let Some(job) = version_job.as_ref() {
                        let galley = ui.painter().layout_job(job.clone());
                        let (rect, _) = ui.allocate_exact_size(galley.size(), egui::Sense::hover());
                        ui.painter().galley(rect.min, galley, colors.text);
                    }
                    // Sem cápsula, a legenda fica à esquerda da versão, para a
                    // coluna de versões terminar sempre na mesma borda.
                    if action.is_none()
                        && let Some(note) = note
                    {
                        ui.add(
                            egui::Label::new(
                                design::text(design::TextRole::Caption, note)
                                    .color(colors.tertiary),
                            )
                            .truncate()
                            .selectable(false),
                        );
                    }
                });
            },
        );
        if clicked_action {
            if let Some(action) = action {
                match action.kind {
                    RowActionKind::Ask(operation) => self.ask(*operation),
                    RowActionKind::Launch(desktop_file) => self.launch(&desktop_file),
                }
            }
        } else if clicked_selection {
            let name = package.name.clone();
            self.toggle_aur_selection(&name);
        } else if response.clicked() {
            self.open_package(package.clone());
        }
    }

    /// Cápsula da linha: atualizar quando há versão nova e um comando para ela,
    /// senão abrir o aplicativo instalado, senão remover.
    fn row_action(&self, package: &Package, kind: AppRowKind) -> Option<RowAction> {
        let s = self.s();
        // Nas listas de atualizações a cápsula só existe quando há o que
        // executar: as oficiais se atualizam com o sistema e as ignoradas não
        // têm ação nenhuma.
        if kind != AppRowKind::Installed && !matches!(package.source, Source::Aur) {
            return None;
        }
        if let Some(operation) = self.single_update(package) {
            let enabled = self.allowed(&operation);
            return Some(RowAction {
                label: s.update,
                button: design::ButtonKind::Secondary,
                enabled,
                kind: RowActionKind::Ask(Box::new(operation)),
            });
        }
        if kind == AppRowKind::Update {
            return None;
        }
        if let Some(desktop_file) = package.desktop_file.clone() {
            return Some(RowAction {
                label: s.open,
                button: design::ButtonKind::Neutral,
                enabled: true,
                kind: RowActionKind::Launch(desktop_file),
            });
        }
        let operation = Operation::Remove(package.clone());
        let enabled = self.allowed(&operation);
        Some(RowAction {
            label: s.remove,
            button: design::ButtonKind::Destructive,
            enabled,
            kind: RowActionKind::Ask(Box::new(operation)),
        })
    }

    /// Atualizações: aviso das notícias do Arch, um grupo por origem e o
    /// comando que a atualização completa executa no terminal.
    fn updates_page(&mut self, ui: &mut egui::Ui) {
        let s = self.s();
        // Espaçamento vertical explícito, como no protótipo.
        ui.spacing_mut().item_spacing.y = 0.0;
        let query = self.query.to_lowercase();
        let filtered = !query.is_empty();
        let mut official = Vec::new();
        let mut aur = Vec::new();
        for (index, package) in self.updates.iter().enumerate() {
            if !package_matches(package, &query) {
                continue;
            }
            if matches!(package.source, Source::Aur) {
                aur.push(index);
            } else {
                official.push(index);
            }
        }
        let ignored: Vec<usize> = self
            .ignored_updates
            .iter()
            .enumerate()
            .filter(|(_, package)| package_matches(package, &query))
            .map(|(index, _)| index)
            .collect();
        let count = official.len() + aur.len();
        let subtitle = if self.updates_loading {
            s.loading.to_owned()
        } else if count == 0 && !filtered {
            s.up_to_date.to_owned()
        } else if count == 1 {
            s.one_update_available.to_owned()
        } else {
            format!("{count} {}", s.updates_available_suffix)
        };
        let mut check = false;
        let mut update_all = false;
        page_header(ui, s.title_updates, &subtitle, |ui| {
            let upgrade = Operation::Upgrade;
            update_all = design::Button::new(s.update_all)
                .kind(design::ButtonKind::Primary)
                .enabled(
                    self.allowed(&upgrade) && !self.updates_loading && !self.updates.is_empty(),
                )
                .show(ui)
                .clicked();
            let ready = !self.updates_loading && !self.running;
            check =
                design::bordered_icon_button(ui, design::NavIcon::Updates, s.check_updates_tooltip)
                    .clicked()
                    && ready;
        });
        if check {
            self.refresh_updates();
        }
        if update_all {
            self.ask(Operation::Upgrade);
        }
        if let Some(error) = &self.error {
            design::callout(ui, design::Notice::Error, error);
            ui.add_space(10.0);
        }
        if self.updates_loading {
            centered_loader(ui);
            return;
        }
        self.news_notice(ui);
        if count == 0 && ignored.is_empty() {
            if filtered {
                design::empty_state(
                    ui,
                    design::NavIcon::Search,
                    s.empty_filter_title,
                    s.empty_filter_body,
                );
            } else if self.error.is_some() {
                design::empty_state(
                    ui,
                    design::NavIcon::Updates,
                    s.updates_error_title,
                    s.updates_error_body,
                );
            } else {
                design::empty_state_tinted(
                    ui,
                    design::NavIcon::Check,
                    design::Tint::Green,
                    s.up_to_date,
                    s.empty_updates_body,
                );
            }
            return;
        }
        // O AUR tem seleção: as linhas ganham caixa de seleção e o grupo, os
        // controles para atualizar as escolhidas de uma vez.
        let aur_names: Vec<String> = aur
            .iter()
            .map(|&index| self.updates[index].name.clone())
            .collect();
        let selected: Vec<Package> = aur_names
            .iter()
            .filter(|name| self.aur_selection.contains(*name))
            .filter_map(|name| {
                self.updates
                    .iter()
                    .find(|package| &package.name == name)
                    .cloned()
            })
            .collect();
        let all_selected = !aur_names.is_empty() && selected.len() == aur_names.len();
        let bulk = Operation::UpdateAur(selected.clone());
        let bulk_enabled = self.allowed(&bulk) && !self.updates_loading;
        let bulk_label = format!(
            "{} {}",
            s.update,
            self.lang
                .plural(selected.len(), s.selected_one, s.selected_many)
        );
        let toggle_label = if all_selected {
            s.select_none
        } else {
            s.select_all
        };
        let mut select_aur = false;
        let mut update_selected = false;
        egui::ScrollArea::vertical()
            .id_salt("updates_list")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let mut drawn = 0;
                if !official.is_empty() {
                    drawn += 1;
                    design::group_label(
                        ui,
                        s.official_repositories,
                        &plural(official.len(), s.package_one, s.package_many),
                    );
                    design::group(ui, |ui| {
                        let total = official.len();
                        for (position, &index) in official.iter().enumerate() {
                            let package = self.updates[index].clone();
                            self.app_row(
                                ui,
                                &package,
                                position + 1 == total,
                                AppRowKind::Update,
                                0.0,
                            );
                        }
                    });
                }
                if !aur.is_empty() {
                    if drawn > 0 {
                        ui.add_space(20.0);
                    }
                    drawn += 1;
                    design::group_label_with(
                        ui,
                        s.aur_label,
                        &plural(aur.len(), s.package_one, s.package_many),
                        |ui| {
                            if !selected.is_empty()
                                && design::Button::new(&bulk_label)
                                    .small()
                                    .kind(design::ButtonKind::Primary)
                                    .enabled(bulk_enabled)
                                    .show(ui)
                                    .clicked()
                            {
                                update_selected = true;
                            }
                            if design::subtle_button(ui, toggle_label, false).clicked() {
                                select_aur = true;
                            }
                        },
                    );
                    design::group(ui, |ui| {
                        let total = aur.len();
                        for (position, &index) in aur.iter().enumerate() {
                            let package = self.updates[index].clone();
                            self.app_row(
                                ui,
                                &package,
                                position + 1 == total,
                                AppRowKind::Update,
                                0.0,
                            );
                        }
                    });
                }
                // O que o `pacman.conf` ignora não entra na atualização: fica
                // num grupo próprio, só com as versões.
                if !ignored.is_empty() {
                    if drawn > 0 {
                        ui.add_space(20.0);
                    }
                    design::group_label(
                        ui,
                        s.ignored_updates,
                        &plural(ignored.len(), s.package_one, s.package_many),
                    );
                    design::group(ui, |ui| {
                        let total = ignored.len();
                        for (position, &index) in ignored.iter().enumerate() {
                            let package = self.ignored_updates[index].clone();
                            self.app_row(
                                ui,
                                &package,
                                position + 1 == total,
                                AppRowKind::Ignored,
                                0.0,
                            );
                        }
                    });
                }
                ui.add_space(7.0);
                if let Some(command) =
                    backend::operation_command_line(&Operation::Upgrade, &self.config)
                {
                    updates_caption(ui, &command, s);
                }
                ui.add_space(20.0);
            });
        if select_aur {
            self.select_aur_updates(aur_names, !all_selected);
        }
        if update_selected {
            self.ask(bulk);
        }
    }
}

/// Filtro das listas: nome, nome de exibição ou descrição.
fn package_matches(package: &Package, query: &str) -> bool {
    query.is_empty()
        || format!(
            "{} {} {}",
            package.name, package.display_name, package.description
        )
        .to_lowercase()
        .contains(query)
}

/// Uma versão só, na fonte monoespaçada.
fn single_version_job(version: &str, color: egui::Color32) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    job.append(
        version,
        0.0,
        egui::TextFormat {
            font_id: design::font(design::TextRole::Mono),
            color,
            ..Default::default()
        },
    );
    job
}

/// Versão instalada em `secondary`, seta em `tertiary` e a nova em `label`.
fn version_delta(package: &Package, colors: &design::Palette) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    let format = |color| egui::TextFormat {
        font_id: design::font(design::TextRole::Mono),
        color,
        ..Default::default()
    };
    if let Some(version) = &package.installed_version {
        job.append(version, 0.0, format(colors.secondary));
        job.append(" → ", 0.0, format(colors.tertiary));
    }
    job.append(&package.version, 0.0, format(colors.text));
    job
}

/// Legenda sob a lista de atualizações com o comando que o terminal executa.
fn updates_caption(ui: &mut egui::Ui, command: &str, s: &i18n::Strings) {
    let colors = design::palette(ui.ctx());
    let (rect, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 18.0), egui::Sense::hover());
    design::symbol(
        ui.painter(),
        egui::Rect::from_center_size(
            egui::pos2(rect.left() + 14.0 + 6.5, rect.center().y),
            egui::vec2(13.0, 13.0),
        ),
        design::NavIcon::Terminal,
        colors.tertiary,
    );
    let mut job = egui::text::LayoutJob::default();
    let caption = || egui::TextFormat {
        font_id: design::font(design::TextRole::Caption),
        color: colors.tertiary,
        ..Default::default()
    };
    job.append(s.updates_run_prefix, 0.0, caption());
    job.append(" ", 0.0, caption());
    job.append(
        command,
        0.0,
        egui::TextFormat {
            font_id: egui::FontId::monospace(11.0),
            color: colors.tertiary,
            ..Default::default()
        },
    );
    job.append(" ", 0.0, caption());
    job.append(s.updates_run_suffix, 0.0, caption());
    let galley = ui.painter().layout_job(job);
    ui.painter().galley(
        egui::pos2(
            rect.left() + 14.0 + 19.0,
            rect.center().y - galley.size().y * 0.5,
        ),
        galley,
        colors.tertiary,
    );
}

struct Confirmation {
    title: String,
    body: &'static str,
    note: Option<&'static str>,
    action: &'static str,
    tone: design::Tone,
}
fn confirmation(operation: &Operation, s: &i18n::Strings) -> Confirmation {
    let primary = design::Tone::Primary;
    match operation {
        Operation::Install(package) => Confirmation {
            title: format!("{} {}", s.install, package.display_name),
            body: s.confirm_install_body,
            note: (package.source == Source::Aur).then_some(s.confirm_aur_note),
            action: s.install,
            tone: primary,
        },
        Operation::Update(package) => Confirmation {
            title: format!("{} {}", s.update, package.display_name),
            body: s.confirm_update_aur_body,
            note: Some(s.confirm_aur_note),
            action: s.update,
            tone: primary,
        },
        Operation::UpdateAur(packages) => Confirmation {
            title: format!(
                "{} {}",
                s.update,
                plural(packages.len(), s.package_one, s.package_many)
            ),
            body: s.confirm_update_aur_body,
            note: Some(s.confirm_aur_note),
            action: s.update,
            tone: primary,
        },
        Operation::Remove(package) | Operation::RemoveRecursive(package) => Confirmation {
            title: format!("{} {}", s.remove, package.display_name),
            body: s.confirm_remove_body,
            note: None,
            action: s.remove,
            tone: design::Tone::Danger,
        },
        Operation::Upgrade => Confirmation {
            title: s.confirm_upgrade_title.into(),
            body: s.confirm_upgrade_body,
            note: None,
            action: s.update_all,
            tone: primary,
        },
        Operation::Batch { remove, .. } => Confirmation {
            title: s.queue_modal_title.into(),
            body: s.queue_modal_body,
            note: None,
            action: s.queue_run,
            tone: if remove.is_empty() {
                primary
            } else {
                design::Tone::Danger
            },
        },
        Operation::RemoveOrphans(_) => Confirmation {
            title: s.confirm_orphans_title.into(),
            body: s.confirm_orphans_body,
            note: Some(s.maint_orphans_desc),
            action: s.confirm_orphans_action,
            tone: design::Tone::Danger,
        },
        Operation::CleanCache(_) => Confirmation {
            title: s.confirm_cache_title.into(),
            body: s.confirm_cache_body,
            note: None,
            action: s.confirm_cache_action,
            tone: primary,
        },
    }
}
/// True when the operation removes packages, so the dialog can offer the
/// clean removal of the dependencies too.
fn has_removal(operation: &Operation) -> bool {
    matches!(
        operation,
        Operation::Remove(_) | Operation::RemoveRecursive(_)
    ) || matches!(operation, Operation::Batch { remove, .. } if !remove.is_empty())
}
/// Applies the clean removal choice of the confirmation dialog to the
/// operation that will run.
fn with_recursion(operation: Operation, recursive: bool) -> Operation {
    match operation {
        Operation::Remove(package) if recursive => Operation::RemoveRecursive(package),
        Operation::Batch {
            install, remove, ..
        } => Operation::Batch {
            install,
            remove,
            remove_recursive: recursive,
        },
        other => other,
    }
}
fn plural(count: usize, one: &str, many: &str) -> String {
    format!("{count} {}", if count == 1 { one } else { many })
}

/// Data curta de um timestamp, com o ano apenas quando não é o ano corrente.
fn short_date_label(lang: Lang, timestamp: i64, today: (i64, u32, u32)) -> String {
    let (year, month, day) = i18n::date_of_timestamp(timestamp);
    lang.short_date(year, month, day, year != today.0)
}

/// `Hoje`, `Ontem`, `há N dias` ou a data curta de um timestamp da notícia.
fn relative_day_label(lang: Lang, timestamp: i64, today: (i64, u32, u32)) -> String {
    lang.relative_day(i18n::date_of_timestamp(timestamp), today)
}

/// Data por extenso seguida do dia relativo, sem repetir a mesma data.
fn news_meta_label(lang: Lang, timestamp: i64, today: (i64, u32, u32)) -> String {
    let (year, month, day) = i18n::date_of_timestamp(timestamp);
    let date = lang.long_date(year, month, day);
    if relative_day_label(lang, timestamp, today) == short_date_label(lang, timestamp, today) {
        date
    } else {
        format!("{date} · {}", relative_day_label(lang, timestamp, today))
    }
}

/// True when the filter matches the title, the summary or the article text.
fn news_matches(item: &news::NewsItem, query: &str) -> bool {
    let mut haystack = format!("{} {}", item.title, item.summary);
    for block in &item.body {
        match block {
            news::NewsBlock::Paragraph(spans) | news::NewsBlock::ListItem(spans) => {
                for span in spans {
                    haystack.push(' ');
                    haystack.push_str(&span.text);
                }
            }
            news::NewsBlock::Code(code) => {
                haystack.push(' ');
                haystack.push_str(code);
            }
        }
    }
    haystack.to_lowercase().contains(query)
}

/// Mede um texto com altura de linha fixa e limite de linhas, como o
/// `lineHeight` e o corte de linhas do protótipo.
fn news_galley(
    ui: &egui::Ui,
    text: &str,
    font: egui::FontId,
    color: Color32,
    wrap: f32,
    line_height: f32,
    max_rows: usize,
) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob {
        wrap: egui::text::TextWrapping {
            max_width: wrap,
            max_rows,
            break_anywhere: false,
            overflow_character: Some('…'),
        },
        ..Default::default()
    };
    job.append(
        text,
        0.0,
        egui::TextFormat {
            font_id: font,
            color,
            line_height: Some(line_height),
            ..Default::default()
        },
    );
    ui.painter().layout_job(job)
}

/// Desenha uma linha de texto centrada numa caixa de `line_height` pontos,
/// como o `line-height` do protótipo.
fn paint_text_line(
    painter: &egui::Painter,
    text: &str,
    font: egui::FontId,
    color: Color32,
    left: f32,
    top: f32,
    line_height: f32,
) {
    let galley = painter.layout_no_wrap(text.to_owned(), font, color);
    let at = egui::pos2(left, top + (line_height - galley.size().y) * 0.5);
    painter.galley(at, galley, color);
}

/// Id estável de uma linha da lista de notícias, usado também pelas setas.
fn news_row_id(link: &str) -> egui::Id {
    egui::Id::new(("news_row", link))
}

/// Article body: paragraphs, hanging list items and command blocks.
fn news_article(
    ui: &mut egui::Ui,
    item: &news::NewsItem,
    s: &i18n::Strings,
    open: &mut Option<String>,
) {
    ui.spacing_mut().item_spacing.y = 0.0;
    if item.body.is_empty() {
        if !item.summary.is_empty() {
            let summary = [news::NewsSpan {
                text: item.summary.clone(),
                ..news::NewsSpan::default()
            }];
            news_wrapped(ui, &summary, open);
        }
        return;
    }
    news_blocks(ui, &item.body, s, open);
}

/// Blocks of an article: paragraphs, hanging list items and command blocks.
/// The AUR comments use them too, since they carry the same blocks.
fn news_blocks(
    ui: &mut egui::Ui,
    blocks: &[news::NewsBlock],
    s: &i18n::Strings,
    open: &mut Option<String>,
) {
    for (index, block) in blocks.iter().enumerate() {
        // As margens do protótipo: 12 px depois de um parágrafo, 4 px entre
        // itens da mesma lista e 14 px depois da lista. Cada linha do corpo
        // ocupa exatamente 20 px, então a conta fecha sem compensações.
        let space = match index.checked_sub(1).map(|index| &blocks[index]) {
            None => 0.0,
            Some(news::NewsBlock::Paragraph(_)) => 12.0,
            Some(news::NewsBlock::ListItem(_)) => {
                if matches!(block, news::NewsBlock::ListItem(_)) {
                    4.0
                } else {
                    14.0
                }
            }
            Some(news::NewsBlock::Code(_)) => 0.0,
        };
        ui.add_space(space);
        match block {
            news::NewsBlock::Paragraph(spans) => news_wrapped(ui, spans, open),
            news::NewsBlock::ListItem(spans) => news_list_block(ui, spans, open),
            news::NewsBlock::Code(code) => {
                design::code_block_reading(ui, ("news_code", index), code, s.copy, s.copied);
            }
        }
    }
}

/// Um comentário do AUR: autor, data e as etiquetas de fixado e editado na
/// primeira linha, o corpo abaixo com os mesmos blocos das notícias do Arch.
fn aur_comment(
    ui: &mut egui::Ui,
    comment: &aur_comments::AurComment,
    s: &i18n::Strings,
    open: &mut Option<String>,
) {
    let colors = design::palette(ui.ctx());
    egui::Frame::new()
        .inner_margin(egui::Margin {
            left: 14,
            right: 14,
            top: 12,
            bottom: 12,
        })
        .show(ui, |ui| {
            // O escopo pelo id do comentário separa os ids dos blocos de código
            // de dois comentários diferentes.
            ui.push_id(("aur_comment", comment.id), |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    ui.add(
                        egui::Label::new(
                            design::headline(&comment.author, design::TextRole::Headline.size())
                                .color(colors.text),
                        )
                        .selectable(false),
                    );
                    if !comment.date.is_empty() {
                        ui.add(
                            egui::Label::new(
                                RichText::new(&comment.date)
                                    .size(12.0)
                                    .color(colors.secondary),
                            )
                            .selectable(false),
                        );
                    }
                    if comment.pinned {
                        design::neutral_tag(ui, s.aur_comments_pinned);
                    }
                    if comment.edited {
                        design::neutral_tag(ui, s.aur_comments_edited);
                    }
                });
                if !comment.body.is_empty() {
                    ui.add_space(8.0);
                    news_blocks(ui, &comment.body, s, open);
                }
            });
        });
}

/// O protótipo centraliza o texto na caixa de 20 px de cada linha e o egui
/// alinha o texto ao topo da caixa: a diferença desce o bloco e volta no fim,
/// para as margens entre os blocos continuarem as do protótipo.
fn news_line_shift(ui: &egui::Ui) -> f32 {
    let row = ui.fonts_mut(|fonts| fonts.row_height(&design::font(design::TextRole::Body)));
    (NEWS_BODY_LINE - row).max(0.0)
}

/// Bloco de texto do artigo: cada linha ocupa os 20 px do corpo.
fn news_wrapped(ui: &mut egui::Ui, spans: &[news::NewsSpan], open: &mut Option<String>) {
    let shift = news_line_shift(ui);
    ui.add_space(shift);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
        news_spans(ui, spans, open);
    });
    ui.add_space(-shift);
}

/// Item de lista do artigo, com o marcador no recuo de 20 px do protótipo.
fn news_list_block(ui: &mut egui::Ui, spans: &[news::NewsSpan], open: &mut Option<String>) {
    let colors = design::palette(ui.ctx());
    let shift = news_line_shift(ui);
    // O marcador não entra na altura da linha: quem manda é o texto, para o
    // item ocupar exatamente as linhas de 20 px do protótipo.
    let mut bullet: Option<egui::Pos2> = None;
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let (rect, _) =
            ui.allocate_exact_size(egui::vec2(NEWS_LIST_INDENT, 0.0), egui::Sense::hover());
        let width = ui.available_width();
        ui.allocate_ui_with_layout(
            egui::vec2(width, 0.0),
            egui::Layout::top_down(egui::Align::Min),
            |ui| news_wrapped(ui, spans, open),
        );
        // O disco fica no centro da primeira caixa de linha, como o marcador
        // do navegador, e não segue a altura da fonte. O disco do egui fica
        // meio pixel acima do centro pedido: daí o ajuste de 1 px.
        bullet = Some(egui::pos2(
            rect.left() + NEWS_BULLET_CENTER,
            rect.top() + NEWS_BODY_LINE * 0.5 + 1.0,
        ));
    });
    // A linha do texto carrega a meia entrelinha da primeira linha; o item
    // devolve essa metade para ocupar apenas as linhas de 20 px.
    ui.add_space(-shift);
    if let Some(center) = bullet {
        ui.painter()
            .circle_filled(center, NEWS_BULLET_RADIUS, colors.text);
    }
}

/// Inline runs of an article block, one widget per span.
fn news_spans(ui: &mut egui::Ui, spans: &[news::NewsSpan], open: &mut Option<String>) {
    let colors = design::palette(ui.ctx());
    for span in spans {
        if span.text.is_empty() {
            continue;
        }
        // Código no meio do texto: chip mono com respiro, na mesma linha.
        if span.code && span.link.is_none() {
            design::inline_code(ui, &span.text, NEWS_BODY_LINE);
            continue;
        }
        let mut text = RichText::new(&span.text)
            .size(13.0)
            .line_height(Some(NEWS_BODY_LINE))
            .color(colors.text);
        if span.strong {
            text = text.font(design::semibold_font(13.0));
        }
        if span.emphasis {
            text = text.italics();
        }
        match &span.link {
            Some(url) => {
                let link = ui.add(egui::Link::new(text.color(colors.accent_text)));
                if link.clicked() {
                    *open = Some(url.clone());
                }
                link.on_hover_text(url);
            }
            None => {
                ui.add(egui::Label::new(text).wrap().selectable(true));
            }
        }
    }
}
/// Título de seção com link opcional "Ver todos"; devolve se o link foi clicado.
fn section_header(ui: &mut egui::Ui, title: &str, see_all: bool, label: &str) -> bool {
    let mut clicked = false;
    // A linha do título tem 24 px no protótipo, a altura de lineHeight do
    // title2. Sem a caixa fixa, as seções encolhem 1 px de cada vez.
    ui.allocate_ui_with_layout(
        egui::vec2(ui.available_width(), SECTION_HEADER_HEIGHT),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.label(design::heading(title, design::TextRole::Title2.size()));
            if see_all {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    clicked = ui
                        .link(
                            RichText::new(label)
                                .size(design::TextRole::Body.size())
                                .color(design::palette(ui.ctx()).accent_text),
                        )
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked();
                });
            }
        },
    );
    ui.add_space(10.0);
    clicked
}
/// Traço que marca um dado que ainda não chegou do backend.
const MISSING_VALUE: &str = "-";

/// Coluna da faixa de informações do aplicativo. `optional` marca o dado
/// secundário que sai da faixa quando a janela fica estreita.
struct StatColumn {
    label: &'static str,
    value: String,
    sub: String,
    optional: bool,
}

/// Ação pedida pela página do pacote, aplicada depois de desenhar.
enum PageAction {
    Ask(Box<Operation>),
    Queue,
    OpenLink(String),
    Launch(String),
}

/// Colunas da faixa de informações, só com dados reais: versão, tamanho,
/// origem, licença e data, trocando origem e licença por votos e popularidade
/// nos pacotes do AUR. O que ainda não chegou do backend fica como traço.
fn info_columns(
    package: &Package,
    details: Option<&PackageDetails>,
    update: Option<&Package>,
    lang: Lang,
    s: &i18n::Strings,
) -> Vec<StatColumn> {
    let available = match &package.source {
        Source::Local => package.version.clone(),
        _ => update.map_or_else(|| package.version.clone(), |update| update.version.clone()),
    };
    let version_sub = package
        .installed_version
        .clone()
        .filter(|installed| *installed != available)
        .map(|installed| format!("{installed} {}", s.stat_installed))
        .unwrap_or_default();
    let mut columns = vec![
        StatColumn {
            label: s.stat_version,
            value: available,
            sub: version_sub,
            optional: false,
        },
        StatColumn {
            label: s.stat_size,
            value: details
                .and_then(|details| details.installed_size.clone())
                .unwrap_or_else(|| MISSING_VALUE.to_owned()),
            // O tamanho de download leva o rótulo junto para não ficar ambíguo.
            sub: details
                .and_then(|details| details.download_size.clone())
                .map(|size| format!("{size} {}", s.stat_download))
                .unwrap_or_default(),
            optional: false,
        },
    ];
    match &package.source {
        Source::Aur => {
            let aur = details.and_then(|details| details.aur.as_ref());
            columns.push(StatColumn {
                label: s.aur_votes,
                value: aur
                    .map(|aur| aur.num_votes.to_string())
                    .unwrap_or_else(|| MISSING_VALUE.to_owned()),
                sub: String::new(),
                optional: false,
            });
            columns.push(StatColumn {
                label: s.aur_popularity,
                value: aur
                    .map(|aur| format!("{:.2}", aur.popularity))
                    .unwrap_or_else(|| MISSING_VALUE.to_owned()),
                sub: String::new(),
                optional: true,
            });
        }
        Source::Official(repo) => {
            columns.push(StatColumn {
                label: s.stat_repository,
                value: repo.clone(),
                sub: s.source_official.to_owned(),
                optional: false,
            });
            columns.push(license_column(details, s));
        }
        Source::Local => {
            columns.push(StatColumn {
                label: s.stat_repository,
                value: "local".to_owned(),
                sub: s.source_external.to_owned(),
                optional: false,
            });
            columns.push(license_column(details, s));
        }
    }
    let updated = details.and_then(|details| {
        details
            .aur
            .as_ref()
            .and_then(|aur| aur.last_modified.map(i18n::date_of_timestamp))
            .or_else(|| details.build_date.as_deref().and_then(parse_build_date))
    });
    let (value, sub) = match updated {
        Some((year, month, day)) => (lang.short_date(year, month, day, false), year.to_string()),
        // Formato desconhecido: a data aparece como o backend a mandou.
        None => (
            details
                .and_then(|details| details.build_date.clone())
                .unwrap_or_else(|| MISSING_VALUE.to_owned()),
            String::new(),
        ),
    };
    columns.push(StatColumn {
        label: s.stat_updated,
        value,
        sub,
        optional: false,
    });
    columns
}

/// Coluna de licença: a primeira licença e quantas outras existem.
fn license_column(details: Option<&PackageDetails>, s: &i18n::Strings) -> StatColumn {
    let licenses = details
        .map(|details| details.licenses.clone())
        .unwrap_or_default();
    let sub = if licenses.len() > 1 {
        s.stat_license_more
            .replace("{n}", &(licenses.len() - 1).to_string())
    } else {
        String::new()
    };
    StatColumn {
        label: s.stat_license,
        value: licenses
            .first()
            .cloned()
            .unwrap_or_else(|| MISSING_VALUE.to_owned()),
        sub,
        optional: true,
    }
}

/// Colunas que cabem na faixa: numa janela estreita a coluna opcional (licença
/// ou popularidade) sai antes de o valor ser cortado. As demais ficam, porque
/// versão, tamanho, origem e data são o que a página precisa mostrar.
fn fitted_columns(columns: &[StatColumn], width: f32) -> Vec<&StatColumn> {
    let mut shown: Vec<&StatColumn> = columns.iter().collect();
    while shown.len() > 3 && width / (shown.len() as f32) < STAT_MIN_COLUMN_WIDTH {
        match shown.iter().rposition(|column| column.optional) {
            Some(index) => shown.remove(index),
            None => break,
        };
    }
    shown
}

/// Faixa de informações entre dois fios, com colunas iguais separadas por fios
/// verticais: rótulo em captionStrong, valor de 17 px e a linha de apoio.
fn info_strip(ui: &mut egui::Ui, columns: &[StatColumn]) {
    let colors = design::palette(ui.ctx());
    let (rect, _) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), INFO_STRIP_HEIGHT),
        egui::Sense::hover(),
    );
    ui.painter().hline(
        rect.x_range(),
        rect.top(),
        egui::Stroke::new(1.0, colors.separator),
    );
    ui.painter().hline(
        rect.x_range(),
        rect.bottom() - 1.0,
        egui::Stroke::new(1.0, colors.separator),
    );
    let columns = fitted_columns(columns, rect.width());
    let width = rect.width() / columns.len().max(1) as f32;
    let inner = (width - STAT_SIDE_PADDING * 2.0).max(1.0);
    for (index, column) in columns.iter().enumerate() {
        let left = rect.left() + width * index as f32;
        if index > 0 {
            ui.painter().vline(
                left,
                rect.y_range(),
                egui::Stroke::new(1.0, colors.separator),
            );
        }
        let x = left + STAT_SIDE_PADDING;
        let top = rect.top() + 1.0 + 14.0;
        stat_line(
            ui,
            ui.id().with((index, "label")),
            x,
            top,
            13.0,
            inner,
            &column.label.to_uppercase(),
            design::font(design::TextRole::CaptionStrong),
            colors.tertiary,
            None,
        );
        stat_line(
            ui,
            ui.id().with((index, "value")),
            x,
            top + 17.0,
            22.0,
            inner,
            &column.value,
            design::semibold_font(17.0),
            colors.secondary,
            Some(11.0),
        );
        stat_line(
            ui,
            ui.id().with((index, "sub")),
            x,
            top + 41.0,
            14.0,
            inner,
            &column.sub,
            design::font(design::TextRole::Caption),
            colors.secondary,
            // A linha de apoio encolhe até 10 px antes de ser cortada.
            Some(10.0),
        );
    }
}

/// Texto centralizado numa faixa de linha de altura fixa, com reticências e,
/// quando `min_size` é pedido, com a fonte encolhida até o texto caber; abaixo
/// do tamanho mínimo o valor é cortado e a dica mostra o texto inteiro.
#[allow(clippy::too_many_arguments)]
fn stat_line(
    ui: &egui::Ui,
    id: egui::Id,
    left: f32,
    top: f32,
    line_height: f32,
    width: f32,
    text: &str,
    mut font: egui::FontId,
    color: Color32,
    min_size: Option<f32>,
) {
    if text.is_empty() {
        return;
    }
    let original = text;
    let fits = |text: &str, font: &egui::FontId| {
        ui.painter()
            .layout_no_wrap(text.to_owned(), font.clone(), color)
            .size()
            .x
            <= width
    };
    let mut text = original.to_owned();
    let mut elided = false;
    if let Some(min) = min_size {
        while font.size > min && !fits(&text, &font) {
            font.size -= 0.5;
        }
        if !fits(&text, &font) {
            text = elide(ui, &text, font.clone(), width);
            elided = true;
        }
    }
    let mut job = egui::text::LayoutJob::default();
    job.append(
        &text,
        0.0,
        egui::text::TextFormat {
            font_id: font,
            color,
            ..Default::default()
        },
    );
    job.wrap = egui::text::TextWrapping {
        max_width: width,
        max_rows: 1,
        break_anywhere: true,
        overflow_character: Some('…'),
    };
    let galley = ui.painter().layout_job(job);
    let size = galley.size();
    let x = left + (width - size.x).max(0.0) * 0.5;
    let y = top + (line_height - size.y) * 0.5;
    ui.painter().galley(egui::pos2(x, y), galley, color);
    if elided {
        let line = egui::Rect::from_min_size(egui::pos2(x, y), size);
        ui.interact(line, id, egui::Sense::hover())
            .on_hover_text(original);
    }
}

/// Título de uma seção do corpo de uma página, com a caixa de linha de 24 px
/// do protótipo para os blocos seguintes caírem sempre na mesma altura.
fn section_title(ui: &mut egui::Ui, title: &str) {
    let colors = design::palette(ui.ctx());
    let width = ui.available_width();
    let job = row_text(
        title,
        design::font(design::TextRole::Title2),
        colors.text,
        24.0,
        1,
        width,
    );
    ui.add(
        egui::Label::new(egui::WidgetText::Galley(ui.painter().layout_job(job))).selectable(false),
    );
}

/// Valor de uma linha da coluna de informação, com a caixa de linha de 18 px
/// do protótipo e quebra nos espaços.
fn info_value(ui: &mut egui::Ui, text: &str, font: egui::FontId) {
    let colors = design::palette(ui.ctx());
    let width = ui.available_width();
    let job = row_text(text, font, colors.text, 18.0, usize::MAX, width);
    ui.add(
        egui::Label::new(egui::WidgetText::Galley(ui.painter().layout_job(job))).selectable(true),
    );
}

/// Ação de um menu de contexto, em linha de 28 px e com a cor do tom.
fn action_menu_row(ui: &mut egui::Ui, label: &str, color: Color32) -> egui::Response {
    let colors = design::palette(ui.ctx());
    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 28.0), egui::Sense::click());
    let fill = if response.hovered() {
        colors.control_hover
    } else {
        Color32::TRANSPARENT
    };
    ui.painter().rect_filled(rect, 8.0, fill);
    ui.painter().text(
        rect.left_center() + egui::vec2(12.0, 0.0),
        egui::Align2::LEFT_CENTER,
        label,
        design::font(design::TextRole::Body),
        color,
    );
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label));
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Selo de dependência opcional já instalada: risco verde e rótulo.
fn dependency_installed(ui: &mut egui::Ui, label: &str) {
    let colors = design::palette(ui.ctx());
    let galley = ui.painter().layout_no_wrap(
        label.to_owned(),
        design::font(design::TextRole::Callout),
        colors.green_text,
    );
    let (rect, _) = ui.allocate_exact_size(
        egui::vec2(17.0 + galley.size().x, 24.0),
        egui::Sense::hover(),
    );
    design::line_icon_in(
        ui.painter(),
        egui::Rect::from_center_size(
            egui::pos2(rect.left() + 6.5, rect.center().y),
            egui::Vec2::splat(13.0),
        ),
        design::NavIcon::Check,
        colors.green_text,
    );
    ui.painter().galley(
        egui::pos2(rect.left() + 17.0, rect.center().y - galley.size().y * 0.5),
        galley,
        colors.green_text,
    );
}

/// Valor monoespaçado que quebra linha, para nomes de pacotes e comandos.
fn mono_value(ui: &mut egui::Ui, text: &str) {
    info_value(ui, text, design::font(design::TextRole::Mono));
}

/// Linha da coluna de informação: rótulo em caption sobre o valor, com o fio
/// separador do protótipo entre as linhas.
fn info_row(ui: &mut egui::Ui, key: &str, last: bool, add: impl FnOnce(&mut egui::Ui)) {
    let colors = design::palette(ui.ctx());
    let width = ui.available_width();
    let block = ui.vertical(|ui| {
        ui.set_width(width);
        ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
        ui.add_space(8.0);
        let (key_rect, _) = ui.allocate_exact_size(egui::vec2(width, 14.0), egui::Sense::hover());
        let galley = ui.painter().layout_no_wrap(
            key.to_owned(),
            design::font(design::TextRole::Caption),
            colors.secondary,
        );
        ui.painter().galley(
            egui::pos2(key_rect.left(), key_rect.center().y - galley.size().y * 0.5),
            galley,
            colors.secondary,
        );
        ui.add_space(1.0);
        add(ui);
        ui.add_space(8.0);
    });
    let rect = block.response.rect;
    if !last {
        ui.painter().hline(
            rect.x_range(),
            rect.bottom(),
            egui::Stroke::new(1.0, colors.separator),
        );
    }
}

/// Encurta `text` com reticências até caber em `width`.
fn elide(ui: &egui::Ui, text: &str, font: egui::FontId, width: f32) -> String {
    let measure = |candidate: &str| {
        ui.painter()
            .layout_no_wrap(candidate.to_owned(), font.clone(), Color32::PLACEHOLDER)
            .size()
            .x
    };
    if measure(text) <= width {
        return text.to_owned();
    }
    let mut shortened: Vec<char> = text.chars().collect();
    while !shortened.is_empty() {
        shortened.pop();
        let mut candidate: String = shortened.iter().collect();
        candidate.push('…');
        if measure(&candidate) <= width {
            return candidate;
        }
    }
    String::new()
}

/// Data de construção em ano, mês e dia. Aceita a data ISO e o formato do
/// pacman, `Tue 21 Nov 2023`.
fn parse_build_date(raw: &str) -> Option<(i64, u32, u32)> {
    if let Some(date) = i18n::parse_iso_date(raw) {
        return Some(date);
    }
    let (mut day, mut month, mut year) = (None, None, None);
    for token in raw.split_whitespace() {
        let word = token.trim_end_matches('.');
        if let Some(found) =
            (1..=12u32).find(|month| Lang::En.month_name(*month).eq_ignore_ascii_case(word))
        {
            month = Some(found);
            continue;
        }
        let Ok(number) = word.parse::<u32>() else {
            continue;
        };
        match word.len() {
            4 => year = Some(i64::from(number)),
            1 | 2 => day = Some(number),
            _ => {}
        }
    }
    match (year, month, day) {
        (Some(year), Some(month), Some(day)) if (1..=31).contains(&day) => Some((year, month, day)),
        _ => None,
    }
}

/// Avisos do AUR abaixo da faixa de informações: pacotes da comunidade sem
/// revisão oficial e, quando existirem, os sinalizadores do AUR.
fn aur_notice_card(ui: &mut egui::Ui, aur: Option<&AurInfo>, s: &i18n::Strings) {
    design::callout(ui, design::Notice::Warning, s.aur_warning_notice);
    let Some(aur) = aur else {
        return;
    };
    if aur.out_of_date.is_some() {
        ui.add_space(8.0);
        design::callout(ui, design::Notice::Warning, s.aur_out_of_date_warning);
    }
    if aur.maintainer.is_none() {
        ui.add_space(8.0);
        design::callout(ui, design::Notice::Warning, s.aur_orphan_warning);
    }
}
const HEADER_HEIGHT: f32 = 52.0;
/// Altura da linha do título de seção, o lineHeight do title2.
const SECTION_HEADER_HEIGHT: f32 = 24.0;
/// Altura de uma ficha de categoria, igual à das cápsulas.
const CHIP_HEIGHT: f32 = 28.0;
const TILE_HEIGHT: f32 = 76.0;
const TILE_GAP: f32 = 24.0;
/// Caixa da cápsula de um tile, alinhada à direita.
const TILE_ACTION_WIDTH: f32 = 160.0;
const SEARCH_ROW_HEIGHT: f32 = 60.0;
/// Espaço reservado à direita das linhas de resultado: versão, cápsula e a
/// ficha da fila, que só aparece no hover.
const SEARCH_ROW_ACTIONS: f32 = 160.0;
/// Espaço reservado na linha do nome para a etiqueta de origem.
const SEARCH_ROW_TAG: f32 = 84.0;
/// Título grande à esquerda, subtítulo e ações alinhadas à direita.
fn page_header(
    ui: &mut egui::Ui,
    title: &str,
    subtitle: &str,
    actions: impl FnOnce(&mut egui::Ui),
) -> egui::Rect {
    let colors = design::palette(ui.ctx());
    let (rect, _) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), HEADER_HEIGHT),
        egui::Sense::hover(),
    );
    let mut text = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect)
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    text.spacing_mut().item_spacing.y = 2.0;
    text.add(egui::Label::new(design::text(design::TextRole::LargeTitle, title)).selectable(false));
    // A Inter precisa de 2 px a mais para o subtítulo cair na linha do protótipo.
    text.add_space(2.0);
    text.add(
        egui::Label::new(
            RichText::new(subtitle)
                .size(design::TextRole::Body.size())
                .color(colors.secondary),
        )
        .truncate()
        .selectable(false),
    );
    // As ações ficam numa caixa de 32 px alinhada ao topo do título.
    let actions_rect =
        egui::Rect::from_min_max(rect.min, egui::pos2(rect.right(), rect.top() + 32.0));
    let mut actions_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(actions_rect)
            .layout(egui::Layout::right_to_left(egui::Align::Center)),
    );
    actions_ui.spacing_mut().item_spacing.x = 8.0;
    actions(&mut actions_ui);
    // O espaçamento entre itens entra antes do próximo widget: desconta-o
    // para o bloco seguinte começar 20 px abaixo do cabeçalho, como no protótipo.
    ui.add_space((20.0 - ui.spacing().item_spacing.y).max(0.0));
    rect
}
fn centered_loader(ui: &mut egui::Ui) -> egui::Rect {
    let rect = ui.available_rect_before_wrap();
    let target = egui::Rect::from_center_size(rect.center(), egui::vec2(24.0, 24.0));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(target));
    child.add(egui::Spinner::new().size(24.0)).rect
}
fn update_key(package: &Package) -> String {
    let source = match &package.source {
        Source::Official(repo) => format!("official:{repo}"),
        Source::Aur => "aur".into(),
        Source::Local => "local".into(),
    };
    format!("{}:{source}", package.name)
}
// Keep each group's first search position and preserve the order of its sources.
fn package_groups(packages: &[Package], indices: &[usize]) -> Vec<Vec<usize>> {
    let mut positions = HashMap::new();
    let mut groups: Vec<Vec<usize>> = Vec::new();
    for &index in indices {
        let position = *positions
            .entry(packages[index].name.as_str())
            .or_insert_with(|| {
                groups.push(Vec::new());
                groups.len() - 1
            });
        groups[position].push(index);
    }
    groups
}
/// Lays out the text of a package row, eliding it with an ellipsis once it no
/// longer fits in `max_rows` lines of `line_height` pixels each.
fn row_text(
    text: &str,
    font: egui::FontId,
    color: Color32,
    line_height: f32,
    max_rows: usize,
    max_width: f32,
) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    job.append(
        text,
        0.0,
        egui::text::TextFormat {
            font_id: font,
            color,
            line_height: Some(line_height),
            ..Default::default()
        },
    );
    job.wrap = egui::text::TextWrapping {
        max_width,
        max_rows,
        break_anywhere: max_rows == 1,
        overflow_character: Some('…'),
    };
    job
}
/// Draws an already laid out line, keeping `text` as its hover tooltip.
fn row_text_line(
    ui: &mut egui::Ui,
    salt: impl egui::AsIdSalt,
    origin: egui::Pos2,
    galley: std::sync::Arc<egui::Galley>,
    text: &str,
) {
    let mut line_ui = ui.new_child(
        egui::UiBuilder::new()
            .id_salt(salt)
            .max_rect(egui::Rect::from_min_size(origin, galley.size())),
    );
    line_ui
        .add(egui::Label::new(egui::WidgetText::Galley(galley)).selectable(false))
        .on_hover_text(text);
}
/// Colunas do mosaico: 3 a partir de 900 px de largura útil e 2 abaixo disso,
/// como no protótipo. Em janelas estreitas, uma coluna evita tiles apertados.
fn columns(width: f32) -> usize {
    if width >= 900.0 {
        3
    } else if width >= 520.0 {
        2
    } else {
        1
    }
}
fn display_name(package: &Package) -> &str {
    &package.display_name
}
fn tagline(package: &Package) -> &str {
    &package.description
}
fn category_indices(catalog: &catalog::Catalog, category: Option<&str>) -> Vec<usize> {
    catalog
        .packages
        .iter()
        .enumerate()
        .filter(|(_, package)| {
            category.is_none_or(|id| {
                catalog.metadata.get(&package.name).is_some_and(|metadata| {
                    metadata.categories.iter().any(|category| category == id)
                })
            })
        })
        .map(|(index, _)| index)
        .collect()
}
fn related_indices(catalog: &catalog::Catalog, name: &str) -> Vec<usize> {
    let Some(metadata) = catalog.metadata.get(name) else {
        return Vec::new();
    };
    catalog
        .packages
        .iter()
        .enumerate()
        .filter(|(_, package)| {
            package.name != name
                && catalog
                    .metadata
                    .get(&package.name)
                    .is_some_and(|candidate| {
                        candidate.categories.iter().any(|category| {
                            catalog::CATEGORY_DEFINITIONS
                                .iter()
                                .any(|definition| definition.id == category)
                                && metadata.categories.contains(category)
                        })
                    })
        })
        .take(6)
        .map(|(index, _)| index)
        .collect()
}
fn source_label(source: &Source, s: &i18n::Strings) -> String {
    match source {
        Source::Official(repo) => format!("{} · {repo}", s.source_official),
        Source::Aur => s.source_aur.into(),
        Source::Local => s.source_external.into(),
    }
}
fn fixtures() -> Vec<Package> {
    let packages: Vec<Package> = [
        (
            "firefox",
            "Firefox",
            "Navegue na web com privacidade e extensões.",
            true,
            false,
        ),
        (
            "vlc",
            "VLC",
            "Reproduza seus vídeos, músicas e transmissões.",
            true,
            false,
        ),
        (
            "gimp",
            "GIMP",
            "Edite fotografias e crie imagens.",
            false,
            false,
        ),
        (
            "blender",
            "Blender",
            "Modele, anime e renderize cenas em 3D.",
            false,
            false,
        ),
        (
            "visual-studio-code-bin",
            "Visual Studio Code",
            "Editor de código com extensões e depuração.",
            false,
            true,
        ),
        (
            "spotify",
            "Spotify",
            "Música e podcasts em streaming.",
            false,
            true,
        ),
        (
            "inkscape",
            "Inkscape",
            "Desenhe ilustrações e gráficos vetoriais.",
            false,
            false,
        ),
        (
            "glibc",
            "GNU C Library",
            "Biblioteca básica do sistema.",
            true,
            false,
        ),
        (
            "brave-bin",
            "Brave",
            "Navegue com bloqueio de anúncios e rastreadores.",
            true,
            true,
        ),
        (
            "onlyoffice-bin",
            "ONLYOFFICE",
            "Edite textos, planilhas e apresentações.",
            true,
            true,
        ),
    ]
    .into_iter()
    .map(|(name, display, description, installed, aur)| Package {
        name: name.into(),
        display_name: display.into(),
        version: "1.0.2".into(),
        description: description.into(),
        source: if aur {
            Source::Aur
        } else {
            Source::Official("extra".into())
        },
        installed_version: installed.then(|| "1.0.1".into()),
        is_app: name != "glibc",
        icon_path: pacmanager::icons::resolve_app_icon(name),
        aur_popularity: aur.then_some(AurPopularity {
            popularity: 1.42,
            votes: 980,
        }),
        desktop_file: (installed && name != "glibc").then(|| format!("{name}.desktop")),
    })
    .collect();
    packages
}
fn demo_capabilities() -> Capabilities {
    Capabilities {
        pacman: true,
        yay: true,
        paru: true,
        checkupdates: true,
        paccache: true,
        terminal: true,
        aur_helpers: vec!["yay".into(), "paru".into()],
        terminals: vec!["kitty".into(), "foot".into()],
    }
}
/// A prévia não herda o que o usuário leu, deixou aberto ou escolheu para a
/// máquina (terminal e auxiliar do AUR), para abrir igual em qualquer máquina e
/// não mostrar a configuração real do usuário.
fn discard_user_config(config: &mut config::Config) {
    config.news_read.clear();
    config.maintenance_open.clear();
    config.terminal = None;
    config.aur_helper = None;
}
fn theme_preference(setting: config::ThemeSetting) -> egui::ThemePreference {
    match setting {
        config::ThemeSetting::Light => egui::ThemePreference::Light,
        config::ThemeSetting::Dark => egui::ThemePreference::Dark,
        config::ThemeSetting::System => egui::ThemePreference::System,
    }
}
/// Small heading that separates the groups inside a popup menu.
/// Linha de 40 px do popover de ajustes: rótulo à esquerda, controle de 168 px
/// à direita e o fio separador do protótipo.
fn settings_field(ui: &mut egui::Ui, label: &str, add: impl FnOnce(&mut egui::Ui)) {
    let colors = design::palette(ui.ctx());
    let (rect, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 40.0), egui::Sense::hover());
    ui.painter().text(
        egui::pos2(rect.left() + 12.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        design::font(design::TextRole::Body),
        colors.text,
    );
    let mut control = ui.new_child(
        egui::UiBuilder::new()
            .id_salt(("settings_field", label))
            .max_rect(egui::Rect::from_min_max(
                egui::pos2(rect.right() - 180.0, rect.top() + 8.0),
                egui::pos2(rect.right() - 12.0, rect.bottom() - 8.0),
            ))
            .layout(egui::Layout::right_to_left(egui::Align::Center)),
    );
    add(&mut control);
    ui.painter().rect_filled(
        egui::Rect::from_min_size(
            egui::pos2(rect.left(), rect.bottom() - 1.0),
            egui::vec2(rect.width(), 1.0),
        ),
        0.0,
        colors.separator,
    );
}

/// Última linha do popover de ajustes: valor à direita, chevron e menu próprio.
fn settings_menu_row(ui: &mut egui::Ui, label: &str, value: &str) -> egui::Response {
    let colors = design::palette(ui.ctx());
    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 40.0), egui::Sense::click());
    let hover =
        ui.ctx()
            .animate_bool_with_time(response.id.with("hover"), response.hovered(), 0.12);
    if hover > 0.0 {
        ui.painter().rect_filled(
            rect,
            0.0,
            colors.sheet.lerp_to_gamma(colors.control_hover, hover),
        );
    }
    ui.painter().text(
        egui::pos2(rect.left() + 12.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        design::font(design::TextRole::Body),
        colors.text,
    );
    ui.painter().text(
        egui::pos2(rect.right() - 28.0, rect.center().y),
        egui::Align2::RIGHT_CENTER,
        value,
        design::font(design::TextRole::Body),
        colors.secondary,
    );
    design::line_icon_in(
        ui.painter(),
        Rect::from_center_size(
            egui::pos2(rect.right() - 18.0, rect.center().y),
            egui::vec2(12.0, 12.0),
        ),
        design::NavIcon::ChevronDown,
        colors.secondary,
    );
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label));
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// One list inside the queue review modal, with an icon and remove button per package.
/// Bloco da fila: rótulo do grupo e as linhas dos pacotes num grupo recuado.
fn queue_section(ui: &mut egui::Ui, title: &str, packages: &mut Vec<Package>, s: &i18n::Strings) {
    if packages.is_empty() {
        return;
    }
    let colors = design::palette(ui.ctx());
    design::group_label(
        ui,
        title,
        &plural(packages.len(), s.package_one, s.package_many),
    );
    let mut dropped = None;
    design::group(ui, |ui| {
        let total = packages.len();
        for (position, package) in packages.iter().enumerate() {
            design::row(
                ui,
                ("queue_row", &package.name, position),
                44.0,
                42.0,
                position + 1 == total,
                |ui| {
                    design::app_icon_static(ui, package, 28.0);
                    let text_width = (ui.available_width() - 24.0 - APP_ROW_GAP).max(60.0);
                    ui.allocate_ui_with_layout(
                        egui::vec2(text_width, 33.0),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            ui.spacing_mut().item_spacing.y = 1.0;
                            ui.add(
                                egui::Label::new(design::headline(&package.display_name, 13.0))
                                    .truncate()
                                    .selectable(false),
                            );
                            ui.add(
                                egui::Label::new(
                                    RichText::new(format!(
                                        "{} · {}",
                                        source_label(&package.source, s),
                                        package.version
                                    ))
                                    .size(design::TextRole::Callout.size())
                                    .color(colors.secondary),
                                )
                                .truncate()
                                .selectable(false),
                            );
                        },
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if design::remove_icon_button(ui, s.remove_from_queue).clicked() {
                            dropped = Some(package.name.clone());
                        }
                    });
                },
            );
        }
    });
    ui.add_space(12.0);
    if let Some(name) = dropped {
        packages.retain(|package| package.name != name);
    }
}
/// Seção recolhível da manutenção: grupo arredondado, cabeçalho de 56 px e o
/// corpo aberto logo abaixo, com a seta girando durante a animação.
fn maintenance_section(
    ui: &mut egui::Ui,
    id: egui::Id,
    label: &str,
    open: bool,
    expandable: bool,
    header: impl FnOnce(&mut egui::Ui),
    body: impl FnOnce(&mut egui::Ui),
) -> design::Disclosure {
    let colors = design::palette(ui.ctx());
    egui::Frame::new()
        .fill(colors.group)
        .corner_radius(12)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            // O divisor precisa encostar no cabeçalho: nada de espaço entre os
            // dois. As linhas do corpo controlam o próprio espaçamento.
            ui.spacing_mut().item_spacing.y = 0.0;
            let mut state = egui::collapsing_header::CollapsingState::load_with_default_open(
                ui.ctx(),
                id.with("body"),
                open,
            );
            state.set_open(open);
            let openness = if expandable {
                state.openness(ui.ctx())
            } else {
                0.0
            };
            let (rect, response) = ui.allocate_exact_size(
                egui::vec2(ui.available_width(), MAINTENANCE_HEADER_HEIGHT),
                if expandable {
                    egui::Sense::click()
                } else {
                    egui::Sense::hover()
                },
            );
            let hover = ui.ctx().animate_bool_with_time(
                id.with("header_hover"),
                expandable && response.hovered(),
                0.12,
            );
            if hover > 0.0 {
                ui.painter().rect_filled(
                    rect,
                    egui::CornerRadius {
                        nw: 12,
                        ne: 12,
                        sw: 0,
                        se: 0,
                    },
                    colors.group.lerp_to_gamma(colors.group_hover, hover),
                );
            }
            if openness > 0.0 {
                ui.painter().rect_filled(
                    egui::Rect::from_min_max(
                        egui::pos2(rect.left() + 14.0, rect.bottom() - 1.0),
                        rect.right_bottom(),
                    ),
                    0.0,
                    colors.separator,
                );
            }
            let mut header_ui = ui.new_child(
                egui::UiBuilder::new()
                    .id_salt(id.with("header"))
                    .max_rect(egui::Rect::from_min_max(
                        egui::pos2(rect.left() + 14.0, rect.top()),
                        egui::pos2(rect.right() - 14.0, rect.bottom()),
                    ))
                    .layout(egui::Layout::left_to_right(egui::Align::Center)),
            );
            header_ui.style_mut().interaction.selectable_labels = false;
            header(&mut header_ui);
            if expandable {
                design::chevron(
                    ui.painter(),
                    egui::pos2(rect.right() - 20.5, rect.center().y),
                    10.0,
                    openness,
                    colors.tertiary,
                );
            }
            response.widget_info(|| {
                egui::WidgetInfo::selected(egui::WidgetType::CollapsingHeader, true, open, label)
            });
            design::focus_ring(ui, &response, rect, 12);
            let header = if expandable {
                response.on_hover_cursor(egui::CursorIcon::PointingHand)
            } else {
                response
            };
            let toggled = expandable && header.clicked();
            if expandable {
                state.set_open(open);
                state.show_body_unindented(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    ui.set_width(ui.available_width());
                    body(ui);
                });
            }
            design::Disclosure { toggled }
        })
        .inner
}

/// Cabeçalho de uma seção da manutenção: bloco de ícone de 28 px, título e
/// subtítulo à esquerda, o estado da seção e a seta à direita.
fn maintenance_card_header(
    ui: &mut egui::Ui,
    icon: design::NavIcon,
    tint: design::Tint,
    title: &str,
    subtitle: &str,
    status: design::Status,
    chevron: bool,
) {
    let colors = design::palette(ui.ctx());
    let status_width = maintenance_status_width(ui, &status);
    let trailing = status_width + if chevron { 25.0 } else { 0.0 };
    let block_height = text_block_height(
        ui,
        [
            (
                title.to_owned(),
                design::font(design::TextRole::Headline),
                colors.text,
            ),
            (
                subtitle.to_owned(),
                design::font(design::TextRole::Callout),
                colors.secondary,
            ),
        ],
        2.0,
    );
    ui.spacing_mut().item_spacing.x = 12.0;
    design::icon_tile(ui, icon, tint, 28.0);
    let text_width = (ui.available_width() - trailing - 12.0).max(120.0);
    text_block_cell(ui, text_width, block_height, |ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        ui.add(
            egui::Label::new(design::headline(title, 13.0))
                .truncate()
                .selectable(false),
        );
        ui.add(
            egui::Label::new(RichText::new(subtitle).size(12.0).color(colors.secondary))
                .truncate()
                .selectable(false),
        );
    });
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        if chevron {
            // Espaço reservado para a seta, que a seção desenha no cabeçalho.
            ui.allocate_space(egui::vec2(13.0, 13.0));
        }
        design::status_label(ui, status);
    });
}

/// Linha de um corpo aberto: altura mínima pedida, recuo de 54 px e separador
/// que começa no mesmo ponto do texto, como no protótipo.
fn section_row<R>(
    ui: &mut egui::Ui,
    min_height: f32,
    separator: bool,
    add: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let colors = design::palette(ui.ctx());
    if separator {
        separator_line(ui, colors.separator, MAINTENANCE_ROW_INDENT);
    }
    let width = ui.available_width();
    let top = ui.available_rect_before_wrap().min;
    let mut row = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(egui::Rect::from_min_size(
                top + egui::vec2(MAINTENANCE_ROW_INDENT, 0.0),
                egui::vec2(width - MAINTENANCE_ROW_INDENT - 14.0, min_height),
            ))
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    row.spacing_mut().item_spacing.x = 8.0;
    let result = add(&mut row);
    let height = min_height.max(row.min_rect().height());
    ui.advance_cursor_after_rect(egui::Rect::from_min_size(top, egui::vec2(width, height)));
    result
}

/// Linha de altura fixa em que todas as células compartilham o mesmo centro
/// vertical. Sem isso um filho de altura zero nasce no meio da linha e o
/// conteúdo escorre para baixo.
fn centered_row(ui: &mut egui::Ui, height: f32, add: impl FnOnce(&mut egui::Ui)) -> egui::Rect {
    let (rect, _) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), height),
        egui::Sense::hover(),
    );
    let mut row = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect)
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    add(&mut row);
    rect
}

/// Célula de largura fixa, com o conteúdo centrado na altura da linha.
fn fixed_cell(ui: &mut egui::Ui, width: f32, add: impl FnOnce(&mut egui::Ui)) {
    let height = ui.available_height();
    ui.allocate_ui_with_layout(
        egui::vec2(width, height),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.set_width(width);
            add(ui);
        },
    );
}

/// Bloco de texto de altura conhecida, alinhado no topo da célula.
fn text_block_cell(ui: &mut egui::Ui, width: f32, height: f32, add: impl FnOnce(&mut egui::Ui)) {
    ui.allocate_ui_with_layout(
        egui::vec2(width, height),
        egui::Layout::top_down(egui::Align::Min),
        |ui| {
            ui.set_width(width);
            add(ui);
        },
    );
}

/// Altura de um bloco de linhas de texto, somando o espaço entre elas.
fn text_block_height(
    ui: &egui::Ui,
    lines: impl IntoIterator<Item = (String, egui::FontId, egui::Color32)>,
    spacing: f32,
) -> f32 {
    let mut height = 0.0;
    for (index, (text, font, color)) in lines.into_iter().enumerate() {
        if index > 0 {
            height += spacing;
        }
        height += ui.painter().layout_no_wrap(text, font, color).size().y;
    }
    height
}

/// Largura que o estado do cabeçalho precisa, para o título encolher no lugar
/// de empurrá-lo para fora do cartão.
fn maintenance_status_width(ui: &egui::Ui, status: &design::Status) -> f32 {
    let (text, glyph) = match status {
        design::Status::Text(text) => (*text, 0.0),
        design::Status::Attention(text) => (*text, 13.0),
        design::Status::Success(text) => (*text, 20.0),
        design::Status::Loading(text) => (*text, 19.0),
    };
    let width = ui
        .painter()
        .layout_no_wrap(
            text.to_owned(),
            design::font(design::TextRole::Callout),
            design::palette(ui.ctx()).secondary,
        )
        .size()
        .x;
    width + glyph
}

/// Linha de 1 px na largura atual, recuada à esquerda como as listas do iOS.
fn separator_line(ui: &mut egui::Ui, color: egui::Color32, inset: f32) {
    let range = ui.available_rect_before_wrap().x_range();
    let y = ui.cursor().top();
    ui.painter().hline(
        egui::Rangef::new(range.min + inset, range.max),
        y,
        egui::Stroke::new(1.0, color),
    );
}

/// Desenha um glifo de navegação numa cor explícita, dentro de `rect`.
fn glyph_at(ui: &mut egui::Ui, rect: egui::Rect, icon: design::NavIcon, color: egui::Color32) {
    let side = rect.width().min(rect.height());
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(egui::Rect::from_center_size(
                rect.center(),
                egui::vec2(side, side),
            ))
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    child.visuals_mut().override_text_color = Some(color);
    design::line_icon(&mut child, icon, side);
}

/// Resumo do espaço recuperável: quanto é possível liberar, a barra com a
/// divisão entre cache do pacman, cache do AUR e órfãos, e a legenda.
fn reclaim_card(ui: &mut egui::Ui, amounts: [u64; 3], s: &i18n::Strings) {
    let colors = design::palette(ui.ctx());
    let total: u64 = amounts.iter().sum();
    let callout = design::font(design::TextRole::Callout);
    egui::Frame::new()
        .fill(colors.group)
        .corner_radius(12)
        .inner_margin(egui::Margin {
            left: 14,
            right: 14,
            top: 14,
            bottom: 12,
        })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 0.0;
            centered_row(ui, 17.0, |row| {
                row.add(
                    egui::Label::new(design::headline(s.maint_reclaim_title, 13.0))
                        .selectable(false),
                );
                if total == 0 {
                    return;
                }
                row.with_layout(egui::Layout::right_to_left(egui::Align::Center), |row| {
                    let job = mixed_line_job([
                        (
                            maintenance::format_bytes(total),
                            design::semibold_font(12.0),
                            colors.text,
                        ),
                        (" ".to_owned(), callout.clone(), colors.secondary),
                        (
                            s.maint_reclaim_summary.to_owned(),
                            callout.clone(),
                            colors.secondary,
                        ),
                    ]);
                    let galley = row.painter().layout_job(job);
                    let (rect, _) = row.allocate_exact_size(galley.size(), egui::Sense::hover());
                    row.painter().galley(rect.min, galley, colors.secondary);
                });
            });
            ui.add_space(8.0);
            if total == 0 {
                centered_row(ui, 16.0, |row| {
                    design::status_label(row, design::Status::Success(s.maint_reclaim_clean));
                });
                return;
            }
            let (bar, _) =
                ui.allocate_exact_size(egui::vec2(ui.available_width(), 8.0), egui::Sense::hover());
            ui.painter().rect_filled(bar, 4.0, colors.control);
            let segments = reclaim_segments(amounts, bar.width());
            let last = segments.len().saturating_sub(1);
            let mut left = bar.left();
            for (position, (index, width)) in segments.iter().enumerate() {
                let right = if position == last {
                    bar.right()
                } else {
                    left + width
                };
                let round_left = if position == 0 { 4 } else { 0 };
                let round_right = if position == last { 4 } else { 0 };
                ui.painter().rect_filled(
                    egui::Rect::from_min_max(
                        egui::pos2(left, bar.top()),
                        egui::pos2(right.max(left), bar.bottom()),
                    ),
                    egui::CornerRadius {
                        nw: round_left,
                        sw: round_left,
                        ne: round_right,
                        se: round_right,
                    },
                    reclaim_color(ui.ctx(), *index),
                );
                left = right + 2.0;
            }
            ui.add_space(8.0);
            centered_row(ui, 14.0, |row| {
                row.spacing_mut().item_spacing.x = 0.0;
                let mut first = true;
                for (index, label) in [
                    s.maint_reclaim_pacman,
                    s.maint_reclaim_aur,
                    s.maint_reclaim_orphans,
                ]
                .into_iter()
                .enumerate()
                {
                    if amounts[index] == 0 {
                        continue;
                    }
                    if !first {
                        row.add_space(16.0);
                    }
                    first = false;
                    let (dot, _) =
                        row.allocate_exact_size(egui::vec2(8.0, 8.0), egui::Sense::hover());
                    row.painter()
                        .circle_filled(dot.center(), 4.0, reclaim_color(row.ctx(), index));
                    row.add_space(5.0);
                    row.add(
                        egui::Label::new(
                            RichText::new(format!(
                                "{label} {}",
                                maintenance::format_bytes(amounts[index])
                            ))
                            .size(11.0)
                            .color(colors.secondary),
                        )
                        .selectable(false),
                    );
                }
            });
        });
}

/// Cor de cada segmento da barra: cache do pacman, cache do AUR e órfãos.
fn reclaim_color(ctx: &egui::Context, index: usize) -> egui::Color32 {
    let tint = match index {
        0 => design::Tint::Blue,
        1 => design::Tint::Orange,
        _ => design::Tint::Indigo,
    };
    design::tint_color(ctx, tint)
}

/// Larguras dos segmentos da barra, proporcionais aos valores. Segmentos com
/// valor zero ficam de fora e cada um dos outros ocupa pelo menos 4 px, com
/// 2 px entre eles.
fn reclaim_segments(amounts: [u64; 3], width: f32) -> Vec<(usize, f32)> {
    /// Folga entre dois segmentos.
    const GAP: f32 = 2.0;
    /// Largura mínima de um segmento que tenha valor.
    const MIN: f32 = 4.0;
    let mut open: Vec<usize> = (0..amounts.len())
        .filter(|index| amounts[*index] > 0)
        .collect();
    if open.is_empty() || width <= 0.0 {
        return Vec::new();
    }
    let gaps = GAP * (open.len() - 1) as f32;
    let mut available = width - gaps;
    if available < MIN * open.len() as f32 {
        // A barra não comporta os mínimos: divide em partes iguais.
        return open
            .into_iter()
            .map(|index| (index, width / amounts.len().max(1) as f32))
            .collect();
    }
    let mut widths = Vec::new();
    while !open.is_empty() {
        let total: u64 = open.iter().map(|index| amounts[*index]).sum();
        let smallest = *open
            .iter()
            .min_by_key(|index| amounts[**index])
            .unwrap_or(&open[0]);
        let share = available * amounts[smallest] as f32 / total as f32;
        if share < MIN && available >= MIN * open.len() as f32 {
            widths.push((smallest, MIN));
            available -= MIN;
            open.retain(|index| *index != smallest);
            continue;
        }
        for index in &open {
            widths.push((*index, available * amounts[*index] as f32 / total as f32));
        }
        break;
    }
    widths.sort_by_key(|(index, _)| *index);
    widths
}

/// Uma linha de texto com fonte e cor próprias para cada trecho.
fn mixed_line_job(
    parts: impl IntoIterator<Item = (String, egui::FontId, egui::Color32)>,
) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    for (text, font, color) in parts {
        job.append(
            &text,
            0.0,
            egui::TextFormat {
                font_id: font,
                color,
                ..Default::default()
            },
        );
    }
    job
}

/// Comando que o aplicativo executa para remover estes órfãos, montado pelo
/// próprio backend para não repetir a linha de comando em dois lugares.
fn orphan_remove_command(names: &[String], config: &config::Config) -> String {
    if names.is_empty() {
        return String::new();
    }
    let commands = backend::operation_commands(&Operation::RemoveOrphans(names.to_vec()), config)
        .unwrap_or_default();
    commands
        .into_iter()
        .map(|(program, args)| {
            let mut line = program;
            for arg in args {
                line.push(' ');
                line.push_str(&arg);
            }
            line
        })
        .collect::<Vec<_>>()
        .join(" && ")
}

/// Linha de ação do cache: título, explicação, o que a limpeza libera e a
/// cápsula de limpar.
fn cache_action_row(
    ui: &mut egui::Ui,
    title: &str,
    description: &str,
    frees: &str,
    enabled: bool,
    clean: &str,
) -> bool {
    let colors = design::palette(ui.ctx());
    let mut clicked = false;
    section_row(ui, MAINTENANCE_ROW_HEIGHT, true, |row| {
        let button_width = row
            .painter()
            .layout_no_wrap(clean.to_owned(), design::semibold_font(12.0), colors.text)
            .size()
            .x
            + 24.0;
        let frees_width = row
            .painter()
            .layout_no_wrap(
                frees.to_owned(),
                design::font(design::TextRole::Caption),
                colors.secondary,
            )
            .size()
            .x;
        let text_width = (row.available_width() - button_width - frees_width - 16.0).max(160.0);
        let title_height = row
            .painter()
            .layout_no_wrap(
                title.to_owned(),
                design::font(design::TextRole::Body),
                colors.text,
            )
            .size()
            .y;
        let description_height = row
            .painter()
            .layout(
                description.to_owned(),
                design::font(design::TextRole::Caption),
                colors.secondary,
                text_width,
            )
            .size()
            .y;
        let block_height = title_height + 2.0 + description_height;
        text_block_cell(row, text_width, block_height, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.add(
                egui::Label::new(RichText::new(title).size(13.0).color(colors.text))
                    .truncate()
                    .selectable(false),
            );
            ui.add(
                egui::Label::new(
                    RichText::new(description)
                        .size(11.0)
                        .color(colors.secondary),
                )
                .wrap()
                .selectable(false),
            );
        });
        row.with_layout(egui::Layout::right_to_left(egui::Align::Center), |row| {
            clicked = design::Button::new(clean)
                .small()
                .enabled(enabled)
                .show(row)
                .clicked();
            row.add(
                egui::Label::new(RichText::new(frees).size(11.0).color(colors.secondary))
                    .selectable(false),
            );
        });
    });
    clicked
}

/// Linha do histórico: hora, glifo da ação, pacote e versões à direita.
fn history_row(
    ui: &mut egui::Ui,
    entry: &maintenance::HistoryEntry,
    colors: &design::Palette,
    separator: bool,
) {
    let (icon, tint) = match entry.action {
        maintenance::HistoryAction::Installed => (design::NavIcon::Plus, design::Tint::Green),
        maintenance::HistoryAction::Upgraded => (design::NavIcon::ArrowUp, design::Tint::Blue),
        maintenance::HistoryAction::Removed => (design::NavIcon::Minus, design::Tint::Red),
    };
    let details = entry.details.replace(" -> ", " → ");
    let details_width = ui
        .painter()
        .layout_no_wrap(
            details.clone(),
            egui::FontId::monospace(11.0),
            colors.secondary,
        )
        .size()
        .x;
    section_row(ui, MAINTENANCE_ROW_HEIGHT, separator, |row| {
        fixed_cell(row, 34.0, |cell| {
            cell.add(
                egui::Label::new(
                    RichText::new(&entry.time)
                        .monospace()
                        .size(11.0)
                        .color(colors.tertiary),
                )
                .truncate()
                .selectable(false),
            );
        });
        let (rect, _) = row.allocate_exact_size(egui::vec2(16.0, 16.0), egui::Sense::hover());
        row.painter()
            .circle_filled(rect.center(), 8.0, design::tint_color(row.ctx(), tint));
        glyph_at(row, rect.shrink(3.0), icon, egui::Color32::WHITE);
        let name_width = (row.available_width() - details_width - 8.0).max(80.0);
        fixed_cell(row, name_width, |cell| {
            cell.add(
                egui::Label::new(
                    RichText::new(&entry.package)
                        .monospace()
                        .size(12.0)
                        .color(colors.text),
                )
                .truncate()
                .selectable(false),
            );
        });
        row.with_layout(egui::Layout::right_to_left(egui::Align::Center), |row| {
            row.add(
                egui::Label::new(
                    RichText::new(details)
                        .monospace()
                        .size(11.0)
                        .color(colors.secondary),
                )
                .truncate()
                .selectable(false),
            );
        });
    });
}
/// Espaço que as limpezas do cache liberam de fato, não o uso bruto dele.
fn cache_total(cache: &maintenance::CacheStats) -> u64 {
    cache.reclaimable_bytes()
}
/// Decodes a cached PNG screenshot into a texture the package page can draw.
fn decode_screenshot(
    context: &egui::Context,
    url: &str,
    bytes: &[u8],
) -> Result<egui::TextureHandle, String> {
    let image = image::load_from_memory(bytes).map_err(|error| error.to_string())?;
    let image = image.to_rgba8();
    let size = [image.width() as usize, image.height() as usize];
    let pixels = image.into_raw();
    let color = egui::ColorImage::from_rgba_unmultiplied(size, &pixels);
    Ok(context.load_texture(
        format!("screenshot:{url}"),
        color,
        egui::TextureOptions::LINEAR,
    ))
}
/// The official package named `name`, so an optional dependency is never
/// installed through a made up repository.
fn resolve_official(query: &str, name: &str) -> Option<Package> {
    let (packages, _) = backend::search_with_warnings(query, false).ok()?;
    packages
        .into_iter()
        .find(|package| package.name == name && matches!(package.source, Source::Official(_)))
}
fn demo_package(name: &str) -> Package {
    Package {
        name: name.into(),
        display_name: name.into(),
        version: "1.0.0".into(),
        description: String::new(),
        source: Source::Official("extra".into()),
        installed_version: None,
        is_app: false,
        icon_path: pacmanager::icons::resolve_app_icon(name),
        aur_popularity: None,
        desktop_file: None,
    }
}
/// Realistic details for `--demo`, including an orphaned out of date AUR
/// package so the security context can be reviewed.
/// Comentários fictícios da prévia: um fixado, um com comando para copiar e um
/// editado, para a seção aparecer inteira sem consultar o AUR.
fn demo_comments() -> Vec<aur_comments::AurComment> {
    fn plain(text: &str) -> news::NewsSpan {
        news::NewsSpan {
            text: text.into(),
            ..news::NewsSpan::default()
        }
    }
    vec![
        aur_comments::AurComment {
            id: 1_050_001,
            author: "demo".into(),
            date: "2026-03-08 18:12 (UTC)".into(),
            edited: false,
            pinned: true,
            body: vec![
                news::NewsBlock::Paragraph(vec![plain(
                    "Before reporting a build failure, rebuild the package with the \
                     current toolchain. Most reports are a stale build directory.",
                )]),
                news::NewsBlock::Paragraph(vec![plain(
                    "Support happens in the upstream tracker, not here.",
                )]),
            ],
        },
        aur_comments::AurComment {
            id: 1_050_002,
            author: "marina".into(),
            date: "2026-03-12 09:41 (UTC)".into(),
            edited: false,
            pinned: false,
            body: vec![
                news::NewsBlock::Paragraph(vec![plain(
                    "The build failed after the last update of the dependencies. \
                     Cleaning the cache solved it:",
                )]),
                news::NewsBlock::Code("yay -Sc && yay -Syu".into()),
            ],
        },
        aur_comments::AurComment {
            id: 1_050_003,
            author: "tiago".into(),
            date: "2026-03-15 21:03 (UTC)".into(),
            edited: true,
            pinned: false,
            body: vec![news::NewsBlock::Paragraph(vec![plain(
                "Works fine on a clean install, including the command line tools.",
            )])],
        },
    ]
}

fn demo_details(package: &Package) -> PackageDetails {
    let mut details = PackageDetails {
        download_size: Some("12.4 MiB".into()),
        installed_size: Some("48.7 MiB".into()),
        licenses: vec!["GPL-3.0-or-later".into()],
        url: None,
        packager: Some("Arch Linux <arch@example.org>".into()),
        build_date: Some("2025-05-14".into()),
        depends_on: vec!["glibc".into(), "gtk3".into(), "harfbuzz".into()],
        optional_deps: vec![
            OptionalDep {
                package: "vlc".into(),
                description: "Reprodução de mídia integrada".into(),
                installed: true,
            },
            OptionalDep {
                package: "gimp".into(),
                description: "Ações de edição de imagem".into(),
                installed: false,
            },
        ],
        required_by: vec!["gimp-plugin-gmic".into(), "darktable".into()],
        aur: None,
    };
    if package.source == Source::Aur {
        let orphan = package.name == "spotify";
        details.packager = None;
        details.build_date = None;
        details.download_size = None;
        details.licenses = vec!["MIT".into()];
        details.required_by.clear();
        details.aur = Some(AurInfo {
            pkgbase: package.name.clone(),
            maintainer: (!orphan).then(|| "demo".into()),
            out_of_date: orphan.then_some(1_746_000_000),
            last_modified: Some(1_743_000_000),
            num_votes: if orphan { 2_140 } else { 980 },
            popularity: if orphan { 2.31 } else { 1.42 },
        });
    }
    details
}

#[cfg(test)]
mod tests {
    use super::*;
    fn id_diagnostics(shape: &egui::Shape) -> bool {
        match shape {
            egui::Shape::Text(text) => {
                text.galley.job.text.contains("First use of")
                    || text.galley.job.text.contains("Second use of")
            }
            egui::Shape::Vec(shapes) => shapes.iter().any(id_diagnostics),
            _ => false,
        }
    }
    fn demo() -> Store {
        let mut store = Store::state(true);
        store.capabilities = Some(demo_capabilities());
        store
    }
    #[test]
    fn repository_expansion_animates_height_in_both_directions() {
        let ctx = egui::Context::default();
        design::install(&ctx);
        for theme in [egui::Theme::Dark, egui::Theme::Light] {
            ctx.style_mut_of(theme, |style| style.animation_time = 0.2);
        }
        let mut store = demo();
        let mut first = fixtures().remove(0);
        first.icon_path = None;
        let mut second = first.clone();
        second.source = Source::Official("cachyos-extra-v3".into());
        let packages = [first, second];
        let render = |store: &mut Store, time| {
            let mut height = 0.0;
            let mut output = ctx.run_ui(
                egui::RawInput {
                    time: Some(time),
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(800.0, 600.0),
                    )),
                    ..Default::default()
                },
                |ui| {
                    store.package_repository_group(ui, &packages);
                    height = ui.min_rect().height();
                },
            );
            output.textures_delta.clear();
            assert!(!output.shapes.iter().any(|s| id_diagnostics(&s.shape)));
            height
        };
        let closed = render(&mut store, 0.0);
        store.expanded_packages.insert(packages[0].name.clone());
        render(&mut store, 0.1);
        let opening = render(&mut store, 0.15);
        let opened = render(&mut store, 0.4);
        assert!(
            closed < opening && opening < opened,
            "{closed} < {opening} < {opened}"
        );
        store.expanded_packages.clear();
        render(&mut store, 0.45);
        let closing = render(&mut store, 0.5);
        let reclosed = render(&mut store, 0.8);
        assert!(reclosed < closing && closing < opened);
        assert_eq!(closed, reclosed);
    }
    #[test]
    fn hovering_the_action_highlights_the_entire_row() {
        let ctx = egui::Context::default();
        design::install(&ctx);
        let mut store = demo();
        let mut package = fixtures().remove(0);
        package.icon_path = None;
        let rect = egui::Rect::from_min_size(egui::pos2(20.0, 20.0), egui::vec2(650.0, 80.0));
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(800.0, 600.0),
                )),
                events: vec![egui::Event::PointerMoved(egui::pos2(
                    rect.right() - 44.0,
                    rect.center().y,
                ))],
                ..Default::default()
            },
            |ui| {
                let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect));
                store.package_row(&mut child, &package, true);
            },
        );
        output.textures_delta.clear();
        let color = design::palette(&ctx).row_hover;
        assert!(output.shapes.iter().any(|s| matches!(&s.shape,
            egui::Shape::Rect(shape) if shape.rect == rect && shape.fill == color)));
    }
    #[test]
    fn same_name_rows_have_unique_ids_per_source() {
        let ctx = egui::Context::default();
        design::install(&ctx);
        let mut store = demo();
        let mut package = fixtures().remove(0);
        package.icon_path = None;
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            for source in [
                Source::Official("extra".into()),
                Source::Official("cachyos-extra-v3".into()),
                Source::Aur,
            ] {
                package.source = source;
                store.package_row(ui, &package, true);
            }
        });
        output.textures_delta.clear();
        assert!(!output.shapes.iter().any(|s| id_diagnostics(&s.shape)));
    }
    #[test]
    fn groups_preserve_relevance_source_order_and_filters() {
        let mut packages = fixtures();
        packages.truncate(2);
        let mut duplicate = packages[0].clone();
        duplicate.source = Source::Official("cachyos-extra-v3".into());
        packages.push(duplicate.clone());
        duplicate.source = Source::Aur;
        packages.push(duplicate);
        assert_eq!(
            package_groups(&packages, &[0, 1, 2, 3]),
            vec![vec![0, 2, 3], vec![1]]
        );
        assert_eq!(
            package_groups(&packages, &[2, 1, 0]),
            vec![vec![2, 0], vec![1]]
        );
        assert_eq!(package_groups(&packages, &[1, 3]), vec![vec![1], vec![3]]);
    }
    #[test]
    fn repository_group_expands_selects_source_and_collapses_without_id_conflicts() {
        let ctx = egui::Context::default();
        design::install(&ctx);
        let mut store = demo();
        let mut first = fixtures().remove(0);
        first.installed_version = None;
        first.icon_path = None;
        first.source = Source::Official("cachyos-extra-v3".into());
        let mut second = first.clone();
        second.source = Source::Official("extra".into());
        let packages = [first, second];
        let render = |store: &mut Store, events| {
            let mut targets = Vec::new();
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(800.0, 600.0),
                    )),
                    events,
                    ..Default::default()
                },
                |ui| {
                    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(
                        egui::Rect::from_min_size(egui::pos2(20.0, 20.0), egui::vec2(650.0, 500.0)),
                    ));
                    child.spacing_mut().item_spacing.y = 6.0;
                    targets.push(child.next_widget_position() + egui::vec2(100.0, 40.0));
                    store.package_group_row(&mut child, &packages[0], 2);
                    if store.expanded_packages.contains(&packages[0].name) {
                        for package in &packages {
                            child.indent(("repository_option", update_key(package)), |ui| {
                                targets.push(
                                    ui.next_widget_position()
                                        + egui::vec2(ui.available_width() - 44.0, 40.0),
                                );
                                store.package_row(ui, package, true);
                            });
                        }
                    }
                },
            );
            output.textures_delta.clear();
            assert!(!output.shapes.iter().any(|s| id_diagnostics(&s.shape)));
            targets
        };
        let click = |store: &mut Store, pos| {
            for pressed in [true, false] {
                render(
                    store,
                    vec![
                        egui::Event::PointerMoved(pos),
                        egui::Event::PointerButton {
                            pos,
                            button: egui::PointerButton::Primary,
                            pressed,
                            modifiers: egui::Modifiers::NONE,
                        },
                    ],
                );
            }
        };
        let targets = render(&mut store, vec![]);
        assert_eq!(targets.len(), 1);
        click(&mut store, targets[0]);
        assert!(store.expanded_packages.contains(&packages[0].name));
        assert!(store.selected.is_none());
        assert!(store.confirm.is_none());
        let targets = render(&mut store, vec![]);
        assert_eq!(targets.len(), 3);
        click(&mut store, targets[2]);
        match store.confirm.take().unwrap() {
            Operation::Install(package) => {
                assert_eq!(package.source, Source::Official("extra".into()))
            }
            _ => panic!("expected install for the chosen repository"),
        }
        click(&mut store, targets[0]);
        assert!(!store.expanded_packages.contains(&packages[0].name));
        assert_eq!(render(&mut store, vec![]).len(), 1);
    }
    #[test]
    fn explore_repeated_apps_do_not_clash_widget_ids() {
        fn diagnostics(shape: &egui::Shape) -> bool {
            match shape {
                egui::Shape::Text(text) => {
                    text.galley.job.text.contains("First use of")
                        || text.galley.job.text.contains("Second use of")
                }
                egui::Shape::Vec(shapes) => shapes.iter().any(diagnostics),
                _ => false,
            }
        }
        let ctx = egui::Context::default();
        design::install(&ctx);
        let mut store = demo();
        store.catalog = catalog::demo(
            store
                .demo_packages
                .iter()
                .filter(|p| p.is_app && p.source != Source::Aur)
                .cloned()
                .collect(),
        );
        for package in &mut store.catalog.packages {
            package.icon_path = None;
        }
        for height in [760.0, 2200.0] {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1100.0, height),
                    )),
                    ..Default::default()
                },
                |ui| {
                    store.explore(ui);
                },
            );
            output.textures_delta.clear();
            assert!(
                !output.shapes.iter().any(|shape| diagnostics(&shape.shape)),
                "explore emitted duplicate widget ID diagnostics"
            );
        }
    }
    #[test]
    fn package_rows_keep_geometry_and_click_body_for_long_labels() {
        for width in [514.0, 814.0, 1214.0] {
            let mut bounds = Vec::new();
            for long in [false, true] {
                let ctx = egui::Context::default();
                design::install(&ctx);
                let mut store = demo();
                let mut package = store.demo_packages[0].clone();
                if long {
                    package.display_name =
                        "A very long application name that must truncate".repeat(5);
                    package.description =
                        "A description that must remain on a single line".repeat(8);
                    package.name = "uncurated".into();
                }
                package.icon_path = None;
                let mut row = egui::Rect::NOTHING;
                let mut initial_output = ctx.run_ui(egui::RawInput::default(), |ui| {
                    let rect =
                        egui::Rect::from_min_size(egui::pos2(20.0, 20.0), egui::vec2(width, 80.0));
                    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect));
                    store.package_row(&mut child, &package, true);
                    row = child.min_rect();
                });
                initial_output.textures_delta.clear();
                bounds.push(row);
                let mut output = ctx.run_ui(
                    egui::RawInput {
                        events: vec![egui::Event::PointerMoved(
                            row.left_center() + egui::vec2(80.0, 0.0),
                        )],
                        ..Default::default()
                    },
                    |ui| {
                        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(
                            egui::Rect::from_min_size(
                                egui::pos2(20.0, 20.0),
                                egui::vec2(width, 80.0),
                            ),
                        ));
                        store.package_row(&mut child, &package, true);
                    },
                );
                output.textures_delta.clear();
                assert_eq!(
                    output.platform_output.cursor_icon,
                    egui::CursorIcon::PointingHand
                );
            }
            assert_eq!(bounds[0], bounds[1]);
            assert_eq!(bounds[0].height(), 80.0);
            assert_eq!(bounds[0].width(), width);
        }
    }
    /// A linha instalada mede 60 px: o corpo abre a página e a cápsula da
    /// direita pede a operação, sem abrir o pacote.
    #[test]
    fn installed_rows_stand_sixty_tall_and_split_row_from_capsule() {
        let ctx = egui::Context::default();
        design::install(&ctx);
        let mut store = demo();
        store.tab = Tab::Installed;
        // A cápsula de atualizar só existe no AUR: é o único lugar com uma
        // atualização por pacote.
        let mut package = store.demo_packages[5].clone();
        package.installed_version = Some("0.9".into());
        package.desktop_file = Some("spotify.desktop".into());
        store.updates = vec![package.clone()];
        store.reindex_updates();
        let frame = |store: &mut Store, events: Vec<egui::Event>| -> egui::Rect {
            let mut row = egui::Rect::NOTHING;
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(800.0, 600.0),
                    )),
                    events,
                    ..Default::default()
                },
                |ui| {
                    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(
                        egui::Rect::from_min_size(egui::pos2(20.0, 20.0), egui::vec2(700.0, 60.0)),
                    ));
                    store.app_row(&mut child, &package, true, AppRowKind::Installed, 0.0);
                    row = child.min_rect();
                },
            );
            output.textures_delta.clear();
            row
        };
        let row = frame(&mut store, vec![]);
        assert_eq!(row.height(), APP_ROW_HEIGHT);
        let click = |store: &mut Store, pos: egui::Pos2| {
            for pressed in [true, false] {
                frame(
                    store,
                    vec![
                        egui::Event::PointerMoved(pos),
                        egui::Event::PointerButton {
                            pos,
                            button: egui::PointerButton::Primary,
                            pressed,
                            modifiers: egui::Modifiers::NONE,
                        },
                    ],
                );
            }
        };
        click(&mut store, row.left_center() + egui::vec2(160.0, 0.0));
        assert_eq!(
            store
                .selected
                .as_ref()
                .map(|selected| selected.name.clone()),
            Some(package.name.clone()),
            "the row body opens the app page"
        );
        assert!(store.confirm.is_none());
        store.selected = None;
        click(&mut store, row.right_center() - egui::vec2(30.0, 0.0));
        assert!(
            matches!(store.confirm, Some(Operation::Update(_))),
            "the capsule asks for the update"
        );
        assert!(store.selected.is_none());
    }

    /// O botão de opções do cabeçalho abre o popover com o interruptor de
    /// pacotes do sistema.
    #[test]
    fn installed_view_options_open_the_system_packages_switch() {
        let ctx = egui::Context::default();
        design::install(&ctx);
        let mut store = demo();
        store.tab = Tab::Installed;
        store.installed = store
            .demo_packages
            .iter()
            .filter(|package| package.installed_version.is_some())
            .cloned()
            .collect();
        let (texts, _) = render_positions(&ctx, vec![], |ui| store.installed_page(ui));
        let switch = store.s().system_packages_toggle;
        assert!(!shows(&texts, switch), "closed until asked: {texts:?}");
        let target = egui::pos2(740.0, 26.0);
        for pressed in [true, false] {
            render_positions(
                &ctx,
                vec![
                    egui::Event::PointerMoved(target),
                    egui::Event::PointerButton {
                        pos: target,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
                |ui| store.installed_page(ui),
            );
        }
        let (texts, _) = render_positions(&ctx, vec![], |ui| store.installed_page(ui));
        assert!(
            shows(&texts, switch),
            "the switch lives in the popover: {texts:?}"
        );
    }

    /// A cápsula prefere a atualização, depois abrir o aplicativo e só então
    /// remover, que é a única ação destrutiva. Nos repositórios oficiais não há
    /// atualização por pacote, então a cápsula cai para a ação seguinte.
    #[test]
    fn installed_row_actions_prefer_update_then_open_then_remove() {
        let mut store = demo();
        let mut aur = store.demo_packages[5].clone();
        aur.installed_version = Some("0.9".into());
        store.updates = vec![aur.clone()];
        store.reindex_updates();
        let updated = store.row_action(&aur, AppRowKind::Installed);
        let updated = updated.expect("every row has an action");
        assert!(matches!(
            updated.kind,
            RowActionKind::Ask(operation) if matches!(*operation, Operation::Update(_))
        ));
        assert!(updated.button == design::ButtonKind::Secondary);

        store.updates = vec![store.demo_packages[1].clone()];
        store.reindex_updates();
        let official = store.row_action(&store.demo_packages[1], AppRowKind::Installed);
        let official = official.expect("an installed app still has an action");
        assert!(
            !matches!(
                official.kind,
                RowActionKind::Ask(ref operation) if matches!(**operation, Operation::Update(_))
            ),
            "official packages update with the system"
        );
        assert!(
            store
                .row_action(&store.demo_packages[1], AppRowKind::Update)
                .is_none(),
            "the update row explains instead of offering a button"
        );

        let mut installed = store.demo_packages[7].clone();
        assert!(installed.installed_version.is_some());
        installed.desktop_file = Some("glibc.desktop".into());
        let opened = store
            .row_action(&installed, AppRowKind::Installed)
            .expect("every row has an action");
        assert!(matches!(opened.kind, RowActionKind::Launch(_)));
        assert_eq!(opened.label, store.s().open);
        assert!(opened.button == design::ButtonKind::Neutral);

        let removed = store
            .row_action(&store.demo_packages[7], AppRowKind::Installed)
            .expect("every row has an action");
        assert!(matches!(
            removed.kind,
            RowActionKind::Ask(operation) if matches!(*operation, Operation::Remove(_))
        ));
        assert!(removed.button == design::ButtonKind::Destructive);
    }

    #[test]
    fn grid_tiles_wrap_the_tagline_while_list_rows_keep_one_line() {
        fn galleys(shape: &egui::Shape, out: &mut Vec<std::sync::Arc<egui::Galley>>) {
            match shape {
                egui::Shape::Text(text) => out.push(text.galley.clone()),
                egui::Shape::Vec(shapes) => {
                    for shape in shapes {
                        galleys(shape, out);
                    }
                }
                _ => {}
            }
        }
        let ctx = egui::Context::default();
        design::install(&ctx);
        let mut store = demo();
        let mut package = store.demo_packages[0].clone();
        package.icon_path = None;
        package.name = "uncurated".into();
        package.description =
            "Navegue na web com privacidade, bloqueio de rastreadores e traducao integrada".into();
        let tagline_of = |store: &mut Store, tile: bool, width: f32| {
            let height = if tile { TILE_HEIGHT } else { 80.0 };
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(800.0, 600.0),
                    )),
                    ..Default::default()
                },
                |ui| {
                    let rect = egui::Rect::from_min_size(
                        egui::pos2(20.0, 20.0),
                        egui::vec2(width, height),
                    );
                    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect));
                    if tile {
                        store.package_tile(&mut child, &package, true);
                    } else {
                        store.package_row(&mut child, &package, true);
                    }
                },
            );
            output.textures_delta.clear();
            let mut found = Vec::new();
            for shape in &output.shapes {
                galleys(&shape.shape, &mut found);
            }
            found
                .into_iter()
                .find(|galley| galley.job.text == package.description)
                .expect("the tagline is rendered")
        };
        let tile = tagline_of(&mut store, true, 340.0);
        assert_eq!(tile.rows.len(), 2, "a grid tile wraps the tagline");
        assert!(tile.elided, "the second line still elides the rest");
        let row = tagline_of(&mut store, false, 650.0);
        assert_eq!(row.rows.len(), 1, "a list row keeps a single line");
        assert!(row.elided, "the single line is truncated");
    }
    #[test]
    fn explore_tiles_follow_the_prototype_grid_in_two_and_three_columns() {
        use eframe::App;
        // 3 colunas a partir de 900 px de largura útil e 2 abaixo disso.
        assert_eq!(columns(899.0), 2);
        assert_eq!(columns(900.0), 3);
        let ctx = egui::Context::default();
        design::install(&ctx);
        let separators = |width: f32| -> Vec<egui::Rect> {
            let mut store = demo();
            store.catalog = catalog::demo(
                store
                    .demo_packages
                    .iter()
                    .filter(|p| p.is_app && p.source != Source::Aur)
                    .cloned()
                    .collect(),
            );
            for package in &mut store.catalog.packages {
                package.icon_path = None;
            }
            let mut frame = eframe::Frame::_new_kittest();
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(width, 900.0),
                    )),
                    ..Default::default()
                },
                |ui| store.ui(ui, &mut frame),
            );
            output.textures_delta.clear();
            let color = design::palette(&ctx).separator;
            fn collect(shape: &egui::Shape, color: egui::Color32, out: &mut Vec<egui::Rect>) {
                match shape {
                    egui::Shape::Rect(rect) if rect.fill == color && rect.rect.height() == 1.0 => {
                        out.push(rect.rect);
                    }
                    egui::Shape::Vec(shapes) => {
                        for shape in shapes {
                            collect(shape, color, out);
                        }
                    }
                    _ => {}
                }
            }
            let mut found = Vec::new();
            for clipped in &output.shapes {
                collect(&clipped.shape, color, &mut found);
            }
            found
                .into_iter()
                .filter(|rect| rect.left() > 300.0)
                .collect()
        };
        // 1100x760: duas colunas de 390 com 24 px entre elas; o fio separador
        // começa na coluna do texto e a linha do tile tem 76 px.
        let two = separators(1100.0);
        assert_eq!(
            two[0],
            egui::Rect::from_min_max(egui::pos2(324.0, 209.0), egui::pos2(654.0, 210.0))
        );
        assert_eq!(two[1].left(), 738.0);
        assert_eq!(two[1].right(), 1068.0);
        // 1400x900: três colunas de 352, a última fechando na borda do conteúdo.
        let three = separators(1400.0);
        assert_eq!(three.len(), 3);
        assert_eq!(three[0].right(), 616.0);
        assert_eq!(three[1].left(), 700.0);
        assert_eq!(three[2].right(), 1368.0);
    }
    #[test]
    fn search_results_use_sixty_pixel_rows_with_source_tags() {
        use eframe::App;
        let ctx = egui::Context::default();
        design::install(&ctx);
        let colors = design::palette(&ctx);
        let render = |query: &str| {
            let mut store = demo();
            store.tab = Tab::Explore;
            store.aur = true;
            store.query = query.into();
            store.search();
            let mut frame = eframe::Frame::_new_kittest();
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1100.0, 760.0),
                    )),
                    ..Default::default()
                },
                |ui| store.ui(ui, &mut frame),
            );
            output.textures_delta.clear();
            let mut positions = Vec::new();
            let mut fills = Vec::new();
            fn walk(
                shape: &egui::Shape,
                positions: &mut Vec<(String, egui::Rect)>,
                fills: &mut Vec<(egui::Color32, egui::Rect)>,
            ) {
                match shape {
                    egui::Shape::Text(_) => text_positions(shape, positions),
                    egui::Shape::Rect(rect) => fills.push((rect.fill, rect.rect)),
                    egui::Shape::Vec(shapes) => {
                        for shape in shapes {
                            walk(shape, positions, fills);
                        }
                    }
                    _ => {}
                }
            }
            for clipped in &output.shapes {
                walk(&clipped.shape, &mut positions, &mut fills);
            }
            (positions, fills)
        };
        let text = |needle: &str, positions: &[(String, egui::Rect)]| {
            positions
                .iter()
                .find(|(text, rect)| text == needle && rect.left() > 200.0)
                .unwrap_or_else(|| panic!("missing {needle:?}"))
                .1
        };
        let (positions, fills) = render("firefox");
        // Linha de 60 px na lista agrupada, com o texto a 62 px do grupo.
        let group = fills
            .iter()
            .find(|(fill, rect)| *fill == colors.group && rect.left() > 200.0)
            .map(|(_, rect)| *rect)
            .expect("the results are drawn on a grouped list");
        assert_eq!(group.height(), SEARCH_ROW_HEIGHT);
        assert_eq!(group.left(), 264.0);
        assert_eq!(group.right(), 1068.0);
        let name = text("Firefox", &positions);
        assert_eq!(name.left(), 326.0);
        assert_eq!(name.height(), 17.0);
        // A etiqueta do repositório fica 8 px à direita do nome, com 6 px de
        // recuo interno da própria etiqueta.
        let repo = text("EXTRA", &positions);
        assert_eq!(repo.left(), name.right() + 8.0 + 6.0);
        assert!(fills.iter().any(|(fill, rect)| *fill == colors.control
            && rect.height() == 16.0
            && rect.contains(repo.center())));
        // A versão em mono fica à direita da linha, antes da cápsula.
        assert!(text("1.0.2", &positions).left() > 900.0);
        // O AUR continua laranja, marcado como comunidade sem revisão.
        let (positions, fills) = render("spotify");
        let aur = text("AUR", &positions);
        assert!(fills.iter().any(|(fill, rect)| *fill == colors.orange_soft
            && rect.height() == 16.0
            && rect.contains(aur.center())));
    }
    #[test]
    fn search_repository_group_expands_and_picks_the_chosen_source() {
        let ctx = egui::Context::default();
        design::install(&ctx);
        let mut store = demo();
        let mut first = fixtures().remove(0);
        first.installed_version = None;
        first.icon_path = None;
        first.source = Source::Official("cachyos-extra-v3".into());
        let mut second = first.clone();
        second.source = Source::Official("extra".into());
        let packages = [first, second];
        let mut clock = 0.0;
        let render = |store: &mut Store, clock: &mut f64, events| {
            let mut height = 0.0;
            let mut output = ctx.run_ui(
                egui::RawInput {
                    time: Some(*clock),
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(800.0, 600.0),
                    )),
                    events,
                    ..Default::default()
                },
                |ui| {
                    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(
                        egui::Rect::from_min_size(egui::pos2(20.0, 20.0), egui::vec2(650.0, 500.0)),
                    ));
                    design::group(&mut child, |ui| {
                        store.search_result_group(ui, &packages, true);
                    });
                    height = child.min_rect().height();
                },
            );
            output.textures_delta.clear();
            assert!(!output.shapes.iter().any(|s| id_diagnostics(&s.shape)));
            height
        };
        let click = |store: &mut Store, clock: &mut f64, pos| {
            for pressed in [true, false] {
                *clock += 0.05;
                render(
                    store,
                    clock,
                    vec![
                        egui::Event::PointerMoved(pos),
                        egui::Event::PointerButton {
                            pos,
                            button: egui::PointerButton::Primary,
                            pressed,
                            modifiers: egui::Modifiers::NONE,
                        },
                    ],
                );
            }
        };
        // The expansion animates, so the rows only appear once it finishes.
        let settle = |store: &mut Store, clock: &mut f64| {
            let mut height = 0.0;
            for _ in 0..6 {
                *clock += 0.05;
                height = render(store, clock, vec![]);
            }
            height
        };
        let header = egui::pos2(120.0, 50.0);
        assert_eq!(render(&mut store, &mut clock, vec![]), 60.0);
        click(&mut store, &mut clock, header);
        assert!(store.expanded_packages.contains(&packages[0].name));
        assert_eq!(
            settle(&mut store, &mut clock),
            180.0,
            "the two repositories are listed below the header"
        );
        // The second repository is the third 60 px row of the group.
        click(&mut store, &mut clock, egui::pos2(120.0, 170.0));
        assert_eq!(
            store
                .selected
                .as_ref()
                .map(|package| package.source.clone()),
            Some(Source::Official("extra".into()))
        );
        click(&mut store, &mut clock, header);
        assert!(!store.expanded_packages.contains(&packages[0].name));
        assert_eq!(settle(&mut store, &mut clock), 60.0);
    }
    #[test]
    fn categories_and_suggestions_follow_metadata_membership() {
        let store = demo();
        let catalog = catalog::demo(
            store
                .demo_packages
                .into_iter()
                .filter(|p| p.is_app && p.source != Source::Aur)
                .collect(),
        );
        let graphics = category_indices(&catalog, Some("Graphics"));
        assert!(!graphics.is_empty());
        assert!(graphics.iter().all(|&index| {
            catalog.metadata[&catalog.packages[index].name]
                .categories
                .iter()
                .any(|id| id == "Graphics")
        }));
        assert!(category_indices(&catalog, Some("unknown")).is_empty());
        let related = related_indices(&catalog, "gimp");
        assert!(!related.is_empty());
        assert!(related.iter().all(|&index| {
            let name = &catalog.packages[index].name;
            name != "gimp" && name != "firefox" && name != "vlc"
        }));
        assert!(related_indices(&catalog, "unknown").is_empty());
        assert!(related_indices(&catalog, "firefox").is_empty());
    }
    #[test]
    fn category_filters_accept_new_packages_from_metadata() {
        let mut package = fixtures().remove(0);
        package.name = "new-appstream-package".into();
        let mut catalog = catalog::Catalog::default();
        catalog.metadata.insert(
            package.name.clone(),
            catalog::AppMetadata {
                categories: vec!["Science".into()],
                ..Default::default()
            },
        );
        catalog.packages.push(package);
        assert_eq!(category_indices(&catalog, Some("Science")), vec![0]);
        assert!(category_indices(&catalog, Some("Network")).is_empty());
        assert_eq!(category_indices(&catalog, None), vec![0]);
        catalog.metadata.clear();
        assert!(category_indices(&catalog, Some("Science")).is_empty());
    }
    #[test]
    fn suggestions_do_not_match_toolkit_categories() {
        let mut packages = fixtures();
        packages.truncate(2);
        let mut catalog = catalog::Catalog {
            packages,
            ..Default::default()
        };
        catalog.metadata.insert(
            "firefox".into(),
            catalog::AppMetadata {
                categories: vec!["Qt".into(), "Network".into()],
                ..Default::default()
            },
        );
        catalog.metadata.insert(
            "vlc".into(),
            catalog::AppMetadata {
                categories: vec!["Qt".into(), "Graphics".into()],
                ..Default::default()
            },
        );
        assert!(related_indices(&catalog, "firefox").is_empty());
        catalog
            .metadata
            .get_mut("vlc")
            .unwrap()
            .categories
            .push("Network".into());
        assert_eq!(related_indices(&catalog, "firefox"), vec![1]);
    }
    #[test]
    fn window_chrome_follows_the_prototype_columns() {
        use eframe::App;
        let mut store = demo();
        let ctx = egui::Context::default();
        design::install(&ctx);
        let mut frame = eframe::Frame::_new_kittest();
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1100.0, 760.0),
                )),
                ..Default::default()
            },
            |ui| store.ui(ui, &mut frame),
        );
        output.textures_delta.clear();
        let mut positions = Vec::new();
        for clipped in &output.shapes {
            text_positions(&clipped.shape, &mut positions);
        }
        let rect = |needle: &str| {
            positions
                .iter()
                .find(|(text, _)| text == needle)
                .unwrap_or_else(|| panic!("missing {needle:?}"))
                .1
        };
        // Barra lateral: 8 px de recuo, 10 px de margem e 6 px no bloco da marca.
        assert_eq!(rect("PacManager").left(), 50.0);
        assert_eq!(rect("PacManager").top(), 27.0);
        // Linhas de navegação: ícone em 16 e rótulo em 32 px dentro da linha.
        assert_eq!(rect("Categories").left(), 50.0);
        assert_eq!(rect("Settings").left(), 50.0);
        // Coluna de conteúdo: começa em 232 com 32 px de recuo e 28 px no topo.
        let title = positions
            .iter()
            .find(|(text, rect)| text == "Explore" && rect.left() > 200.0)
            .expect("page title is drawn in the content column")
            .1;
        assert_eq!(title.left(), 264.0);
        assert_eq!(title.top(), 28.0);
    }

    #[test]
    fn keyboard_shortcuts_switch_pages_reload_and_open_settings() {
        let mut store = demo();
        let ctx = egui::Context::default();
        design::install(&ctx);
        let mut frame = eframe::Frame::_new_kittest();
        let press = |store: &mut Store, frame: &mut eframe::Frame, key: egui::Key| {
            use eframe::App;
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1100.0, 760.0),
                    )),
                    events: vec![egui::Event::Key {
                        key,
                        physical_key: None,
                        pressed: true,
                        repeat: false,
                        modifiers: egui::Modifiers::COMMAND,
                    }],
                    ..Default::default()
                },
                |ui| store.ui(ui, frame),
            );
            output.textures_delta.clear();
            let mut texts = Vec::new();
            for clipped in &output.shapes {
                collect_text(&clipped.shape, &mut texts);
            }
            texts
        };
        press(&mut store, &mut frame, egui::Key::Num2);
        assert_eq!(store.tab, Tab::Categories);
        press(&mut store, &mut frame, egui::Key::Num4);
        assert_eq!(store.tab, Tab::Updates);
        press(&mut store, &mut frame, egui::Key::Num5);
        assert_eq!(store.tab, Tab::News);
        // Ctrl+R recarrega a página atual; na prévia isso não chama o backend.
        press(&mut store, &mut frame, egui::Key::R);
        assert_eq!(store.toast_text(), Some(store.s().status_demo_noop));
        // Ctrl+, abre o popover de ajustes.
        store.tab = Tab::Explore;
        press(&mut store, &mut frame, egui::Key::Comma);
        // A primeira passagem só mede o popover; o conteúdo aparece no frame seguinte.
        let texts = press(&mut store, &mut frame, egui::Key::Tab);
        assert!(shows(&texts, "Terminal"), "the settings popover is open");
    }

    /// O aviso de status fica sobre o rodapé da coluna de conteúdo, some
    /// sozinho depois de 4 s e só a falha espera o usuário fechá-lo.
    #[test]
    fn status_toast_floats_over_the_content_column_and_outlives_only_errors() {
        use eframe::App as _;
        let ctx = egui::Context::default();
        design::install(&ctx);
        let mut store = demo();
        store.lang = Lang::PtBr;
        let mut frame = eframe::Frame::_new_kittest();
        let mut render = |store: &mut Store, time: f64| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    time: Some(time),
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1100.0, 760.0),
                    )),
                    ..Default::default()
                },
                |ui| store.ui(ui, &mut frame),
            );
            output.textures_delta.clear();
            let mut texts = Vec::new();
            for clipped in &output.shapes {
                let mut positions = Vec::new();
                text_positions(&clipped.shape, &mut positions);
                texts.extend(positions);
            }
            texts
        };
        let toast_rect = |texts: &[(String, egui::Rect)], text: &str| -> Option<egui::Rect> {
            texts
                .iter()
                .find(|(drawn, _)| drawn == text)
                .map(|(_, rect)| *rect)
        };
        store.open_demo_toast("done");
        // A primeira passagem só mede a área, como nos popovers.
        render(&mut store, 1.0);
        let texts = render(&mut store, 1.2);
        let done = toast_rect(&texts, "Concluído").expect("the toast text is drawn");
        let content = (264.0 + 1100.0 - 32.0) * 0.5;
        assert!(
            (done.center().x - content).abs() < 60.0,
            "the toast sits over the content column, not the sidebar: {:?}",
            done
        );
        assert!(
            done.top() > 760.0 - 24.0 - 44.0,
            "the toast hugs the bottom of the window: {done:?}"
        );
        assert!(
            toast_rect(&render(&mut store, 4.5), "Concluído").is_some(),
            "the success toast stays for four seconds"
        );
        assert!(
            toast_rect(&render(&mut store, 5.5), "Concluído").is_none(),
            "the success toast dismisses itself"
        );
        store.open_demo_toast("failed");
        assert!(
            toast_rect(&render(&mut store, 6.0), "Falhou").is_some(),
            "a failure waits until the user closes it"
        );
        assert!(
            toast_rect(&render(&mut store, 40.0), "Falhou").is_some(),
            "a failure outlives the four seconds of the other toasts"
        );
        store.open_demo_toast("running");
        assert!(
            toast_rect(&render(&mut store, 60.0), "Executando no terminal").is_some(),
            "a running operation keeps its toast"
        );
    }

    #[test]
    fn headers_share_geometry_and_loaders_center_in_remaining_area() {
        for width in [360.0, 800.0, 1200.0] {
            let mut baseline = None;
            for title in [
                "Explorar",
                "Resultados da busca",
                "Instalados",
                "Atualizações",
                "Categorias",
            ] {
                let ctx = egui::Context::default();
                design::install(&ctx);
                let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                    let bounds =
                        egui::Rect::from_min_size(egui::pos2(30.0, 40.0), egui::vec2(width, 500.0));
                    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(bounds));
                    let header = page_header(&mut child, title, "subtítulo", |_| {});
                    assert_eq!(header.width(), width);
                    assert_eq!(header.height(), HEADER_HEIGHT);
                    assert_eq!(header.left(), bounds.left());
                    if let Some(previous) = baseline {
                        assert_eq!(header, previous);
                    }
                    baseline = Some(header);
                    let available = child.available_rect_before_wrap();
                    let loading = centered_loader(&mut child);
                    assert_eq!(loading.center(), available.center());
                    assert_eq!(loading.size(), egui::vec2(24.0, 24.0));
                    assert!(loading.top() > header.bottom());
                });
                output.textures_delta.clear();
            }
        }
    }
    #[test]
    fn search_ranking_uses_catalog_in_either_completion_order() {
        for catalog_first in [false, true] {
            let mut store = demo();
            store.query = "obs".into();
            let mut packages = fixtures();
            packages.truncate(2);
            for (p, name) in packages.iter_mut().zip(["obs-alpha", "obs-studio"]) {
                p.name = name.into();
                p.display_name = name.into();
                p.is_app = true;
            }
            let mut catalog = catalog::Catalog::default();
            catalog.package_popularity.insert("obs-studio".into(), 20.0);
            let catalog_message = Message::Catalog(Ok(catalog));
            let search_message = Message::Search(store.search_id, Ok((packages, None)));
            let messages = if catalog_first {
                [catalog_message, search_message]
            } else {
                [search_message, catalog_message]
            };
            for message in messages {
                store.sender.send(message).unwrap();
                store.receive();
            }
            assert_eq!(store.results[0].name, "obs-studio");
        }
    }
    #[test]
    fn typing_debounces_search_and_invalidates_stale_responses() {
        let ctx = egui::Context::default();
        let mut store = demo();
        let now = Instant::now();
        store.query = "fire".into();
        store.open_demo_package("firefox");
        assert!(store.selected.is_some());
        store.schedule_search(&ctx, now);
        assert!(store.selected.is_none());
        let stale_id = store.search_id;
        store.dispatch_due_search(now + Duration::from_millis(349));
        assert!(store.results.is_empty());
        assert!(store.search_due.is_some());
        store.query = "gimp".into();
        store.schedule_search(&ctx, now + Duration::from_millis(100));
        store
            .sender
            .send(Message::Search(
                stale_id,
                Ok((vec![fixtures().remove(0)], None)),
            ))
            .unwrap();
        store.receive();
        assert!(store.results.is_empty());
        store.dispatch_due_search(now + Duration::from_millis(449));
        assert!(store.results.is_empty());
        store.dispatch_due_search(now + Duration::from_millis(450));
        assert_eq!(store.results.len(), 1);
        assert_eq!(store.results[0].name, "gimp");
        assert!(store.search_due.is_none());
        store.query = "vlc".into();
        store.schedule_search(&ctx, now);
        store.search();
        assert_eq!(store.results[0].name, "vlc");
        assert!(store.search_due.is_none());
        store.query.clear();
        store.schedule_search(&ctx, now);
        assert!(store.search_due.is_none());
        assert!(store.results.is_empty());
        store.query = "fire".into();
        store.schedule_search(&ctx, now);
        store.tab = Tab::Installed;
        store.open_demo_package("gimp");
        store.dispatch_due_search(now + Duration::from_millis(350));
        assert!(store.search_due.is_none());
        assert!(store.results.is_empty());
        assert_eq!(store.selected.as_ref().unwrap().name, "gimp");
    }
    #[test]
    fn package_page_preserves_list_filters() {
        let mut store = demo();
        store.tab = Tab::Installed;
        store.query = "fire".into();
        store.all = true;
        store.aur = true;
        store.open_demo_package("firefox");
        assert!(store.selected.is_some());
        store.close_package();
        assert!(store.selected.is_none());
        assert!(store.tab == Tab::Installed);
        assert_eq!(store.query, "fire");
        assert!(store.all && store.aur);
    }
    #[test]
    fn confirmations_name_the_action_and_flag_destructive_ones() {
        let package = fixtures().remove(0);
        let remove = confirmation(&Operation::Remove(package.clone()), &i18n::PT_BR);
        assert_eq!(remove.action, "Remover");
        assert!(remove.tone == design::Tone::Danger);
        let mut aur = package.clone();
        aur.source = Source::Aur;
        assert!(
            confirmation(&Operation::Install(aur), &i18n::PT_BR)
                .note
                .is_some()
        );
        assert!(
            confirmation(&Operation::Install(package.clone()), &i18n::PT_BR)
                .note
                .is_none()
        );
        assert!(
            confirmation(&Operation::Update(package), &i18n::PT_BR)
                .note
                .is_some()
        );
        assert_eq!(
            confirmation(&Operation::Upgrade, &i18n::PT_BR).action,
            "Atualizar tudo"
        );
        assert_eq!(plural(1, "item", "itens"), "1 item");
        assert_eq!(plural(3, "item", "itens"), "3 itens");
    }
    #[test]
    fn demo_confirmation_picks_the_primary_action() {
        let mut store = demo();
        store.open_demo_confirmation();
        assert!(matches!(store.confirm.take(), Some(Operation::Upgrade)));
        store.open_demo_package("gimp");
        store.open_demo_confirmation();
        assert!(matches!(store.confirm.take(), Some(Operation::Install(_))));
    }
    #[test]
    fn demo_update_never_dispatches_backend() {
        let mut store = demo();
        let mut package = store.demo_packages[5].clone();
        package.installed_version = Some("0.9".into());
        store.updates = vec![package.clone()];
        store.reindex_updates();
        store.execute(Operation::Update(package));
        assert!(!store.running);
        assert!(store.receiver.try_recv().is_err());
        assert_eq!(store.toast_text(), Some(store.s().status_demo_noop));
    }
    /// Atualizar um único pacote só é oferecido para o AUR: nos repositórios
    /// oficiais a atualização é a do sistema.
    #[test]
    fn single_updates_follow_the_source_and_the_capabilities() {
        let mut store = demo();
        let mut aur = store.demo_packages[5].clone();
        aur.installed_version = Some("0.9".into());
        let update = Operation::Update(aur.clone());
        assert!(store.allowed(&update));
        store.capabilities.as_mut().unwrap().yay = false;
        store.capabilities.as_mut().unwrap().paru = false;
        assert!(!store.allowed(&update), "the AUR needs a helper");
        store.capabilities = Some(demo_capabilities());
        store.capabilities.as_mut().unwrap().aur_helpers.clear();

        let mut official = store.demo_packages[0].clone();
        official.installed_version = Some("1.0.1".into());
        assert!(!store.allowed(&Operation::Update(official)));
        assert!(
            store.single_update(&store.demo_packages[0]).is_none(),
            "an official package has no update of its own"
        );
        assert!(store.allowed(&Operation::Upgrade));

        store.running = true;
        assert!(!store.allowed(&update));
        store.running = false;
        store.capabilities.as_mut().unwrap().terminal = false;
        assert!(!store.allowed(&update));
        store.capabilities.as_mut().unwrap().terminal = true;
        store.capabilities.as_mut().unwrap().pacman = false;
        assert!(!store.allowed(&Operation::Upgrade));
        store.capabilities.as_mut().unwrap().pacman = true;
        store.execute(update);
        assert!(!store.running);
        assert!(store.receiver.try_recv().is_err());
        assert_eq!(store.toast_text(), Some(store.s().status_demo_noop));
    }
    fn collect_text(shape: &egui::Shape, out: &mut Vec<String>) {
        match shape {
            egui::Shape::Text(text) => out.push(text.galley.job.text.clone()),
            egui::Shape::Vec(shapes) => {
                for shape in shapes {
                    collect_text(shape, out);
                }
            }
            _ => {}
        }
    }
    fn render(ctx: &egui::Context, run: impl FnMut(&mut egui::Ui)) -> Vec<String> {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1100.0, 2600.0),
                )),
                ..Default::default()
            },
            run,
        );
        output.textures_delta.clear();
        let mut texts = Vec::new();
        for clipped in &output.shapes {
            collect_text(&clipped.shape, &mut texts);
        }
        texts
    }
    fn shows(texts: &[String], needle: &str) -> bool {
        texts.iter().any(|text| text.contains(needle))
    }

    /// Makes disclosure bodies open in a single frame, as after the animation.
    fn instant_animations(ctx: &egui::Context) {
        for theme in [egui::Theme::Dark, egui::Theme::Light] {
            ctx.style_mut_of(theme, |style| style.animation_time = 0.0);
        }
    }

    fn text_positions(shape: &egui::Shape, out: &mut Vec<(String, egui::Rect)>) {
        match shape {
            egui::Shape::Text(text) => out.push((
                text.galley.job.text.clone(),
                egui::Rect::from_min_size(text.pos, text.galley.size()),
            )),
            egui::Shape::Vec(shapes) => {
                for shape in shapes {
                    text_positions(shape, out);
                }
            }
            _ => {}
        }
    }
    /// Renders inside a fixed empty area and returns every text with its rect.
    fn render_positions(
        ctx: &egui::Context,
        events: Vec<egui::Event>,
        run: impl FnOnce(&mut egui::Ui),
    ) -> (Vec<String>, Vec<(String, egui::Rect)>) {
        let mut run = Some(run);
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(900.0, 1400.0),
                )),
                events,
                ..Default::default()
            },
            |ui| {
                let mut child = ui.new_child(egui::UiBuilder::new().max_rect(
                    egui::Rect::from_min_size(egui::pos2(10.0, 10.0), egui::vec2(780.0, 1300.0)),
                ));
                if let Some(run) = run.take() {
                    run(&mut child);
                }
            },
        );
        output.textures_delta.clear();
        let mut texts = Vec::new();
        let mut positions = Vec::new();
        for clipped in &output.shapes {
            collect_text(&clipped.shape, &mut texts);
            text_positions(&clipped.shape, &mut positions);
        }
        (texts, positions)
    }
    /// Center of the first drawn text that contains `needle`.
    fn text_center(positions: &[(String, egui::Rect)], needle: &str) -> egui::Pos2 {
        positions
            .iter()
            .find(|(text, _)| text.contains(needle))
            .unwrap_or_else(|| panic!("missing {needle:?} in {positions:?}"))
            .1
            .center()
    }
    /// Renders `run` inside the content column of a window of `size`, like the
    /// app does, and returns every text with its rect in window coordinates.
    fn render_content(
        ctx: &egui::Context,
        size: egui::Vec2,
        events: Vec<egui::Event>,
        run: impl FnOnce(&mut egui::Ui),
    ) -> (Vec<String>, Vec<(String, egui::Rect)>) {
        let mut run = Some(run);
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                events,
                ..Default::default()
            },
            |ui| {
                // Mesma coluna de conteúdo de `App::ui`: 264 do topo da
                // janela, 28 embaixo do topo e 32 nas outras margens.
                let content = egui::Rect::from_min_max(
                    egui::pos2(264.0, 28.0),
                    egui::pos2(size.x - 32.0, size.y - 32.0),
                );
                let mut child = ui.new_child(
                    egui::UiBuilder::new()
                        .id_salt("content")
                        .max_rect(content)
                        .layout(egui::Layout::top_down(egui::Align::Min)),
                );
                if let Some(run) = run.take() {
                    run(&mut child);
                }
            },
        );
        output.textures_delta.clear();
        let mut texts = Vec::new();
        let mut positions = Vec::new();
        for clipped in &output.shapes {
            collect_text(&clipped.shape, &mut texts);
            text_positions(&clipped.shape, &mut positions);
        }
        (texts, positions)
    }

    #[test]
    fn opening_news_keeps_the_search_text_unless_it_hides_the_item() {
        let mut store = demo();
        store.news = news::demo();
        let link = store.news.items[0].link.clone();
        store.query = "pacman".into();
        store.open_news(&link);
        assert_eq!(store.tab, Tab::News);
        assert_eq!(store.query, "pacman", "a matching filter is kept");
        store.tab = Tab::Explore;
        store.query = "gimp".into();
        store.open_news(&link);
        assert!(
            store.query.is_empty(),
            "a filter that hides the item is cleared"
        );
        assert_eq!(store.news_selected.as_deref(), Some(link.as_str()));
    }
    #[test]
    fn news_page_shows_errors_warnings_and_drops_stale_scroll_requests() {
        let ctx = egui::Context::default();
        design::install(&ctx);
        let mut store = demo();
        store.lang = Lang::En;
        store.news = news::demo();
        store.news.warning = Some("Using an old cache".into());
        store.error = Some("Could not open the link".into());
        let target = store.news.items[1].link.clone();
        store.news_scroll_to = Some(target);
        // The filter hides the target, so its card is never drawn.
        store.query = "pacman".into();
        let texts = render(&ctx, |ui| store.news_page(ui));
        assert!(shows(&texts, "Could not open the link"), "{texts:?}");
        assert!(shows(&texts, "Using an old cache"), "{texts:?}");
        assert!(
            store.news_scroll_to.is_none(),
            "the request lives one frame"
        );
    }
    #[test]
    fn a_one_run_language_override_is_never_written_by_other_saves() {
        let mut store = demo();
        store.saved_language = LangPreference::PtBr;
        store.config.language = LangPreference::PtBr;
        // `--lang en` applies the language for this run only.
        store.apply_language(LangPreference::En, false);
        assert_eq!(store.lang, Lang::En);
        store.config.maintenance_open = vec!["history".into()];
        let saved = store.config_to_save();
        assert_eq!(
            saved.language,
            LangPreference::PtBr,
            "the override stays in memory"
        );
        assert_eq!(saved.maintenance_open, vec!["history".to_string()]);
        // Choosing a language in Preferences does persist it.
        store.apply_language(LangPreference::En, true);
        assert_eq!(store.config_to_save().language, LangPreference::En);
    }
    #[test]
    fn a_one_run_theme_override_is_never_written_by_other_saves() {
        let mut store = demo();
        store.saved_theme = config::ThemeSetting::Dark;
        store.config.theme = config::ThemeSetting::Dark;
        // `--theme light` applies the theme for this run only.
        store.apply_theme(config::ThemeSetting::Light, false);
        assert_eq!(store.config.theme, config::ThemeSetting::Light);
        store.config.maintenance_open = vec!["history".into()];
        let saved = store.config_to_save();
        assert_eq!(
            saved.theme,
            config::ThemeSetting::Dark,
            "the override stays in memory"
        );
        // Choosing a theme in Preferences does persist it.
        store.apply_theme(config::ThemeSetting::Light, true);
        assert_eq!(store.config_to_save().theme, config::ThemeSetting::Light);
    }
    #[test]
    fn the_settings_popover_highlights_the_theme_and_language_in_use() {
        let mut store = demo();
        store.saved_theme = config::ThemeSetting::Dark;
        store.saved_language = LangPreference::En;
        // Saved: dark and English. In use: light and Portuguese.
        store.apply_theme(config::ThemeSetting::Light, false);
        store.config.language = LangPreference::System;
        store.lang = Lang::PtBr;
        assert_eq!(store.settings_switches(), (0, 1));
        // A light system theme keeps Auto selected and follows the locale.
        store.apply_theme(config::ThemeSetting::System, false);
        store.apply_language(LangPreference::System, false);
        store.lang = Lang::En;
        assert_eq!(store.settings_switches(), (2, 0));
    }
    #[test]
    fn the_preview_never_shows_the_users_own_terminal_or_helper() {
        let mut config = config::Config {
            terminal: Some("ghostty".into()),
            aur_helper: Some("paru".into()),
            news_read: vec!["https://archlinux.org/news/1/".into()],
            maintenance_open: vec!["cache".into()],
            ..config::Config::default()
        };
        discard_user_config(&mut config);
        assert_eq!(config.terminal, None);
        assert_eq!(config.aur_helper, None);
        assert!(config.news_read.is_empty() && config.maintenance_open.is_empty());
    }
    #[test]
    fn language_switch_translates_the_interface_without_touching_the_backend() {
        let ctx = egui::Context::default();
        design::install(&ctx);
        let mut store = demo();
        store.maintenance = Some(maintenance::demo());
        store.apply_language(LangPreference::En, false);
        assert_eq!(store.lang, Lang::En);
        assert_eq!(store.config.language, LangPreference::En);
        assert_eq!(store.s().nav_maintenance, "Maintenance");
        let texts = render(&ctx, |ui| store.maintenance_page(ui));
        assert!(shows(&texts, "Maintenance"), "{texts:?}");
        assert!(shows(&texts, "Orphan packages"), "{texts:?}");
        assert!(shows(&texts, "Package cache"), "{texts:?}");
        assert!(
            store.receiver.try_recv().is_err(),
            "demo mode reloads no catalog"
        );
        store.apply_language(LangPreference::PtBr, false);
        assert_eq!(store.lang, Lang::PtBr);
        let texts = render(&ctx, |ui| store.maintenance_page(ui));
        assert!(shows(&texts, "Manutenção"), "{texts:?}");
        assert!(shows(&texts, "Pacotes órfãos"), "{texts:?}");
        assert_eq!(
            store.lang.category_title("Graphics"),
            "Criatividade",
            "category titles follow the language"
        );
    }
    #[test]
    fn updates_news_notice_lists_the_newest_unread_item_and_opens_it() {
        let ctx = egui::Context::default();
        design::install(&ctx);
        let mut store = demo();
        store.lang = Lang::PtBr;
        store.news = news::demo();
        let newest = store.news.items[0].clone();
        assert_eq!(store.unread_news().len(), 1);
        let (texts, positions) = render_positions(&ctx, vec![], |ui| store.news_notice(ui));
        assert!(shows(&texts, "Notícias do Arch"), "{texts:?}");
        assert!(shows(&texts, &newest.title), "{texts:?}");
        assert!(shows(&texts, "Ler"), "{texts:?}");
        assert!(shows(&texts, "INTERVENÇÃO MANUAL"), "{texts:?}");
        let target = text_center(&positions, "Ler");
        for pressed in [true, false] {
            render_positions(
                &ctx,
                vec![
                    egui::Event::PointerMoved(target),
                    egui::Event::PointerButton {
                        pos: target,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
                |ui| store.news_notice(ui),
            );
        }
        assert_eq!(store.tab, Tab::News);
        assert_eq!(store.news_selected.as_deref(), Some(newest.link.as_str()));
        assert!(!store.news_is_unread(&newest));
        assert!(store.config.news_read.contains(&newest.link));
        let texts = render(&ctx, |ui| store.news_notice(ui));
        assert!(texts.is_empty(), "nothing unread, no notice: {texts:?}");
    }
    #[test]
    fn updates_news_notice_disappears_after_marking_everything_as_read() {
        let ctx = egui::Context::default();
        design::install(&ctx);
        let mut store = demo();
        store.lang = Lang::En;
        store.news = news::demo();
        let texts = render(&ctx, |ui| store.news_notice(ui));
        assert!(shows(&texts, "Arch news"), "{texts:?}");
        store.mark_all_news_read();
        assert!(store.unread_news().is_empty());
        let texts = render(&ctx, |ui| store.news_notice(ui));
        assert!(texts.is_empty(), "the notice is gone: {texts:?}");
    }
    /// A página de atualizações não oferece atualização por pacote nos
    /// repositórios oficiais: a linha explica de onde vem a versão nova, e o que
    /// o `pacman.conf` ignora fica num grupo do rodapé, fora da contagem.
    #[test]
    fn updates_page_explains_official_rows_and_lists_ignored_ones() {
        let ctx = egui::Context::default();
        design::install(&ctx);
        let mut store = demo();
        store.lang = Lang::En;
        let mut official = store.demo_packages[1].clone();
        official.installed_version = Some("1.0.1".into());
        let mut aur = store.demo_packages[5].clone();
        aur.installed_version = Some("0.9".into());
        let mut ignored = store.demo_packages[0].clone();
        ignored.installed_version = Some("1.0.1".into());
        store.updates = vec![official, aur];
        store.ignored_updates = vec![ignored];
        store.reindex_updates();
        let texts = render(&ctx, |ui| store.updates_page(ui));
        assert!(
            shows(&texts, "Updated with the system upgrade"),
            "the official row explains instead of offering a button: {texts:?}"
        );
        assert!(
            shows(&texts, "Ignored in pacman.conf"),
            "ignored updates have their own group: {texts:?}"
        );
        assert!(
            shows(&texts, "2 updates available"),
            "ignored updates stay out of the count: {texts:?}"
        );
        assert!(
            shows(&texts, "1 package"),
            "the ignored group counts its own rows: {texts:?}"
        );
    }
    /// Três atualizações do AUR na lista, com a primeira e a última escolhidas.
    fn aur_updates(store: &Store) -> Vec<Package> {
        ["spotify", "brave-bin", "onlyoffice-bin"]
            .iter()
            .map(|name| {
                let mut package = store
                    .demo_packages
                    .iter()
                    .find(|package| package.name == *name)
                    .expect("the fixture exists")
                    .clone();
                package.installed_version = Some("0.9".into());
                package
            })
            .collect()
    }
    /// A seleção só existe no AUR e o cabeçalho do grupo mostra o atalho e a
    /// atualização das escolhidas, com a contagem no plural.
    #[test]
    fn updates_page_selects_aur_rows_and_offers_the_bulk_update() {
        let ctx = egui::Context::default();
        design::install(&ctx);
        let mut store = demo();
        store.lang = Lang::En;
        let mut official = store.demo_packages[1].clone();
        official.installed_version = Some("1.0.1".into());
        let aur = aur_updates(&store);
        store.updates = vec![official];
        store.updates.extend(aur.clone());
        store.reindex_updates();
        let names: Vec<String> = store
            .updates
            .iter()
            .filter(|package| matches!(package.source, Source::Aur))
            .map(|package| package.name.clone())
            .collect();
        assert_eq!(names.len(), 3);

        let texts = render(&ctx, |ui| store.updates_page(ui));
        assert!(shows(&texts, "Select all"), "{texts:?}");
        assert!(
            !shows(&texts, "selected"),
            "the bulk action waits for a selection: {texts:?}"
        );

        store.aur_selection = names[..2].iter().cloned().collect();
        let texts = render(&ctx, |ui| store.updates_page(ui));
        assert!(shows(&texts, "Update 2 selected"), "{texts:?}");
        assert!(shows(&texts, "Select all"), "not everything is marked yet");
        assert!(!shows(&texts, "Clear"), "{texts:?}");

        store.aur_selection = names.iter().cloned().collect();
        let texts = render(&ctx, |ui| store.updates_page(ui));
        assert!(shows(&texts, "Clear"), "everything is marked: {texts:?}");
        assert!(shows(&texts, "Update 3 selected"), "{texts:?}");
        assert_eq!(
            confirmation(&Operation::UpdateAur(aur), &i18n::EN).title,
            "Update 3 packages"
        );
    }
    /// O atalho do cabeçalho marca todas as atualizações do AUR visíveis e, com
    /// tudo marcado, limpa a seleção.
    #[test]
    fn updates_header_selects_every_aur_row_and_then_clears_it() {
        let ctx = egui::Context::default();
        design::install(&ctx);
        let mut store = demo();
        store.lang = Lang::En;
        let aur = aur_updates(&store);
        store.updates = aur;
        store.reindex_updates();
        let click = |store: &mut Store, needle: &str| {
            let (_, positions) = render_positions(&ctx, vec![], |ui| store.updates_page(ui));
            let target = text_center(&positions, needle);
            for pressed in [true, false] {
                render_positions(
                    &ctx,
                    vec![
                        egui::Event::PointerMoved(target),
                        egui::Event::PointerButton {
                            pos: target,
                            button: egui::PointerButton::Primary,
                            pressed,
                            modifiers: egui::Modifiers::NONE,
                        },
                    ],
                    |ui| store.updates_page(ui),
                );
            }
        };
        click(&mut store, "Select all");
        assert_eq!(store.aur_selection.len(), 3, "every AUR row is marked");
        let texts = render(&ctx, |ui| store.updates_page(ui));
        assert!(shows(&texts, "Update 3 selected"), "{texts:?}");
        click(&mut store, "Clear");
        assert!(store.aur_selection.is_empty());
    }
    /// A caixa de seleção fica no começo da linha do AUR: clicar nela marca a
    /// atualização, sem abrir a página do pacote.
    #[test]
    fn aur_update_rows_toggle_the_selection_from_the_leading_checkbox() {
        let ctx = egui::Context::default();
        design::install(&ctx);
        let mut store = demo();
        store.lang = Lang::En;
        let aur = aur_updates(&store);
        store.updates = aur;
        store.reindex_updates();
        let package = store.updates[0].clone();
        let frame = |store: &mut Store,
                     package: &Package,
                     events: Vec<egui::Event>|
         -> egui::Rect {
            let mut row = egui::Rect::NOTHING;
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(800.0, 600.0),
                    )),
                    events,
                    ..Default::default()
                },
                |ui| {
                    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(
                        egui::Rect::from_min_size(egui::pos2(20.0, 20.0), egui::vec2(700.0, 60.0)),
                    ));
                    store.app_row(&mut child, package, true, AppRowKind::Update, 0.0);
                    row = child.min_rect();
                },
            );
            output.textures_delta.clear();
            row
        };
        let row = frame(&mut store, &package, vec![]);
        let click = |store: &mut Store, package: &Package, pos: egui::Pos2| {
            for pressed in [true, false] {
                frame(
                    store,
                    package,
                    vec![
                        egui::Event::PointerMoved(pos),
                        egui::Event::PointerButton {
                            pos,
                            button: egui::PointerButton::Primary,
                            pressed,
                            modifiers: egui::Modifiers::NONE,
                        },
                    ],
                );
            }
        };
        // A caixa de 18 px fica no recuo de 14 px da linha.
        click(
            &mut store,
            &package,
            row.left_center() + egui::vec2(23.0, 0.0),
        );
        assert!(store.aur_selection.contains(&package.name));
        assert!(store.selected.is_none(), "the checkbox just selects");
        click(
            &mut store,
            &package,
            row.left_center() + egui::vec2(23.0, 0.0),
        );
        assert!(!store.aur_selection.contains(&package.name));
        click(
            &mut store,
            &package,
            row.left_center() + egui::vec2(200.0, 0.0),
        );
        assert_eq!(
            store
                .selected
                .as_ref()
                .map(|selected| selected.name.clone()),
            Some(package.name.clone()),
            "the rest of the row still opens the app page"
        );
        // A linha de um repositório oficial não tem caixa de seleção.
        let mut official = store.demo_packages[1].clone();
        official.installed_version = Some("1.0.1".into());
        store.updates.push(official.clone());
        store.reindex_updates();
        store.selected = None;
        let row = frame(&mut store, &official, vec![]);
        click(
            &mut store,
            &official,
            row.left_center() + egui::vec2(23.0, 0.0),
        );
        assert!(
            store.aur_selection.is_empty(),
            "official rows are never selected"
        );
        assert_eq!(
            store
                .selected
                .as_ref()
                .map(|selected| selected.name.clone()),
            Some(official.name.clone()),
            "without a checkbox the leading edge opens the page"
        );
    }
    /// A seleção guarda nomes: o que sai da lista sai dela, e a atualização em
    /// lote limpa a seleção quando termina bem.
    #[test]
    fn aur_selection_is_pruned_with_the_list_and_cleared_after_the_run() {
        let mut store = demo();
        store.lang = Lang::En;
        store.tab = Tab::Updates;
        let mut updates = aur_updates(&store);
        let removed = updates.pop().expect("three updates");
        store.updates = updates.clone();
        store.reindex_updates();
        let names: Vec<String> = updates.iter().map(|p| p.name.clone()).collect();
        store.select_aur_updates(names.clone(), true);
        store.toggle_aur_selection(&removed.name);
        assert_eq!(store.aur_selection.len(), 3);
        assert!(store.allowed(&Operation::UpdateAur(updates.clone())));

        // O pacote deixou de ser atualização do AUR: sai da seleção.
        store.updates = vec![updates[0].clone()];
        store.reindex_updates();
        assert_eq!(
            store.aur_selection,
            HashSet::from([updates[0].name.clone()])
        );

        // A operação em lote recusa lista vazia e não roda sem auxiliar do AUR.
        assert!(!store.allowed(&Operation::UpdateAur(Vec::new())));
        store.capabilities.as_mut().unwrap().yay = false;
        store.capabilities.as_mut().unwrap().paru = false;
        assert!(!store.allowed(&Operation::UpdateAur(updates[..1].to_vec())));

        // Um erro mantém a seleção, para o usuário tentar de novo.
        store.capabilities = Some(demo_capabilities());
        store.pending_aur_updates = true;
        let _ = store.sender.send(Message::Operation(Err("falhou".into())));
        store.receive();
        assert_eq!(store.aur_selection.len(), 1);

        store.pending_aur_updates = true;
        let _ = store.sender.send(Message::Operation(Ok(())));
        store.receive();
        assert!(store.aur_selection.is_empty(), "a good run clears it");
    }
    #[test]
    fn news_page_shows_the_list_and_the_selected_article_side_by_side() {
        let ctx = egui::Context::default();
        design::install(&ctx);
        instant_animations(&ctx);
        let mut store = demo();
        store.lang = Lang::En;
        store.news = news::demo();
        store.tab = Tab::News;
        let item = store.news.items[0].clone();
        let (texts, positions) = render_content(&ctx, egui::vec2(1100.0, 760.0), vec![], |ui| {
            store.news_page(ui)
        });
        assert!(shows(&texts, "News"), "{texts:?}");
        assert!(shows(&texts, &item.title), "{texts:?}");
        // O artigo da notícia mais recente abre por padrão, com o corpo todo.
        assert!(
            shows(&texts, "Initialize the keyring with pacman-key --init."),
            "the list item renders: {texts:?}"
        );
        assert!(
            shows(&texts, "Add the Arch keys with the populate command below."),
            "both list items render: {texts:?}"
        );
        assert!(
            shows(
                &texts,
                "pacman-key --init && pacman-key --populate archlinux"
            ),
            "the code block renders: {texts:?}"
        );
        assert!(
            shows(&texts, "Open on archlinux.org"),
            "the article links to archlinux.org: {texts:?}"
        );
        // A lista fica na coluna de 300 px e o artigo começa depois dela.
        let list_title = positions
            .iter()
            .filter(|(text, _)| text.contains(&item.title))
            .map(|(_, rect)| *rect)
            .min_by(|a, b| a.left().total_cmp(&b.left()))
            .expect("the list line is drawn");
        assert!(
            (266.0 - list_title.left()).abs() <= 1.5,
            "the list title starts at 266: {list_title:?}"
        );
        let body = positions
            .iter()
            .find(|(text, _)| text.contains("Initialize the keyring"))
            .map(|(_, rect)| *rect)
            .expect("the article body is drawn");
        assert!(
            body.left() >= 532.0 + 32.0 - 1.0,
            "the article starts after the divider: {body:?}"
        );
    }
    #[test]
    fn news_list_item_keeps_the_prototype_geometry() {
        fn circles(shape: &egui::Shape, out: &mut Vec<(egui::Pos2, f32)>) {
            match shape {
                egui::Shape::Circle(circle) => out.push((circle.center, circle.radius)),
                egui::Shape::Vec(shapes) => {
                    for shape in shapes {
                        circles(shape, out);
                    }
                }
                _ => {}
            }
        }
        let ctx = egui::Context::default();
        design::install(&ctx);
        instant_animations(&ctx);
        let mut store = demo();
        store.lang = Lang::En;
        store.news = news::demo();
        store.tab = Tab::News;
        let item = store.news.items[0].clone();
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1100.0, 760.0),
                )),
                ..Default::default()
            },
            |ui| {
                let content =
                    egui::Rect::from_min_max(egui::pos2(264.0, 28.0), egui::pos2(1068.0, 728.0));
                let mut child = ui.new_child(
                    egui::UiBuilder::new()
                        .id_salt("content")
                        .max_rect(content)
                        .layout(egui::Layout::top_down(egui::Align::Min)),
                );
                store.news_page(&mut child);
            },
        );
        output.textures_delta.clear();
        let mut texts = Vec::new();
        let mut positions = Vec::new();
        let mut dots = Vec::new();
        for clipped in &output.shapes {
            collect_text(&clipped.shape, &mut texts);
            text_positions(&clipped.shape, &mut positions);
            circles(&clipped.shape, &mut dots);
        }
        assert!(shows(&texts, &item.title), "{texts:?}");
        let title = positions
            .iter()
            .filter(|(text, _)| text.contains(&item.title))
            .map(|(_, rect)| *rect)
            .min_by(|a, b| a.left().total_cmp(&b.left()))
            .expect("the item title is drawn");
        // A linha começa 10 px abaixo do topo do item, na coluna de 24 px.
        assert!(
            (266.0 - title.left()).abs() <= 1.5,
            "the title starts {:.1} px from the left",
            title.left()
        );
        assert!(
            (106.0 - title.top()).abs() <= 2.0,
            "the title starts {:.1} px from the top",
            title.top()
        );
        // O ponto de não lida tem 7 px e fica na primeira linha do título.
        let dot = dots
            .iter()
            .find(|(_, radius)| (*radius - 3.5).abs() < 0.1)
            .map(|(center, _)| *center)
            .expect("the unread dot is drawn");
        assert!(
            (254.5 - dot.x).abs() <= 1.5,
            "the dot sits {:.1} px from the left",
            dot.x
        );
        assert!(
            (115.5 - dot.y).abs() <= 2.0,
            "the dot sits {:.1} px from the top",
            dot.y
        );
        // A data fica 4 px abaixo do título, na mesma coluna do texto.
        let date = positions
            .iter()
            .find(|(text, _)| {
                text.contains(&short_date_label(
                    store.lang,
                    item.timestamp,
                    i18n::today_utc(),
                ))
            })
            .map(|(_, rect)| *rect)
            .expect("the date is drawn");
        assert!(
            (266.0 - date.left()).abs() <= 1.5,
            "the date starts at 266: {date:?}"
        );
        assert!(
            date.top() > title.bottom() && date.top() - title.bottom() <= 6.0,
            "the date follows the title: {date:?} {title:?}"
        );
    }
    #[test]
    fn news_article_keeps_the_command_on_the_copy_capsule_line() {
        let ctx = egui::Context::default();
        design::install(&ctx);
        instant_animations(&ctx);
        let mut store = demo();
        store.lang = Lang::En;
        store.news = news::demo();
        store.tab = Tab::News;
        let (_, positions) = render_content(&ctx, egui::vec2(1100.0, 760.0), vec![], |ui| {
            store.news_page(ui)
        });
        let rect_of = |text: &str| {
            positions
                .iter()
                .find(|(drawn, _)| drawn == text)
                .map(|(_, rect)| *rect)
                .unwrap_or_else(|| panic!("{text} is drawn: {positions:?}"))
        };
        let command = rect_of("pacman-key --init && pacman-key --populate archlinux");
        let copy = rect_of("Copy");
        assert!(
            (command.center().y - copy.center().y).abs() <= 1.5,
            "o comando fica no centro da linha da cápsula: {command:?} {copy:?}"
        );
        // O código no meio do parágrafo não cresce a entrelinha de 20 px.
        let code = rect_of("pacman");
        assert!(
            (code.height() - NEWS_BODY_LINE).abs() <= 0.5,
            "o chip mantém a linha de 20 px: {code:?}"
        );
    }
    #[test]
    fn selecting_a_news_item_marks_it_read() {
        let ctx = egui::Context::default();
        design::install(&ctx);
        instant_animations(&ctx);
        let mut store = demo();
        store.lang = Lang::PtBr;
        store.news = news::demo();
        store.tab = Tab::News;
        let item = store.news.items[0].clone();
        assert!(store.news_is_unread(&item), "the newest item is unread");
        let (_, positions) = render_content(&ctx, egui::vec2(1100.0, 760.0), vec![], |ui| {
            store.news_page(ui)
        });
        let target = text_center(&positions, &item.title);
        for pressed in [true, false] {
            render_content(
                &ctx,
                egui::vec2(1100.0, 760.0),
                vec![
                    egui::Event::PointerMoved(target),
                    egui::Event::PointerButton {
                        pos: target,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
                |ui| store.news_page(ui),
            );
        }
        assert_eq!(store.news_selected.as_deref(), Some(item.link.as_str()));
        assert!(!store.news_is_unread(&item), "selecting marks it read");
        assert!(store.config.news_read.contains(&item.link));
    }
    #[test]
    fn news_selection_prefers_the_newest_unread_item() {
        let mut store = demo();
        store.news = news::demo();
        let mut items = store.news.items.clone();
        items.sort_by_key(|item| std::cmp::Reverse(item.timestamp));
        let newest = items[0].link.clone();
        let second = items[1].link.clone();
        assert_eq!(store.news_selection(&items), Some(newest.clone()));
        // Com a mais recente lida, a seleção cai na primeira não lida.
        store.mark_news_read([newest.clone()]);
        store.news.items[1].is_new = true;
        let mut items = store.news.items.clone();
        items.sort_by_key(|item| std::cmp::Reverse(item.timestamp));
        assert_eq!(store.news_selection(&items), Some(second.clone()));
        // Sem nada não lido, volta para a mais recente.
        store.mark_all_news_read();
        assert_eq!(store.news_selection(&items), Some(newest.clone()));
        // Uma escolha do usuário vence, desde que a lista ainda a mostre.
        store.news_selected = Some(second.clone());
        assert_eq!(store.news_selection(&items), Some(second));
        store.query = "leader election".into();
        let visible = [items[2].clone()];
        assert_eq!(store.news_selection(&visible), Some(items[2].link.clone()));
    }
    #[test]
    fn news_page_replaces_the_list_with_the_article_in_narrow_windows() {
        let ctx = egui::Context::default();
        design::install(&ctx);
        instant_animations(&ctx);
        let mut store = demo();
        store.lang = Lang::En;
        store.news = news::demo();
        store.tab = Tab::News;
        let newest = store.news.items[0].clone();
        let second = store.news.items[1].clone();
        let narrow = egui::vec2(560.0, 760.0);
        let (texts, _) = render_content(&ctx, narrow, vec![], |ui| store.news_page(ui));
        assert!(shows(&texts, "News"), "{texts:?}");
        assert!(shows(&texts, &newest.title), "{texts:?}");
        assert!(shows(&texts, &second.title), "the whole list is drawn");
        assert!(
            !shows(&texts, "Initialize the keyring"),
            "the article waits for a pick: {texts:?}"
        );
        // Escolher a notícia troca a lista pelo artigo, com o botão de voltar.
        store.news_reading = true;
        let (texts, _) = render_content(&ctx, narrow, vec![], |ui| store.news_page(ui));
        assert!(
            shows(&texts, "Initialize the keyring with pacman-key --init."),
            "{texts:?}"
        );
        assert!(shows(&texts, "News"), "the back button names the page");
        assert!(
            !shows(&texts, &second.title),
            "the list gives way to the article: {texts:?}"
        );
    }
    #[test]
    fn arrow_keys_move_the_news_selection_while_the_list_has_focus() {
        let ctx = egui::Context::default();
        design::install(&ctx);
        instant_animations(&ctx);
        let mut store = demo();
        store.lang = Lang::En;
        store.news = news::demo();
        store.tab = Tab::News;
        let newest = store.news.items[0].clone();
        let second = store.news.items[1].clone();
        let size = egui::vec2(1100.0, 760.0);
        render_content(&ctx, size, vec![], |ui| store.news_page(ui));
        ctx.memory_mut(|memory| memory.request_focus(news_row_id(&newest.link)));
        render_content(&ctx, size, vec![], |ui| store.news_page(ui));
        render_content(
            &ctx,
            size,
            vec![egui::Event::Key {
                key: egui::Key::ArrowDown,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
            |ui| store.news_page(ui),
        );
        assert_eq!(store.news_selected.as_deref(), Some(second.link.as_str()));
        render_content(
            &ctx,
            size,
            vec![egui::Event::Key {
                key: egui::Key::ArrowUp,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
            |ui| store.news_page(ui),
        );
        assert_eq!(store.news_selected.as_deref(), Some(newest.link.as_str()));
    }
    #[test]
    fn news_filter_hides_items_that_do_not_match_the_query() {
        let ctx = egui::Context::default();
        design::install(&ctx);
        instant_animations(&ctx);
        let mut store = demo();
        store.lang = Lang::En;
        store.news = news::demo();
        store.tab = Tab::News;
        let first = store.news.items[0].title.clone();
        let second = store.news.items[1].title.clone();
        let third = store.news.items[2].title.clone();
        store.query = "leader election".into();
        let texts = render(&ctx, |ui| store.news_page(ui));
        assert!(shows(&texts, &third), "{texts:?}");
        assert!(!shows(&texts, &first), "{texts:?}");
        assert!(!shows(&texts, &second), "{texts:?}");
        store.query = "populate".into();
        let texts = render(&ctx, |ui| store.news_page(ui));
        assert!(
            shows(&texts, &first),
            "the filter also reads the article body: {texts:?}"
        );
        assert!(!shows(&texts, &second), "{texts:?}");
        store.query = "no such announcement".into();
        let texts = render(&ctx, |ui| store.news_page(ui));
        assert!(shows(&texts, store.s().empty_filter_title), "{texts:?}");
    }
    #[test]
    fn marking_all_news_read_clears_the_unread_count_everywhere() {
        let ctx = egui::Context::default();
        design::install(&ctx);
        instant_animations(&ctx);
        let mut store = demo();
        store.lang = Lang::PtBr;
        store.news = news::demo();
        store.tab = Tab::News;
        let texts = render(&ctx, |ui| store.news_page(ui));
        assert!(shows(&texts, "1 não lida"), "{texts:?}");
        store.mark_all_news_read();
        assert!(store.unread_news().is_empty());
        let texts = render(&ctx, |ui| store.news_page(ui));
        assert!(!shows(&texts, "não lida"), "the count is gone: {texts:?}");
    }
    #[test]
    fn upgrade_confirmation_warns_about_unread_news() {
        use eframe::App as _;
        let ctx = egui::Context::default();
        design::install(&ctx);
        let mut store = demo();
        store.lang = Lang::PtBr;
        store.news = news::demo();
        store.ask(Operation::Upgrade);
        let mut frame = eframe::Frame::_new_kittest();
        let render = |store: &mut Store, frame: &mut eframe::Frame| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1100.0, 760.0),
                    )),
                    ..Default::default()
                },
                |ui| store.ui(ui, frame),
            );
            output.textures_delta.clear();
            let mut texts = Vec::new();
            for clipped in &output.shapes {
                collect_text(&clipped.shape, &mut texts);
            }
            texts
        };
        let headline = store.s().confirm_news_headline;
        let newest = store.news.items[0].title.clone();
        render(&mut store, &mut frame);
        let texts = render(&mut store, &mut frame);
        assert!(shows(&texts, headline), "{texts:?}");
        assert!(shows(&texts, &newest), "{texts:?}");
        store.mark_all_news_read();
        let texts = render(&mut store, &mut frame);
        assert!(
            !shows(&texts, headline),
            "nothing unread, no warning: {texts:?}"
        );
        assert!(shows(&texts, store.s().confirm_upgrade_title), "{texts:?}");
    }
    /// O plano da limpeza do cache tem duas etapas, e a confirmação mostra as
    /// duas: primeiro os diretórios de download interrompido, depois o pacman.
    #[test]
    fn cache_clean_confirmation_lists_every_command() {
        use eframe::App as _;
        let ctx = egui::Context::default();
        design::install(&ctx);
        let mut store = demo();
        store.lang = Lang::En;
        store.ask(Operation::CleanCache(CacheTarget::PacmanUnused));
        let mut frame = eframe::Frame::_new_kittest();
        let render = |store: &mut Store, frame: &mut eframe::Frame| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1100.0, 760.0),
                    )),
                    ..Default::default()
                },
                |ui| store.ui(ui, frame),
            );
            output.textures_delta.clear();
            let mut texts = Vec::new();
            for clipped in &output.shapes {
                collect_text(&clipped.shape, &mut texts);
            }
            texts
        };
        // A primeira passagem só mede a folha; o conteúdo aparece no frame seguinte.
        render(&mut store, &mut frame);
        let texts = render(&mut store, &mut frame);
        assert!(
            shows(&texts, "sudo find /var/cache/pacman/pkg"),
            "the leftover download directories come first: {texts:?}"
        );
        assert!(
            shows(&texts, "sudo pacman -Sc"),
            "the cache clean is the second step: {texts:?}"
        );
    }
    #[test]
    fn configuration_keeps_at_most_two_hundred_read_news_links() {
        let mut store = demo();
        let links: Vec<String> = (0..NEWS_READ_LIMIT + 60)
            .map(|index| format!("https://archlinux.org/news/{index}/"))
            .collect();
        store.mark_news_read(links.clone());
        assert_eq!(store.config.news_read.len(), NEWS_READ_LIMIT);
        assert_eq!(store.config.news_read.first(), links.get(60));
        assert_eq!(store.config.news_read.last(), links.last());
        store.mark_news_read(links.clone());
        assert_eq!(
            store.config.news_read.len(),
            NEWS_READ_LIMIT,
            "links already read are not stored twice"
        );
    }
    /// A text shape with the position it was painted at, for clicking it.
    type LocatedText = (egui::Pos2, egui::Vec2, String);

    fn collect_located_text(shape: &egui::Shape, out: &mut Vec<LocatedText>) {
        match shape {
            egui::Shape::Text(text) => {
                out.push((text.pos, text.galley.size(), text.galley.job.text.clone()))
            }
            egui::Shape::Vec(shapes) => {
                for shape in shapes {
                    collect_located_text(shape, out);
                }
            }
            _ => {}
        }
    }

    /// One drawn frame of the maintenance page.
    struct MaintenanceFrame {
        texts: Vec<LocatedText>,
        /// Rects of the section cards, from the card background shapes.
        cards: Vec<egui::Rect>,
    }

    fn collect_card_rects(shape: &egui::Shape, fill: egui::Color32, out: &mut Vec<egui::Rect>) {
        match shape {
            egui::Shape::Rect(rect) if rect.fill == fill && rect.rect.width() > 500.0 => {
                out.push(rect.rect);
            }
            egui::Shape::Vec(shapes) => {
                for shape in shapes {
                    collect_card_rects(shape, fill, out);
                }
            }
            _ => {}
        }
    }

    /// Draws the maintenance page at `time`, so the disclosure animations can
    /// run, and returns every text with its position plus the card rects.
    fn maintenance_frame(
        ctx: &egui::Context,
        store: &mut Store,
        time: f64,
        events: Vec<egui::Event>,
    ) -> MaintenanceFrame {
        let mut output = ctx.run_ui(
            egui::RawInput {
                time: Some(time),
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1100.0, 2600.0),
                )),
                events,
                ..Default::default()
            },
            |ui| store.maintenance_page(ui),
        );
        output.textures_delta.clear();
        let card = design::palette(ctx).card;
        let mut texts = Vec::new();
        let mut cards = Vec::new();
        for clipped in &output.shapes {
            collect_located_text(&clipped.shape, &mut texts);
            collect_card_rects(&clipped.shape, card, &mut cards);
        }
        MaintenanceFrame { texts, cards }
    }

    fn located_texts(frame: &MaintenanceFrame) -> Vec<String> {
        frame
            .texts
            .iter()
            .map(|(_, _, text)| text.clone())
            .collect()
    }

    /// Rect a text was painted at, for alignment checks.
    fn text_rect(frame: &MaintenanceFrame, needle: &str) -> egui::Rect {
        let (pos, size, _) = frame
            .texts
            .iter()
            .find(|(_, _, text)| text.contains(needle))
            .unwrap_or_else(|| panic!("missing text {needle}"));
        egui::Rect::from_min_size(*pos, *size)
    }

    /// Draws the page after letting every open card finish its animation.
    fn maintenance_texts(ctx: &egui::Context, store: &mut Store, time: &mut f64) -> Vec<String> {
        let mut texts = Vec::new();
        for _ in 0..8 {
            *time += 0.06;
            texts = located_texts(&maintenance_frame(ctx, store, *time, vec![]));
        }
        texts
    }

    /// Clicks the text `needle` on the maintenance page and waits for the
    /// expand or collapse animation to finish.
    fn click_maintenance(
        ctx: &egui::Context,
        store: &mut Store,
        time: &mut f64,
        needle: &str,
    ) -> bool {
        for _ in 0..8 {
            *time += 0.06;
            maintenance_frame(ctx, store, *time, vec![]);
        }
        let frame = maintenance_frame(ctx, store, *time, vec![]);
        let Some((pos, size, _)) = frame
            .texts
            .iter()
            .find(|(_, _, text)| text.contains(needle))
            .cloned()
        else {
            return false;
        };
        let target = egui::pos2(pos.x + 10.0, pos.y + size.y * 0.5);
        for events in [
            vec![egui::Event::PointerMoved(target)],
            vec![
                egui::Event::PointerMoved(target),
                egui::Event::PointerButton {
                    pos: target,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            vec![egui::Event::PointerButton {
                pos: target,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }],
        ] {
            *time += 0.02;
            maintenance_frame(ctx, store, *time, events);
        }
        for _ in 0..8 {
            *time += 0.05;
            maintenance_frame(ctx, store, *time, vec![]);
        }
        true
    }

    #[test]
    fn maintenance_page_renders_every_section_and_filters_the_history() {
        let ctx = egui::Context::default();
        design::install(&ctx);
        let mut store = demo();
        store.lang = Lang::PtBr;
        store.maintenance = Some(maintenance::demo());
        store.maintenance_open = MAINTENANCE_SECTIONS.into_iter().collect();
        let mut time = 0.0;
        let texts = maintenance_texts(&ctx, &mut store, &mut time);
        for section in [
            "Manutenção",
            "Pacotes órfãos",
            "Cache de pacotes",
            "Arquivos .pacnew",
            "Histórico de transações",
            "Remover 3 pacotes…",
            "Limpar",
        ] {
            assert!(shows(&texts, section), "missing {section}: {texts:?}");
        }
        assert!(shows(&texts, "javascriptcoregtk-4.1"), "{texts:?}");
        assert!(shows(&texts, "pacnew"), "pacnew files are tagged");
        assert!(shows(&texts, "mpv"), "the history is listed");
        assert!(shows(&texts, "sudo pacdiff"), "the merge command is shown");
        store.query = "mpv".into();
        let texts = maintenance_texts(&ctx, &mut store, &mut time);
        assert!(shows(&texts, "mpv"), "{texts:?}");
        assert!(
            !shows(&texts, "ffmpeg"),
            "the search box filters the history"
        );
        store.query.clear();
        store.maintenance = None;
        store.maintenance_loading = true;
        let texts = maintenance_texts(&ctx, &mut store, &mut time);
        assert!(
            shows(&texts, "Verificando"),
            "loading shows the four headers"
        );
        assert!(
            !shows(&texts, "javascriptcoregtk-4.1"),
            "loading hides the bodies"
        );
        store.maintenance_loading = false;
        store.maintenance = Some(maintenance::demo());
        let texts = maintenance_texts(&ctx, &mut store, &mut time);
        assert!(shows(&texts, "Arquivos .pacnew"), "{texts:?}");
    }

    #[test]
    fn maintenance_sections_start_collapsed_and_toggle_with_the_header() {
        let ctx = egui::Context::default();
        design::install(&ctx);
        let mut store = demo();
        store.lang = Lang::PtBr;
        let report = maintenance::demo();
        let reclaimable = cache_total(&report.cache) + maintenance::orphans_total(&report.orphans);
        let cache_size = maintenance::format_bytes(cache_total(&report.cache));
        store.maintenance = Some(report);
        let mut time = 0.0;
        let texts = located_texts(&maintenance_frame(&ctx, &mut store, time, vec![]));
        assert!(
            !shows(&texts, "javascriptcoregtk-4.1"),
            "every section starts collapsed: {texts:?}"
        );
        assert!(
            !shows(&texts, "Remover 3 pacotes"),
            "the footer stays closed"
        );
        assert!(
            shows(&texts, "Espaço recuperável"),
            "the summary leads the page: {texts:?}"
        );
        assert!(
            shows(
                &texts,
                &format!(
                    "{} em cache e órfãos",
                    maintenance::format_bytes(reclaimable)
                )
            ),
            "the summary adds cache and orphans: {texts:?}"
        );
        assert!(
            shows(&texts, "cache do pacman"),
            "the legend names the first part of the bar: {texts:?}"
        );
        assert!(
            shows(&texts, "Órfãos"),
            "the legend names the last part: {texts:?}"
        );
        assert!(
            shows(&texts, "3 pacotes"),
            "orphans summarise their count: {texts:?}"
        );
        assert!(shows(&texts, &cache_size), "the cache shows its size");
        assert!(
            shows(&texts, "2 arquivos"),
            "the pacnew count is summarised"
        );
        assert!(
            shows(&texts, "Última mudança:"),
            "the history shows its newest change"
        );
        assert!(click_maintenance(
            &ctx,
            &mut store,
            &mut time,
            "Pacotes órfãos"
        ));
        assert!(store.maintenance_open.contains("orphans"));
        let texts = located_texts(&maintenance_frame(&ctx, &mut store, time, vec![]));
        assert!(shows(&texts, "javascriptcoregtk-4.1"), "{texts:?}");
        assert!(shows(&texts, "Remover 3 pacotes…"), "{texts:?}");
        assert!(
            shows(&texts, "sudo pacman -Rns javascriptcoregtk-4.1"),
            "the row shows the command the backend runs: {texts:?}"
        );
        assert!(click_maintenance(
            &ctx,
            &mut store,
            &mut time,
            "Pacotes órfãos"
        ));
        assert!(!store.maintenance_open.contains("orphans"));
        let texts = located_texts(&maintenance_frame(&ctx, &mut store, time, vec![]));
        assert!(!shows(&texts, "javascriptcoregtk-4.1"), "{texts:?}");
    }

    #[test]
    fn toggling_a_maintenance_section_persists_it_in_the_configuration() {
        let ctx = egui::Context::default();
        design::install(&ctx);
        let mut store = demo();
        store.lang = Lang::PtBr;
        store.maintenance = Some(maintenance::demo());
        let mut time = 0.0;
        assert!(
            click_maintenance(&ctx, &mut store, &mut time, "Histórico de transações"),
            "the history header is clickable"
        );
        assert!(
            click_maintenance(&ctx, &mut store, &mut time, "Arquivos .pacnew"),
            "the pacnew header is clickable"
        );
        assert_eq!(
            store.config.maintenance_open,
            vec!["history".to_owned(), "pacnew".to_owned()]
        );
        assert_eq!(store.maintenance_open.len(), 2);
        assert!(click_maintenance(
            &ctx,
            &mut store,
            &mut time,
            "Arquivos .pacnew"
        ));
        assert_eq!(
            store.config.maintenance_open,
            vec!["history".to_owned()],
            "collapsing removes the id again"
        );
    }

    #[test]
    fn maintenance_history_segment_filters_by_action() {
        let ctx = egui::Context::default();
        design::install(&ctx);
        let mut store = demo();
        store.lang = Lang::PtBr;
        store.maintenance = Some(maintenance::demo());
        store.maintenance_open.insert("history");
        let mut time = 0.0;
        let texts = maintenance_texts(&ctx, &mut store, &mut time);
        assert!(shows(&texts, "mpv"), "{texts:?}");
        assert!(shows(&texts, "python-pyelftools"), "{texts:?}");
        assert!(
            click_maintenance(&ctx, &mut store, &mut time, "Remoções"),
            "the removal segment is clickable"
        );
        assert_eq!(store.history_filter, 3);
        let texts = located_texts(&maintenance_frame(&ctx, &mut store, time, vec![]));
        assert!(shows(&texts, "python-pyelftools"), "{texts:?}");
        assert!(shows(&texts, "qt5-tools"), "{texts:?}");
        assert!(
            !shows(&texts, "mpv"),
            "installs are filtered out: {texts:?}"
        );
        store.query = "nada".into();
        let texts = located_texts(&maintenance_frame(&ctx, &mut store, time, vec![]));
        assert!(
            shows(&texts, "Nenhuma transação corresponde ao filtro."),
            "{texts:?}"
        );
    }

    #[test]
    fn empty_orphan_section_shows_none_and_never_expands() {
        let ctx = egui::Context::default();
        design::install(&ctx);
        let mut store = demo();
        store.lang = Lang::PtBr;
        let mut report = maintenance::demo();
        report.orphans.clear();
        store.maintenance = Some(report);
        let mut time = 0.0;
        let texts = located_texts(&maintenance_frame(&ctx, &mut store, time, vec![]));
        assert!(shows(&texts, "Nenhum"), "{texts:?}");
        assert!(
            click_maintenance(&ctx, &mut store, &mut time, "Pacotes órfãos"),
            "the header is still drawn"
        );
        assert!(
            store.maintenance_open.is_empty(),
            "a section without content never toggles"
        );
        assert!(store.config.maintenance_open.is_empty());
        let texts = located_texts(&maintenance_frame(&ctx, &mut store, time, vec![]));
        assert!(!shows(&texts, "Remover 3 pacotes"), "{texts:?}");
    }

    #[test]
    fn maintenance_warnings_and_an_empty_cache_stay_usable() {
        let ctx = egui::Context::default();
        design::install(&ctx);
        let mut store = demo();
        store.lang = Lang::PtBr;
        let mut report = maintenance::demo();
        report.cache = maintenance::CacheStats::default();
        report.warnings = vec!["Não foi possível ler /var/cache/pacman/pkg.".into()];
        store.maintenance = Some(report);
        let warnings_title = store.s().maint_warnings_title;
        let cache_title = store.s().maint_cache_title;
        let cache_empty = store.s().maint_reclaim_clean;
        let mut time = 0.0;
        let texts = maintenance_texts(&ctx, &mut store, &mut time);
        assert!(shows(&texts, warnings_title), "{texts:?}");
        assert!(shows(&texts, "Não foi possível ler"), "{texts:?}");
        assert!(
            shows(&texts, cache_empty),
            "an empty cache says so: {texts:?}"
        );
        assert!(
            click_maintenance(&ctx, &mut store, &mut time, cache_title),
            "the cache header stays clickable"
        );
        assert!(
            store.maintenance_open.contains("cache"),
            "an empty cache still opens to show the disabled actions"
        );
        let texts = located_texts(&maintenance_frame(&ctx, &mut store, time, vec![]));
        assert!(shows(&texts, "Remover versões antigas"), "{texts:?}");
        assert!(shows(&texts, "Limpar"), "{texts:?}");
        assert_eq!(
            texts
                .iter()
                .filter(|text| text.as_str() == cache_empty)
                .count(),
            4,
            "the header and the three actions say there is nothing to free: {texts:?}"
        );
    }

    #[test]
    fn maintenance_headers_are_compact_and_vertically_centered() {
        let ctx = egui::Context::default();
        design::install(&ctx);
        let mut store = demo();
        store.lang = Lang::PtBr;
        store.maintenance = Some(maintenance::demo());
        let frame = maintenance_frame(&ctx, &mut store, 0.0, vec![]);
        assert_eq!(
            frame.cards.len(),
            5,
            "the summary and the four sections: {:?}",
            frame.cards
        );
        let summary = frame.cards[0];
        assert!(
            (80.0..=82.0).contains(&summary.height()),
            "the summary measures {} instead of about 81",
            summary.height()
        );
        for card in &frame.cards[1..] {
            assert!(
                (56.0..=57.0).contains(&card.height()),
                "a collapsed header measures {} instead of 56",
                card.height()
            );
        }
        for (index, pair) in frame.cards.windows(2).enumerate() {
            let gap = pair[1].top() - pair[0].bottom();
            let expected = if index == 0 { 20.0 } else { 12.0 };
            assert!(
                (gap - expected).abs() <= 1.0,
                "the gap after card {index} measures {gap} instead of {expected}"
            );
        }
        let sections = [
            (
                "Pacotes órfãos",
                "Dependências que nenhum pacote instalado usa",
            ),
            (
                "Cache de pacotes",
                "Pacotes baixados guardados pelo pacman e pelo AUR",
            ),
            (
                "Arquivos .pacnew",
                "Configurações novas que precisam de revisão",
            ),
            (
                "Histórico de transações",
                "Instalações, atualizações e remoções recentes",
            ),
        ];
        for ((title, subtitle), card) in sections.iter().zip(frame.cards[1..].iter()) {
            let title = text_rect(&frame, title);
            let subtitle = text_rect(&frame, subtitle);
            let block_center = (title.min.y + subtitle.max.y) * 0.5;
            assert!(
                (block_center - card.center().y).abs() <= 1.0,
                "{title:?} is not centered in the {card:?} header"
            );
        }
    }

    #[test]
    fn maintenance_rows_share_one_vertical_center() {
        let ctx = egui::Context::default();
        design::install(&ctx);
        let mut store = demo();
        store.lang = Lang::PtBr;
        store.maintenance = Some(maintenance::demo());
        let mut time = 0.0;
        let settled = |store: &mut Store, time: &mut f64| {
            let mut frame = maintenance_frame(&ctx, store, *time, vec![]);
            for _ in 0..8 {
                *time += 0.06;
                frame = maintenance_frame(&ctx, store, *time, vec![]);
            }
            frame
        };

        store.maintenance_open.insert("history");
        let frame = settled(&mut store, &mut time);
        let time_center = text_rect(&frame, "10:22").center().y;
        let name_center = text_rect(&frame, "mpv").center().y;
        let details_center = text_rect(&frame, "0.40.0-3").center().y;
        assert!(
            (time_center - name_center).abs() <= 1.0,
            "the name sits at {name_center} while the time sits at {time_center}"
        );
        assert!(
            (details_center - name_center).abs() <= 1.0,
            "the details sit at {details_center} while the name sits at {name_center}"
        );

        store.maintenance_open.clear();
        store.maintenance_open.insert("cache");
        let frame = settled(&mut store, &mut time);
        let title = text_rect(&frame, "Remover versões antigas");
        let description = text_rect(&frame, "Mantém as 3 versões");
        let block_center = (title.min.y + description.max.y) * 0.5;
        let pill_center = text_rect(&frame, "Limpar").center().y;
        assert!(
            (pill_center - block_center).abs() <= 1.0,
            "the clean pill sits at {pill_center} while the text block sits at {block_center}"
        );

        store.maintenance_open.clear();
        store.maintenance_open.insert("orphans");
        let frame = settled(&mut store, &mut time);
        let command_center = text_rect(&frame, "sudo pacman -Rns").center().y;
        let remove_center = text_rect(&frame, "Remover 3 pacotes…").center().y;
        assert!(
            (command_center - remove_center).abs() <= 1.0,
            "the command sits at {command_center} while the pill sits at {remove_center}"
        );
    }

    #[test]
    fn maintenance_loading_shows_four_checking_headers() {
        let ctx = egui::Context::default();
        design::install(&ctx);
        let mut store = demo();
        store.lang = Lang::PtBr;
        store.maintenance = None;
        store.maintenance_loading = true;
        let texts = located_texts(&maintenance_frame(&ctx, &mut store, 0.0, vec![]));
        let checking = texts
            .iter()
            .filter(|text| text.as_str() == store.s().maint_checking)
            .count();
        assert_eq!(checking, 4, "{texts:?}");
        for title in [
            "Pacotes órfãos",
            "Cache de pacotes",
            "Arquivos .pacnew",
            "Histórico de transações",
        ] {
            assert!(shows(&texts, title), "missing {title}: {texts:?}");
        }
        assert!(!shows(&texts, "Remover 3 pacotes"), "bodies stay hidden");
    }

    #[test]
    fn maintenance_history_limit_reveals_more_rows() {
        let ctx = egui::Context::default();
        design::install(&ctx);
        let mut store = demo();
        store.lang = Lang::PtBr;
        store.maintenance = Some(maintenance::demo());
        store.maintenance_open.insert("history");
        store.history_limit = 2;
        let mut time = 0.0;
        let texts = maintenance_texts(&ctx, &mut store, &mut time);
        assert!(shows(&texts, "Mostrar mais"), "{texts:?}");
        assert!(
            click_maintenance(&ctx, &mut store, &mut time, "Mostrar mais"),
            "the button is clickable"
        );
        assert_eq!(store.history_limit, 32);
    }

    #[test]
    fn reclaim_segments_split_the_bar_in_proportion() {
        // Metade, um quarto e um quarto de 400 px, sem contar as duas folgas.
        let balanced = reclaim_segments([1024, 512, 512], 400.0);
        assert_eq!(balanced.len(), 3, "{balanced:?}");
        assert_eq!((balanced[0].0, balanced[1].0, balanced[2].0), (0, 1, 2));
        assert!((balanced[0].1 - 198.0).abs() <= 1.0, "{balanced:?}");
        assert!((balanced[1].1 - 99.0).abs() <= 1.0, "{balanced:?}");
        assert!((balanced[2].1 - 99.0).abs() <= 1.0, "{balanced:?}");
        // Um valor zerado sai da barra e a folga dele também.
        let pair = reclaim_segments([0, 512, 512], 400.0);
        assert_eq!(pair.len(), 2, "{pair:?}");
        assert_eq!((pair[0].0, pair[1].0), (1, 2));
        assert!((pair[0].1 - 199.0).abs() <= 1.0, "{pair:?}");
        assert!((pair[1].1 - 199.0).abs() <= 1.0, "{pair:?}");
        // Nada a recuperar: nenhum segmento.
        assert!(reclaim_segments([0, 0, 0], 400.0).is_empty());
        assert!(reclaim_segments([10, 10, 10], 0.0).is_empty());
        // Valores minúsculos ficam com 4 px e deixam o resto para o maior.
        let tiny = reclaim_segments([1, 1, 10_000], 400.0);
        assert_eq!(tiny.len(), 3, "{tiny:?}");
        assert_eq!(tiny[0].1, 4.0);
        assert_eq!(tiny[1].1, 4.0);
        assert!((tiny[2].1 - 388.0).abs() <= 1.0, "{tiny:?}");
    }

    #[test]
    fn the_orphan_command_is_the_one_the_backend_runs() {
        let config = config::Config::default();
        let names = vec!["javascriptcoregtk-4.1".to_owned(), "libwpe".to_owned()];
        assert_eq!(
            orphan_remove_command(&names, &config),
            "sudo pacman -Rns javascriptcoregtk-4.1 libwpe"
        );
        assert_eq!(
            orphan_remove_command(&[], &config),
            "",
            "without orphans there is no command"
        );
    }

    #[test]
    fn a_clean_system_offers_the_check_instead_of_the_bar() {
        let ctx = egui::Context::default();
        design::install(&ctx);
        let mut store = demo();
        store.lang = Lang::PtBr;
        let mut report = maintenance::demo();
        report.orphans.clear();
        report.cache = maintenance::CacheStats::default();
        report.pacnew_files.clear();
        report.history.clear();
        store.maintenance = Some(report);
        let mut time = 0.0;
        let texts = maintenance_texts(&ctx, &mut store, &mut time);
        assert!(shows(&texts, "Nada para limpar"), "{texts:?}");
        assert!(
            !shows(&texts, "em cache e órfãos"),
            "no total when nothing can be freed: {texts:?}"
        );
        assert!(shows(&texts, "Tudo em ordem"), "{texts:?}");
        assert!(
            shows(&texts, "Nenhum"),
            "the empty sections say so: {texts:?}"
        );
        assert!(
            shows(&texts, "Nenhuma"),
            "the empty history says so: {texts:?}"
        );
    }

    #[test]
    fn maintenance_operations_follow_capabilities() {
        let mut store = demo();
        assert!(store.allowed(&Operation::RemoveOrphans(vec!["libwpe".into()])));
        assert!(!store.allowed(&Operation::RemoveOrphans(vec![])));
        assert!(store.allowed(&Operation::CleanCache(CacheTarget::PacmanKeepRecent)));
        store.capabilities.as_mut().unwrap().paccache = false;
        assert!(!store.allowed(&Operation::CleanCache(CacheTarget::PacmanKeepRecent)));
        assert!(store.allowed(&Operation::CleanCache(CacheTarget::PacmanUnused)));
        store.capabilities.as_mut().unwrap().yay = false;
        store.capabilities.as_mut().unwrap().paru = true;
        assert!(
            store.allowed(&Operation::CleanCache(CacheTarget::Aur)),
            "paru enables the AUR cache"
        );
        let spotify = store
            .demo_packages
            .iter()
            .find(|p| p.source == Source::Aur)
            .cloned()
            .expect("a demo AUR package exists");
        assert!(
            store.allowed(&Operation::Install(spotify)),
            "any installed AUR helper enables AUR packages"
        );
    }
    #[test]
    fn queue_keeps_one_state_per_package_and_runs_as_a_batch() {
        let mut store = demo();
        let gimp = store
            .demo_packages
            .iter()
            .find(|p| p.name == "gimp")
            .cloned()
            .unwrap();
        let firefox = store
            .demo_packages
            .iter()
            .find(|p| p.name == "firefox")
            .cloned()
            .unwrap();
        store.toggle_queue(&gimp);
        assert!(store.queued_install("gimp"));
        store.toggle_queue(&gimp);
        assert!(!store.queued_install("gimp"), "a second click unqueues it");
        store.toggle_queue(&gimp);
        store.toggle_queue(&firefox);
        assert!(store.queued_remove("firefox"));
        assert_eq!(store.queue_len(), 2);
        assert!(
            !(store.queued_install("firefox") && store.queued_remove("firefox")),
            "a package is never queued for both actions"
        );
        store.toggle_queue(&firefox);
        assert!(!store.queued_remove("firefox"));
        store.toggle_queue(&firefox);
        match store.queue_operation() {
            Operation::Batch {
                install,
                remove,
                remove_recursive,
            } => {
                assert_eq!(install.len(), 1);
                assert_eq!(install[0].name, "gimp");
                assert_eq!(remove.len(), 1);
                assert_eq!(remove[0].name, "firefox");
                assert!(!remove_recursive);
            }
            other => panic!("expected a batch operation, got {other:?}"),
        }
        let ctx = egui::Context::default();
        design::install(&ctx);
        store.lang = Lang::PtBr;
        let s = store.s();
        let texts = render(&ctx, |ui| {
            queue_section(ui, s.queue_to_install, &mut store.queue_install, s);
            queue_section(ui, s.queue_to_remove, &mut store.queue_remove, s);
        });
        assert!(shows(&texts, "Para instalar"), "{texts:?}");
        assert!(shows(&texts, "Para remover"), "{texts:?}");
        assert!(shows(&texts, "GIMP"), "{texts:?}");
        assert!(shows(&texts, "Firefox"), "{texts:?}");
        let texts = render(&ctx, |ui| {
            store.sidebar_content(ui);
        });
        assert!(shows(&texts, "Fila"), "{texts:?}");
        assert!(shows(&texts, "2"), "the count reports the queue");
        let operation = store.queue_operation();
        store.execute(operation);
        assert_eq!(store.toast_text(), Some(store.s().status_demo_noop));
        assert_eq!(store.queue_len(), 0, "the demo clears the queue");
    }
    #[test]
    fn clean_removal_needs_the_checkbox_and_resets_for_each_action() {
        let mut store = demo();
        let package = store
            .demo_packages
            .iter()
            .find(|p| p.name == "firefox")
            .cloned()
            .unwrap();
        store.ask(Operation::Remove(package.clone()));
        assert!(matches!(store.confirm.as_ref(), Some(Operation::Remove(_))));
        store.remove_recursive = true;
        store.ask(Operation::Remove(package.clone()));
        assert!(!store.remove_recursive, "a new dialog starts unchecked");
        assert!(has_removal(&Operation::Remove(package.clone())));
        assert!(has_removal(&Operation::RemoveRecursive(package.clone())));
        assert!(has_removal(&Operation::Batch {
            install: vec![],
            remove: vec![package.clone()],
            remove_recursive: false,
        }));
        assert!(!has_removal(&Operation::Batch {
            install: vec![package.clone()],
            remove: vec![],
            remove_recursive: false,
        }));
        assert!(!has_removal(&Operation::Upgrade));
        assert!(matches!(
            with_recursion(Operation::Remove(package.clone()), true),
            Operation::RemoveRecursive(_)
        ));
        assert!(matches!(
            with_recursion(Operation::Remove(package.clone()), false),
            Operation::Remove(_)
        ));
        let batch = Operation::Batch {
            install: vec![package.clone()],
            remove: vec![package.clone()],
            remove_recursive: false,
        };
        match with_recursion(batch, true) {
            Operation::Batch {
                remove_recursive, ..
            } => assert!(remove_recursive),
            other => panic!("expected a batch operation, got {other:?}"),
        }
        let ctx = egui::Context::default();
        design::install(&ctx);
        let mut checked = false;
        let mut rect = egui::Rect::NOTHING;
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            rect = design::checkbox_row(ui, &mut checked, "Remover também os dependentes").rect;
        });
        output.textures_delta.clear();
        for pressed in [true, false] {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    events: vec![
                        egui::Event::PointerMoved(rect.center()),
                        egui::Event::PointerButton {
                            pos: rect.center(),
                            button: egui::PointerButton::Primary,
                            pressed,
                            modifiers: egui::Modifiers::NONE,
                        },
                    ],
                    ..Default::default()
                },
                |ui| {
                    design::checkbox_row(ui, &mut checked, "Remover também os dependentes");
                },
            );
            output.textures_delta.clear();
        }
        assert!(checked, "the checkbox toggles the clean removal");
    }
    #[test]
    fn aur_package_page_shows_the_comments_without_duplicate_ids() {
        let ctx = egui::Context::default();
        design::install(&ctx);
        let mut store = demo();
        store.lang = Lang::PtBr;
        store.open_demo_package("spotify");
        let package = store.selected.clone().unwrap();
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1100.0, 2600.0),
                )),
                ..Default::default()
            },
            |ui| store.package_page(ui, &package),
        );
        output.textures_delta.clear();
        assert!(
            !output
                .shapes
                .iter()
                .any(|clipped| id_diagnostics(&clipped.shape)),
            "two comments with a command must not share widget ids"
        );
        let mut texts = Vec::new();
        for clipped in &output.shapes {
            collect_text(&clipped.shape, &mut texts);
        }
        for expected in [
            "Comentários do AUR",
            "FIXADO",
            "EDITADO",
            "yay -Sc && yay -Syu",
            "Ver no AUR",
        ] {
            assert!(shows(&texts, expected), "missing {expected}: {texts:?}");
        }
        // Os pacotes dos repositórios oficiais não ganham a seção.
        store.open_demo_package("gimp");
        let package = store.selected.clone().unwrap();
        let texts = render(&ctx, |ui| store.package_page(ui, &package));
        assert!(
            !shows(&texts, "Comentários do AUR"),
            "official packages have no comments: {texts:?}"
        );
    }
    #[test]
    fn package_page_shows_aur_callouts_information_and_actions() {
        let ctx = egui::Context::default();
        design::install(&ctx);
        let mut store = demo();
        store.lang = Lang::PtBr;
        store.catalog = catalog::demo(
            store
                .demo_packages
                .iter()
                .filter(|p| p.source != Source::Aur && p.is_app)
                .cloned()
                .collect(),
        );
        store.open_demo_package("spotify");
        assert!(store.details.is_some(), "the demo resolves details at once");
        assert!(!store.details_loading);
        let package = store.selected.clone().unwrap();
        let texts = render(&ctx, |ui| store.package_page(ui, &package));
        for expected in [
            "Explorar",
            "Spotify",
            "VOTOS",
            "2140",
            "POPULARIDADE",
            "2.31",
            "Pacote da comunidade AUR",
            "desatualizado no AUR",
            "órfão no AUR",
            "Mantenedor",
            "Dependências opcionais",
            "Informação",
            "Comando de instalação",
            "yay -S --aur --sudoloop spotify",
        ] {
            assert!(shows(&texts, expected), "missing {expected}: {texts:?}");
        }
        assert!(
            !shows(&texts, "LICENÇA"),
            "the strip trades the license for the AUR numbers: {texts:?}"
        );
        store.open_demo_package("visual-studio-code-bin");
        let package = store.selected.clone().unwrap();
        let details = store.details.clone().unwrap();
        assert_eq!(
            details
                .aur
                .as_ref()
                .and_then(|aur| aur.maintainer.as_deref()),
            Some("demo")
        );
        assert!(
            details.aur.as_ref().unwrap().out_of_date.is_none(),
            "only the orphaned demo package is flagged"
        );
        let texts = render(&ctx, |ui| store.package_page(ui, &package));
        assert!(shows(&texts, "demo"), "{texts:?}");
        assert!(
            !shows(&texts, "desatualizado no AUR"),
            "a package that is not flagged shows no out of date callout: {texts:?}"
        );
        store.open_demo_package("gimp");
        let package = store.selected.clone().unwrap();
        let texts = render(&ctx, |ui| store.package_page(ui, &package));
        for expected in [
            "REPOSITÓRIO",
            "extra",
            "Oficial",
            "LICENÇA",
            "GPL-3.0-or-later",
            "Mantenedor",
            "Necessário para",
            "gimp-plugin-gmic",
            "sudo pacman -Syu extra/gimp",
        ] {
            assert!(shows(&texts, expected), "missing {expected}: {texts:?}");
        }
        assert!(
            !shows(&texts, "Pacote da comunidade AUR"),
            "an official package shows no AUR context"
        );
        store
            .installed_versions
            .insert("firefox".into(), "1.0.1".into());
        store.open_demo_package("firefox");
        let package = store.selected.clone().unwrap();
        assert!(
            package.desktop_file.is_some(),
            "installed apps can be opened"
        );
        let texts = render(&ctx, |ui| store.package_page(ui, &package));
        for expected in ["Remover", "Abrir", "1.0.1 instalado"] {
            assert!(shows(&texts, expected), "missing {expected}: {texts:?}");
        }
        store.launch(package.desktop_file.as_deref().unwrap());
        assert_eq!(store.toast_text(), Some(store.s().status_demo_noop));
        assert!(store.error.is_none());
    }
    /// A ação principal é atualizar quando há versão nova e remover quando é a
    /// única coisa que existe para fazer.
    #[test]
    fn package_page_picks_the_primary_action() {
        let ctx = egui::Context::default();
        design::install(&ctx);
        let mut store = demo();
        store.lang = Lang::PtBr;
        store
            .installed_versions
            .insert("firefox".into(), "1.0.1".into());
        let mut update = fixtures().remove(0);
        update.version = "1.0.2".into();
        update.installed_version = Some("1.0.1".into());
        store.updates = vec![update];
        store.reindex_updates();
        store.open_demo_package("firefox");
        let package = store.selected.clone().unwrap();
        assert!(store.available_update(&package).is_some());
        let texts = render(&ctx, |ui| store.package_page(ui, &package));
        assert!(shows(&texts, "Atualizar"), "{texts:?}");
        assert!(!shows(&texts, "Remover"), "{texts:?}");
        store.updates.clear();
        store.reindex_updates();
        assert!(store.available_update(&package).is_none());
        let texts = render(&ctx, |ui| store.package_page(ui, &package));
        assert!(
            shows(&texts, "Remover"),
            "remove is the primary action: {texts:?}"
        );
        assert!(!shows(&texts, "Atualizar"), "{texts:?}");
    }
    /// O menu dos três pontos reúne as ações secundárias, sem repetir a que já
    /// está no cabeçalho.
    #[test]
    fn package_actions_menu_lists_the_secondary_actions() {
        let ctx = egui::Context::default();
        design::install(&ctx);
        let mut store = demo();
        store.lang = Lang::PtBr;
        let package = store.demo_packages[0].clone();
        let mut chosen = None;
        let texts = render(&ctx, |ui| {
            chosen = store.package_actions_menu(
                ui,
                &package,
                true,
                false,
                Some("sudo pacman -Syu extra/firefox"),
                Some("https://www.mozilla.org/firefox/"),
            );
        });
        for expected in [
            "Remover",
            "Adicionar à fila",
            "Copiar comando de instalação",
            "Site oficial",
        ] {
            assert!(shows(&texts, expected), "missing {expected}: {texts:?}");
        }
        assert!(chosen.is_none(), "only a click picks an action");
        let mut in_queue = None;
        let texts = render(&ctx, |ui| {
            in_queue = store.package_actions_menu(ui, &package, false, true, None, None);
        });
        assert!(shows(&texts, "Remover da fila"), "{texts:?}");
        assert!(
            !texts.iter().any(|text| text == "Remover"),
            "the primary action is not repeated: {texts:?}"
        );
        assert!(
            !shows(&texts, "Copiar comando"),
            "no command, no copy entry: {texts:?}"
        );
        assert!(in_queue.is_none());
    }
    /// Numa janela estreita a faixa dispensa a licença em vez de cortar o valor.
    #[test]
    fn the_info_strip_drops_the_optional_column_before_cutting_values() {
        let s = &i18n::EN;
        let package = fixtures().remove(0);
        let details = demo_details(&package);
        let columns = info_columns(&package, Some(&details), None, Lang::En, s);
        let labels = |shown: &[&StatColumn]| -> Vec<&'static str> {
            shown.iter().map(|column| column.label).collect()
        };
        // Na largura do protótipo as cinco colunas cabem.
        assert_eq!(fitted_columns(&columns, 804.0).len(), 5);
        // Nos 504 px de conteúdo de uma janela de 800 px a licença sai.
        let narrow = fitted_columns(&columns, 504.0);
        assert_eq!(
            labels(&narrow),
            vec![
                s.stat_version,
                s.stat_size,
                s.stat_repository,
                s.stat_updated
            ]
        );
        assert!(504.0 / (narrow.len() as f32) >= STAT_MIN_COLUMN_WIDTH);
        // Uma janela larga mantém tudo.
        assert_eq!(fitted_columns(&columns, 1400.0).len(), 5);
    }
    /// A versão à direita some antes do texto da linha e, nas atualizações, a
    /// versão nova tenta ficar antes de sumir.
    #[test]
    fn the_update_row_keeps_the_new_version_before_dropping_it() {
        // Janela larga: a versão instalada e a nova cabem.
        assert!(version_fits(800.0, 70.0, 240.0));
        // Janela de 800 px: só a versão nova cabe no lugar do par.
        let narrow = 504.0;
        assert!(!version_fits(narrow, 70.0, 300.0));
        assert!(version_fits(narrow, 70.0, 140.0));
        // Janela de 600 px: nem a versão nova cabe.
        assert!(!version_fits(304.0, 70.0, 140.0));
    }
    /// A faixa escolhe as colunas pelos dados reais e marca com um traço o que
    /// ainda não chegou do backend.
    #[test]
    fn info_strip_picks_columns_from_the_available_data() {
        let s = &i18n::EN;
        let official = fixtures().remove(0);
        let pt = |columns: &[StatColumn]| -> Vec<String> {
            columns
                .iter()
                .map(|column| format!("{}={}|{}", column.label, column.value, column.sub))
                .collect()
        };
        let labels = |columns: &[StatColumn]| -> Vec<&'static str> {
            columns.iter().map(|column| column.label).collect()
        };
        // Instalado com atualização disponível: a versão nova e a instalada.
        let update = Package {
            version: "1.0.3".into(),
            ..official.clone()
        };
        let details = demo_details(&official);
        let columns = info_columns(&official, Some(&details), Some(&update), Lang::En, s);
        assert_eq!(
            labels(&columns),
            vec![
                s.stat_version,
                s.stat_size,
                s.stat_repository,
                s.stat_license,
                s.stat_updated
            ]
        );
        assert_eq!(pt(&columns)[0], "Version=1.0.3|1.0.1 installed");
        assert_eq!(pt(&columns)[1], "Size=48.7 MiB|12.4 MiB download");
        assert_eq!(pt(&columns)[2], "Repository=extra|Official");
        assert_eq!(pt(&columns)[3], "License=GPL-3.0-or-later|");
        assert_eq!(pt(&columns)[4], "Updated=May 14|2025");
        // Instalado na versão disponível: a versão não se repete embaixo.
        let installed = Package {
            installed_version: Some("1.0.2".into()),
            ..official.clone()
        };
        let columns = info_columns(&installed, Some(&details), None, Lang::En, s);
        assert_eq!(pt(&columns)[0], "Version=1.0.2|");
        // Sem detalhes: só a versão é conhecida, o resto fica como traço.
        let columns = info_columns(&official, None, None, Lang::En, s);
        assert_eq!(
            pt(&columns),
            vec![
                "Version=1.0.2|1.0.1 installed",
                "Size=-|",
                "Repository=extra|Official",
                "License=-|",
                "Updated=-|",
            ]
        );
        // AUR: votos e popularidade entram no lugar de origem e licença.
        let mut aur = official.clone();
        aur.source = Source::Aur;
        aur.installed_version = None;
        let mut aur_details = demo_details(&aur);
        aur_details.licenses = vec!["MIT".into()];
        let columns = info_columns(&aur, Some(&aur_details), None, Lang::En, s);
        assert_eq!(
            pt(&columns),
            vec![
                "Version=1.0.2|",
                "Size=48.7 MiB|",
                "Votes=980|",
                "Popularity=1.42|",
                "Updated=Mar 26|2025",
            ]
        );
        // Várias licenças: a primeira na frente e as outras na linha de apoio.
        let mut licensed = details.clone();
        licensed.licenses = vec!["MIT".into(), "Apache".into(), "BSD".into()];
        let columns = info_columns(&official, Some(&licensed), None, Lang::En, s);
        assert_eq!(pt(&columns)[3], "License=MIT|+2 more");
        // Local: a origem é externa e a data vem do pacote instalado.
        let mut local = official.clone();
        local.source = Source::Local;
        let mut local_details = PackageDetails {
            build_date: Some("Tue 21 Nov 2023".into()),
            ..PackageDetails::default()
        };
        let columns = info_columns(&local, Some(&local_details), None, Lang::En, s);
        assert_eq!(pt(&columns)[2], "Repository=local|External source");
        assert_eq!(pt(&columns)[4], "Updated=Nov 21|2023");
        local_details.build_date = Some("14/05/2025".into());
        let columns = info_columns(&local, Some(&local_details), None, Lang::En, s);
        assert_eq!(
            pt(&columns)[4],
            "Updated=14/05/2025|",
            "an unknown date format is shown as the backend sent it"
        );
        assert_eq!(parse_build_date("2025-05-14"), Some((2025, 5, 14)));
        assert_eq!(parse_build_date("Tue 21 Nov 2023"), Some((2023, 11, 21)));
        assert_eq!(parse_build_date("sem data"), None);
    }
    #[test]
    fn stale_details_and_screenshots_are_discarded() {
        let ctx = egui::Context::default();
        design::install(&ctx);
        let mut store = demo();
        store.open_demo_package("gimp");
        let request = store.details_request_id;
        assert!(store.details.is_some());
        store
            .sender
            .send(Message::Details(request - 1, Ok(PackageDetails::default())))
            .unwrap();
        store.receive();
        assert!(store.details.is_some(), "a stale response is ignored");
        store
            .sender
            .send(Message::Screenshot(
                "spotify".into(),
                "https://example.org/other.png".into(),
                Ok(png()),
            ))
            .unwrap();
        store.receive();
        assert!(
            store.screenshots.is_empty(),
            "another package's screenshot is ignored"
        );
        for index in 0..6 {
            store
                .sender
                .send(Message::Screenshot(
                    "gimp".into(),
                    format!("https://example.org/{index}.png"),
                    Ok(png()),
                ))
                .unwrap();
            store.receive();
        }
        assert_eq!(
            store.screenshots.len(),
            SCREENSHOT_LIMIT,
            "the texture cache stays bounded"
        );
        let texture = store.screenshots[0].1.clone();
        let texts = render(&ctx, |ui| {
            ui.label("screenshots");
            ui.add(egui::Image::new((texture.id(), texture.size_vec2())));
        });
        assert!(shows(&texts, "screenshots"));
        store.close_package();
        assert!(store.screenshots.is_empty(), "closing frees the textures");
        store
            .sender
            .send(Message::Details(
                store.details_request_id,
                Err("falhou".into()),
            ))
            .unwrap();
        store.receive();
        assert!(store.details.is_none());
        assert_eq!(store.details_error.as_deref(), Some("falhou"));
    }
    fn png() -> Vec<u8> {
        include_bytes!("../assets/icons/pacmanager.png").to_vec()
    }
    #[test]
    fn screenshots_decode_dates_and_optional_dependency_resolution() {
        let ctx = egui::Context::default();
        design::install(&ctx);
        let texture = decode_screenshot(&ctx, "https://example.org/a.png", &png())
            .expect("the bundled PNG decodes");
        assert!(texture.size()[0] > 0);
        assert!(decode_screenshot(&ctx, "https://example.org/b.png", b"not a png").is_err());
        let mut store = demo();
        store.lang = Lang::PtBr;
        store.install_optional("gimp");
        assert!(matches!(store.confirm.take(), Some(Operation::Install(p)) if p.name == "gimp"));
        store
            .sender
            .send(Message::OptionalDep("ghost".into(), None))
            .unwrap();
        store.receive();
        assert!(
            store.error.as_deref().is_some_and(|e| e.contains("ghost")),
            "an unknown optional dependency reports the name"
        );
        store
            .installed_versions
            .insert("firefox".into(), "1.0.1".into());
        store.confirm = None;
        store.install_optional("firefox");
        assert!(
            store.confirm.is_none(),
            "an installed optional dependency is not offered again"
        );
    }
    #[test]
    fn update_refresh_never_needs_a_terminal_in_demo_mode() {
        let mut store = demo();
        assert!(store.capabilities.as_ref().unwrap().checkupdates);
        store.refresh_updates();
        assert_eq!(store.toast_text(), Some(store.s().status_demo_noop));
        assert!(store.receiver.try_recv().is_err());
        assert!(!store.updates_loading);
        assert!(store.allowed(&Operation::Upgrade));
    }

    #[test]
    fn full_screen_renders_every_tab_and_modal_without_id_conflicts() {
        use eframe::App as _;
        let ctx = egui::Context::default();
        design::install(&ctx);
        let mut store = demo();
        store.lang = Lang::PtBr;
        store.catalog = catalog::demo(
            store
                .demo_packages
                .iter()
                .filter(|p| p.source != Source::Aur && p.is_app)
                .cloned()
                .collect(),
        );
        store.results = store.demo_packages.clone();
        store.installed = store
            .demo_packages
            .iter()
            .filter(|p| p.installed_version.is_some())
            .cloned()
            .collect();
        store.installed_versions = store
            .installed
            .iter()
            .filter_map(|p| p.installed_version.clone().map(|v| (p.name.clone(), v)))
            .collect();
        store.updates = store.installed.clone();
        store.reindex_updates();
        store.news = news::demo();
        store.maintenance = Some(maintenance::demo());
        let first = store.demo_packages[0].clone();
        store.toggle_queue(&first);
        let mut frame = eframe::Frame::_new_kittest();
        let render = |store: &mut Store, frame: &mut eframe::Frame| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1100.0, 760.0),
                    )),
                    ..Default::default()
                },
                |ui| store.ui(ui, frame),
            );
            output.textures_delta.clear();
            let mut texts = Vec::new();
            for clipped in &output.shapes {
                collect_text(&clipped.shape, &mut texts);
            }
            assert!(
                !output.shapes.iter().any(|s| id_diagnostics(&s.shape)),
                "duplicate widget ids on {:?}",
                store.tab
            );
            texts
        };
        for tab in [
            Tab::Explore,
            Tab::Categories,
            Tab::Installed,
            Tab::Updates,
            Tab::News,
            Tab::Maintenance,
        ] {
            store.tab = tab;
            let texts = render(&mut store, &mut frame);
            assert!(shows(&texts, "PacManager"), "the sidebar is drawn");
            assert!(shows(&texts, "Ajustes"), "settings live in the sidebar");
            if tab == Tab::Updates {
                assert!(shows(&texts, "Notícias do Arch"), "{texts:?}");
            }
            if tab == Tab::News {
                assert!(shows(&texts, "Notícias"), "{texts:?}");
                assert!(shows(&texts, &store.news.items[0].title), "{texts:?}");
            }
            if tab == Tab::Maintenance {
                assert!(shows(&texts, "Pacotes órfãos"), "{texts:?}");
            }
        }
        assert!(shows(&render(&mut store, &mut frame), "Fila"));
        store.queue_review = true;
        render(&mut store, &mut frame);
        store.queue_review = false;
        store.tab = Tab::Installed;
        let first = store.demo_packages[0].clone();
        store.ask(Operation::Remove(first.clone()));
        assert!(has_removal(store.confirm.as_ref().unwrap()));
        render(&mut store, &mut frame);
        store.confirm = None;
        store.open_demo_package("gimp");
        let texts = render(&mut store, &mut frame);
        assert!(
            shows(&texts, "VERSÃO"),
            "the package page renders: {texts:?}"
        );
        assert!(shows(&texts, "Descrição"), "the long description renders");
        assert!(shows(&texts, "Site oficial"), "the homepage link renders");
        assert!(
            shows(&texts, "Informação"),
            "the information column renders"
        );
        store.close_package();
    }
    #[test]
    fn update_requires_matching_source_or_local_aur() {
        let mut store = demo();
        let mut package = store.demo_packages[0].clone();
        package.source = Source::Aur;
        store.updates = vec![package.clone()];
        store.reindex_updates();
        assert!(store.available_update(&store.demo_packages[0]).is_none());
        package.source = Source::Local;
        assert!(matches!(
            store.available_update(&package).map(|p| &p.source),
            Some(Source::Aur)
        ));
        package.name = "unknown".into();
        assert!(store.available_update(&package).is_none());
    }
}
