use crate::design;
use eframe::egui::{self, Color32, RichText};
use pacmanager::{
    backend, catalog, config,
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
const MENU_WIDTH: f32 = 228.0;
/// Maximum height of the sidebar preferences menu before it scrolls.
const MENU_HEIGHT: f32 = 380.0;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Tab {
    Explore,
    Installed,
    Updates,
    Categories,
    Maintenance,
}
enum Message {
    Capabilities(Capabilities),
    Catalog(Result<catalog::Catalog, String>),
    Installed(Result<Vec<Package>, String>),
    Updates(Result<(Vec<Package>, Option<String>), String>),
    Search(u64, Result<(Vec<Package>, Option<String>), String>),
    Operation(Result<(), String>),
    News(Result<news::NewsFeed, String>),
    Details(u64, Result<PackageDetails, String>),
    Screenshot(String, String, Result<Vec<u8>, String>),
    OptionalDep(String, Option<Package>),
    Maintenance(maintenance::MaintenanceReport),
}
pub struct Store {
    demo: bool,
    ctx: egui::Context,
    config: config::Config,
    lang: Lang,
    tab: Tab,
    query: String,
    aur: bool,
    all: bool,
    installed: Vec<Package>,
    installed_versions: HashMap<String, String>,
    updates: Vec<Package>,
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
    status: String,
    error: Option<String>,
    selected: Option<Package>,
    confirm: Option<Operation>,
    remove_recursive: bool,
    queue_install: Vec<Package>,
    queue_remove: Vec<Package>,
    queue_review: bool,
    pending_batch: bool,
    news: news::NewsFeed,
    news_loading: bool,
    news_dismissed: bool,
    news_expanded: bool,
    maintenance: Option<maintenance::MaintenanceReport>,
    maintenance_loading: bool,
    details: Option<PackageDetails>,
    details_error: Option<String>,
    details_loading: bool,
    details_request_id: u64,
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
        app.config = config;
        app.lang = lang;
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
            lang: i18n::resolve_lang(LangPreference::System),
            tab: Tab::Explore,
            query: String::new(),
            aur: false,
            all: false,
            installed: vec![],
            installed_versions: HashMap::new(),
            updates: vec![],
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
            status: String::new(),
            error: None,
            selected: None,
            confirm: None,
            remove_recursive: false,
            queue_install: vec![],
            queue_remove: vec![],
            queue_review: false,
            pending_batch: false,
            news: news::NewsFeed::default(),
            news_loading: false,
            news_dismissed: false,
            news_expanded: false,
            maintenance: None,
            maintenance_loading: false,
            details: None,
            details_error: None,
            details_loading: false,
            details_request_id: 0,
            deps_expanded: false,
            screenshots: vec![],
            screenshots_pending: HashSet::new(),
        }
    }
    /// Interface text for the language in use.
    fn s(&self) -> &'static i18n::Strings {
        self.lang.strings()
    }
    /// Applies a language, optionally persisting it, and reloads the catalog
    /// when it is not running against demo fixtures.
    pub fn apply_language(&mut self, preference: LangPreference, persist: bool) {
        self.config.language = preference;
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
    fn set_theme(&mut self, theme: config::ThemeSetting) {
        self.config.theme = theme;
        if let Err(error) = design::set_theme(&self.ctx, theme_preference(theme), false) {
            self.error = Some(error);
        }
        self.save_config();
    }
    fn save_config(&mut self) {
        if self.demo {
            return;
        }
        if let Err(error) = config::save(&self.config) {
            self.error = Some(error);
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
    pub fn open_demo_confirmation(&mut self) {
        if !self.demo {
            return;
        }
        let operation = match self.selected.clone() {
            Some(package) => match self.available_update(&package).cloned() {
                Some(update) => Operation::Update(update),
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
        self.deps_expanded = false;
        self.screenshots.clear();
        self.screenshots_pending.clear();
    }
    fn open_package(&mut self, mut package: Package) {
        package.installed_version = self.installed_versions.get(&package.name).cloned();
        let name = package.name.clone();
        self.selected = Some(package.clone());
        self.details = None;
        self.details_error = None;
        self.details_loading = true;
        self.details_request_id += 1;
        self.deps_expanded = false;
        self.screenshots.clear();
        self.screenshots_pending.clear();
        if self.demo {
            self.details = Some(demo_details(&package));
            self.details_loading = false;
            return;
        }
        let request_id = self.details_request_id;
        self.worker(move || Message::Details(request_id, backend::package_details(&package)));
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
    pub fn open_demo_tab(&mut self, tab: &str) {
        if self.demo {
            self.tab = match tab {
                "installed" => Tab::Installed,
                "updates" => Tab::Updates,
                "categories" => Tab::Categories,
                "maintenance" => Tab::Maintenance,
                _ => Tab::Explore,
            };
        }
    }
    fn package_page(&mut self, ui: &mut egui::Ui, package: &Package) {
        let s = self.s();
        if design::back_button_labeled(ui, s.back)
            .on_hover_text(s.back_tooltip)
            .clicked()
        {
            self.close_package();
            return;
        }
        ui.add_space(18.0);
        if let Some(error) = &self.error {
            design::callout(ui, design::Notice::Error, error);
            ui.add_space(10.0);
        }
        let update = self.available_update(package).cloned();
        let colors = design::palette(ui.ctx());
        let installed = package.installed_version.is_some();
        let queued = self.queued_install(&package.name) || self.queued_remove(&package.name);
        egui::ScrollArea::vertical()
            .id_salt("package_page")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.horizontal_top(|ui| {
                    design::app_icon_static(ui, package, 112.0);
                    ui.add_space(14.0);
                    ui.vertical(|ui| {
                        ui.add_space(8.0);
                        ui.spacing_mut().item_spacing.y = 4.0;
                        ui.add(
                            egui::Label::new(design::heading(display_name(package), 30.0)).wrap(),
                        );
                        ui.add(
                            egui::Label::new(
                                RichText::new(tagline(package))
                                    .size(15.0)
                                    .color(colors.secondary),
                            )
                            .wrap(),
                        );
                        ui.add_space(14.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = egui::vec2(8.0, 8.0);
                            let operation = if let Some(available) = &update {
                                Some(Operation::Update(available.clone()))
                            } else if installed {
                                None
                            } else {
                                Some(Operation::Install(package.clone()))
                            };
                            if let Some(operation) = operation {
                                let label = if matches!(operation, Operation::Update(_)) {
                                    s.update
                                } else {
                                    s.install
                                };
                                if design::pill_tone(
                                    ui,
                                    label,
                                    self.allowed(&operation) && !self.updates_loading,
                                    design::Tone::Primary,
                                    96.0,
                                )
                                .clicked()
                                {
                                    self.ask(operation);
                                }
                            }
                            if installed {
                                if design::pill_tone(
                                    ui,
                                    s.remove,
                                    self.allowed(&Operation::Remove(package.clone())),
                                    design::Tone::Secondary,
                                    96.0,
                                )
                                .clicked()
                                {
                                    self.ask(Operation::Remove(package.clone()));
                                }
                                if let Some(desktop) = package.desktop_file.clone()
                                    && design::pill_tone(
                                        ui,
                                        s.open,
                                        !self.running,
                                        design::Tone::Secondary,
                                        0.0,
                                    )
                                    .on_hover_text(s.open_app)
                                    .clicked()
                                {
                                    self.launch(&desktop);
                                }
                            }
                            let queue = design::pill_toggle(
                                ui,
                                if queued { s.in_queue } else { s.add_to_queue },
                                !self.running,
                                queued,
                                0.0,
                            );
                            if queue.clicked() {
                                self.toggle_queue(package);
                            }
                            if installed && update.is_none() {
                                let font = egui::FontId::proportional(13.0);
                                let galley = ui.painter().layout_no_wrap(
                                    s.installed_label.into(),
                                    font,
                                    colors.secondary,
                                );
                                let (badge_rect, _) = ui.allocate_exact_size(
                                    egui::vec2(galley.size().x + 24.0, 28.0),
                                    egui::Sense::hover(),
                                );
                                let mut icon_ui = ui.new_child(egui::UiBuilder::new().max_rect(
                                    egui::Rect::from_center_size(
                                        egui::pos2(badge_rect.left() + 11.0, badge_rect.center().y),
                                        egui::vec2(14.0, 14.0),
                                    ),
                                ));
                                icon_ui.visuals_mut().override_text_color = Some(colors.secondary);
                                design::line_icon(&mut icon_ui, design::NavIcon::Check, 14.0);
                                ui.painter().galley(
                                    egui::pos2(
                                        badge_rect.left() + 22.0,
                                        badge_rect.center().y - galley.size().y * 0.5,
                                    ),
                                    galley,
                                    colors.secondary,
                                );
                            }
                        });
                    });
                });
                ui.add_space(26.0);
                let available = if package.source == Source::Local && update.is_none() {
                    s.not_found.to_owned()
                } else {
                    update.as_ref().unwrap_or(package).version.clone()
                };
                let row1 = [
                    (s.meta_package, package.name.clone()),
                    (
                        s.meta_installed,
                        package
                            .installed_version
                            .clone()
                            .unwrap_or_else(|| s.not_installed.to_owned()),
                    ),
                    (s.meta_available, available),
                    (s.meta_source, source_label(&package.source, s)),
                ];
                let mut row2: Vec<(&str, String)> = Vec::new();
                if let Some(details) = &self.details {
                    if let Some(size) = &details.download_size {
                        row2.push((s.meta_download_size, size.clone()));
                    }
                    if let Some(size) = &details.installed_size {
                        row2.push((s.meta_installed_size, size.clone()));
                    }
                    if !details.licenses.is_empty() {
                        row2.push((s.meta_license, details.licenses.join(", ")));
                    }
                    if let Some(packager) = &details.packager {
                        row2.push((s.meta_maintainer, packager.clone()));
                    }
                    if let Some(date) = &details.build_date {
                        row2.push((s.meta_updated, date.clone()));
                    }
                }
                metadata_rows_card(ui, &row1, &row2);
                if package.source == Source::Local {
                    ui.add_space(12.0);
                    design::callout(ui, design::Notice::Info, s.local_origin_notice);
                }
                if package.source == Source::Aur {
                    ui.add_space(12.0);
                    aur_notice_card(
                        ui,
                        self.details
                            .as_ref()
                            .and_then(|details| details.aur.as_ref()),
                        s,
                    );
                }
                ui.add_space(12.0);
                if self.details_loading {
                    ui.horizontal(|ui| {
                        ui.add(egui::Spinner::new().size(14.0));
                        ui.label(
                            RichText::new(s.loading_details)
                                .size(12.0)
                                .color(colors.secondary),
                        );
                    });
                }
                if let Some(details) = self.details.clone() {
                    self.details_card(ui, package, &details, s);
                }
                if let Some(error) = self.details_error.clone() {
                    ui.add_space(6.0);
                    ui.label(RichText::new(error).size(12.0).color(colors.secondary));
                }
                let related = related_indices(&self.catalog, &package.name);
                if !related.is_empty() {
                    ui.add_space(32.0);
                    ui.label(design::heading(s.section_related, 20.0));
                    ui.add_space(6.0);
                    self.catalog_grid(ui, &related, "related");
                }
                ui.add_space(28.0);
            });
    }
    /// Metadata, AUR context, description, screenshots and dependencies that
    /// arrive after the page is already visible.
    fn details_card(
        &mut self,
        ui: &mut egui::Ui,
        package: &Package,
        details: &PackageDetails,
        s: &'static i18n::Strings,
    ) {
        let colors = design::palette(ui.ctx());
        let mut opened = None;
        let mut optional = None;
        let mut links: Vec<(String, String)> = Vec::new();
        let homepage = details.url.clone().or_else(|| {
            self.catalog
                .metadata
                .get(&package.name)
                .and_then(|metadata| metadata.homepage.clone())
        });
        if let Some(url) = homepage {
            links.push((s.link_homepage.to_owned(), url));
        }
        if let Some(aur) = &details.aur {
            links.push((
                s.aur_view_page.to_owned(),
                format!("https://aur.archlinux.org/packages/{}", aur.pkgbase),
            ));
            links.push((
                s.aur_view_pkgbuild.to_owned(),
                format!(
                    "https://aur.archlinux.org/cgit/aur.git/tree/PKGBUILD?h={}",
                    aur.pkgbase
                ),
            ));
        }
        if !links.is_empty() {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(16.0, 8.0);
                for (label, url) in &links {
                    if design::link_button(ui, label).clicked() {
                        opened = Some(url.clone());
                    }
                }
            });
        }
        if let Some(aur) = &details.aur {
            let mut stats = vec![
                format!("{} {}", s.aur_votes, aur.num_votes),
                format!("{} {:.2}", s.aur_popularity, aur.popularity),
            ];
            if let Some(maintainer) = &aur.maintainer {
                stats.push(format!("{} {maintainer}", s.label_maintainer));
            }
            if let Some(modified) = aur.last_modified {
                stats.push(format!("{} {}", s.label_updated, format_date(modified)));
            }
            ui.add_space(6.0);
            ui.label(
                RichText::new(stats.join("  ·  "))
                    .size(12.0)
                    .color(colors.secondary),
            );
        }
        let long_description = self
            .catalog
            .metadata
            .get(&package.name)
            .and_then(|metadata| metadata.long_description.clone());
        let has_body = long_description.is_some()
            || !self.screenshots.is_empty()
            || !details.optional_deps.is_empty()
            || !details.required_by.is_empty()
            || !details.depends_on.is_empty();
        if has_body && (!links.is_empty() || details.aur.is_some()) {
            ui.add_space(16.0);
            let y = ui.cursor().top();
            ui.painter().hline(
                ui.available_rect_before_wrap().x_range(),
                y,
                egui::Stroke::new(1.0, colors.separator),
            );
            ui.add_space(16.0);
        }
        if let Some(description) = long_description {
            ui.label(design::heading(s.section_description, 20.0));
            ui.add_space(6.0);
            let measure = ui.available_width().min(720.0);
            ui.allocate_ui(egui::vec2(measure, 0.0), |ui| {
                ui.add(egui::Label::new(RichText::new(description).size(13.0)).wrap());
            });
        }
        if !self.screenshots.is_empty() {
            ui.add_space(24.0);
            ui.label(design::heading(s.section_screenshots, 20.0));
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
        if !details.optional_deps.is_empty() {
            ui.add_space(24.0);
            ui.label(design::heading(s.section_optional_deps, 20.0));
            ui.add_space(8.0);
            design::card_frame(ui.ctx()).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = 0.0;
                for (index, dependency) in details.optional_deps.iter().enumerate() {
                    if index > 0 {
                        let y = ui.cursor().top();
                        ui.painter().hline(
                            ui.available_rect_before_wrap().x_range(),
                            y,
                            egui::Stroke::new(1.0, colors.separator),
                        );
                    }
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 12.0;
                        ui.set_min_height(24.0);
                        ui.label(RichText::new(&dependency.package).size(13.0).strong());
                        let button_reserve = 92.0;
                        let desc_max = (ui.available_width() - button_reserve).max(40.0);
                        if !dependency.description.is_empty() {
                            ui.allocate_ui_with_layout(
                                egui::vec2(desc_max.min(ui.available_width()), 20.0),
                                egui::Layout::left_to_right(egui::Align::Center),
                                |ui| {
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(&dependency.description)
                                                .size(12.5)
                                                .color(colors.secondary),
                                        )
                                        .truncate(),
                                    );
                                },
                            );
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if dependency.installed {
                                design::tag(ui, s.installed_badge, design::Notice::Info);
                            } else if design::small_pill(ui, s.install, true, false).clicked() {
                                optional = Some(dependency.package.clone());
                            }
                        });
                    });
                    ui.add_space(8.0);
                }
            });
        }
        if !details.required_by.is_empty() {
            ui.add_space(24.0);
            ui.label(design::heading(s.section_required_by, 20.0));
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(8.0, 8.0);
                for name in &details.required_by {
                    design::neutral_chip(ui, name, false);
                }
            });
        }
        if !details.depends_on.is_empty() {
            const COLLAPSE_LIMIT: usize = 16;
            ui.add_space(24.0);
            ui.label(design::heading(s.section_dependencies, 20.0));
            ui.add_space(8.0);
            let total = details.depends_on.len();
            let visible = if self.deps_expanded {
                total
            } else {
                total.min(COLLAPSE_LIMIT)
            };
            let mut toggle_deps = false;
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
                for dep in details.depends_on.iter().take(visible) {
                    design::neutral_chip(ui, dep, true);
                }
                if total > COLLAPSE_LIMIT {
                    let label = if self.deps_expanded {
                        s.arch_news_hide.to_owned()
                    } else {
                        format!("{} ({total})", s.arch_news_show_all)
                    };
                    if design::subtle_button(ui, &label, true).clicked() {
                        toggle_deps = true;
                    }
                }
            });
            if toggle_deps {
                self.deps_expanded = !self.deps_expanded;
            }
        }
        if let Some(url) = opened {
            self.open_link(&url);
        }
        if let Some(name) = optional {
            self.install_optional(&name);
        }
    }
    fn launch(&mut self, desktop_file: &str) {
        if self.demo {
            self.status = self.s().status_demo_noop.into();
            return;
        }
        if let Err(error) = backend::launch_app(desktop_file) {
            self.error = Some(error);
        }
    }
    fn open_link(&mut self, url: &str) {
        if self.demo {
            self.status = self.s().status_demo_noop.into();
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
    fn catalog_grid(&mut self, ui: &mut egui::Ui, indices: &[usize], section: &str) {
        let columns = columns(ui.available_width());
        let width = (ui.available_width() - (columns - 1) as f32 * 24.0) / columns as f32;
        for row in indices.chunks(columns) {
            let (row_rect, _) = ui
                .allocate_exact_size(egui::vec2(ui.available_width(), 80.0), egui::Sense::hover());
            for (column, &index) in row.iter().enumerate() {
                let rect = egui::Rect::from_min_size(
                    row_rect.min + egui::vec2(column as f32 * (width + 24.0), 0.0),
                    egui::vec2(width, 80.0),
                );
                let package = self.catalog.packages[index].clone();
                let mut child = ui.new_child(
                    egui::UiBuilder::new()
                        .id_salt((section, index))
                        .max_rect(rect),
                );
                self.package_row(&mut child, &package, false);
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
        if ui.rect_contains_pointer(rect) {
            ui.painter()
                .rect_filled(rect, 10.0, design::palette(ui.ctx()).row_hover);
        }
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
                egui::vec2((body_rect.right() - text_left - 4.0).max(1.0), 18.0),
            );
            let mut line_ui = ui.new_child(
                egui::UiBuilder::new()
                    .id_salt(("text", &package.name, line))
                    .max_rect(line_rect),
            );
            let rich = if line == 0 {
                design::heading(&text, size)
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
                self.available_update(package)
                    .cloned()
                    .map(Operation::Update)
                    .or_else(|| (!installed).then(|| Operation::Install(package.clone())))
            })
            .flatten();
        let expanded = self.expanded_packages.contains(&package.name);
        let label = match &op {
            Some(Operation::Update(_)) => s.update,
            Some(_) => s.install,
            None => s.details,
        };
        let queued = self.queued_install(&package.name) || self.queued_remove(&package.name);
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
        if repositories.is_none() && (queued || ui.rect_contains_pointer(rect)) {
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
        if let Some(error) = &self.error {
            design::callout(ui, design::Notice::Error, error);
            ui.add_space(10.0);
        }
        if self.catalog_loading {
            centered_loader(ui);
            return;
        }
        if let Some(error) = &self.catalog_error {
            design::callout(ui, design::Notice::Error, error);
            ui.add_space(10.0);
        }
        let s = self.s();
        if self.catalog.packages.is_empty() {
            design::empty_state(
                ui,
                design::NavIcon::Discover,
                s.empty_explore_title,
                s.empty_explore_body,
            );
            return;
        }
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let popular = if self.catalog.popularity_available {
                    s.section_popular
                } else {
                    s.section_applications
                };
                let indices: Vec<usize> = (0..self.catalog.packages.len()).take(12).collect();
                if !indices.is_empty() {
                    section_header(ui, popular, false, s.see_all);
                    self.catalog_grid(ui, &indices, "featured");
                    ui.add_space(30.0);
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
                    self.catalog_grid(ui, &indices[..indices.len().min(12)], category.id);
                    ui.add_space(30.0);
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
    fn worker(&self, task: impl FnOnce() -> Message + Send + 'static) {
        let tx = self.sender.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(task());
            ctx.request_repaint();
        });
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
            self.status = self.s().status_demo_noop.into();
            return;
        }
        self.load_updates();
    }
    fn load_news(&mut self) {
        if self.demo {
            self.news = news::demo();
            self.news_loading = false;
            return;
        }
        self.news_loading = true;
        self.worker(|| Message::News(news::load()));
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
                        Ok((p, warning)) => {
                            self.updates = p;
                            self.reindex_updates();
                            if warning.is_some() {
                                self.error = warning;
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
                    if let Ok(feed) = result {
                        self.news = feed;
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
                    match result {
                        Ok(()) => {
                            let s = self.s();
                            self.status = s.status_done.into();
                            self.maintenance = None;
                            self.refresh();
                            if self.tab == Tab::Explore {
                                self.search();
                            }
                        }
                        Err(e) => {
                            let s = self.s();
                            self.status = s.status_failed.into();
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
            Operation::Install(package) | Operation::Update(package) => {
                package.source != Source::Local && helper(package)
            }
            Operation::Remove(_)
            | Operation::RemoveRecursive(_)
            | Operation::Upgrade
            | Operation::SyncRepositories => true,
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
            self.status = s.status_demo_noop.into();
            if matches!(operation, Operation::Batch { .. }) {
                self.queue_install.clear();
                self.queue_remove.clear();
            }
            return;
        }
        self.running = true;
        self.error = None;
        self.status = s.status_terminal.into();
        self.pending_batch = matches!(operation, Operation::Batch { .. });
        let config = self.config.clone();
        self.worker(move || Message::Operation(backend::execute_with_config(&operation, &config)));
    }
    /// Secondary preferences live behind a click, never always visible.
    fn preferences_menu(&mut self, button: &egui::Response) {
        let s = self.s();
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
        let theme = self.config.theme;
        let language = self.config.language;
        egui::Popup::menu(button)
            .align(egui::RectAlign::TOP_START)
            .gap(6.0)
            .show(|ui| {
                ui.set_width(MENU_WIDTH);
                egui::ScrollArea::vertical()
                    .max_height(MENU_HEIGHT)
                    .show(ui, |ui| {
                        ui.set_width(MENU_WIDTH - 12.0);
                        ui.spacing_mut().item_spacing.y = 2.0;
                        menu_section(ui, s.pref_theme, false);
                        for (label, value) in [
                            (s.theme_light, config::ThemeSetting::Light),
                            (s.theme_dark, config::ThemeSetting::Dark),
                            (s.theme_system, config::ThemeSetting::System),
                        ] {
                            if design::menu_item(ui, label, theme == value).clicked() {
                                self.set_theme(value);
                                ui.close();
                            }
                        }
                        menu_section(ui, s.pref_language, true);
                        for (label, value) in [
                            (s.lang_system, LangPreference::System),
                            (s.lang_pt, LangPreference::PtBr),
                            (s.lang_en, LangPreference::En),
                        ] {
                            if design::menu_item(ui, label, language == value).clicked() {
                                let persist = !self.demo;
                                self.apply_language(value, persist);
                                ui.close();
                            }
                        }
                        menu_section(ui, s.pref_terminal, true);
                        if design::menu_item(ui, s.pref_auto, terminal.is_none()).clicked() {
                            self.config.terminal = None;
                            self.save_config();
                            ui.close();
                        }
                        for name in &terminals {
                            if design::menu_item(
                                ui,
                                name,
                                terminal.as_deref() == Some(name.as_str()),
                            )
                            .clicked()
                            {
                                self.config.terminal = Some(name.clone());
                                self.save_config();
                                ui.close();
                            }
                        }
                        menu_section(ui, s.pref_aur_helper, true);
                        if design::menu_item(ui, s.pref_auto, helper.is_none()).clicked() {
                            self.config.aur_helper = None;
                            self.save_config();
                            ui.close();
                        }
                        for name in &helpers {
                            if design::menu_item(ui, name, helper.as_deref() == Some(name.as_str()))
                                .clicked()
                            {
                                self.config.aur_helper = Some(name.clone());
                                self.save_config();
                                ui.close();
                            }
                        }
                        ui.add_space(2.0);
                    });
            });
    }
    /// Arch news for the Updates tab, newest first and new items before old
    /// ones, dismissible for this session.
    fn news_card(&mut self, ui: &mut egui::Ui) {
        if self.news_dismissed || self.news.items.is_empty() {
            return;
        }
        let s = self.s();
        let colors = design::palette(ui.ctx());
        let mut items = self.news.items.clone();
        items.sort_by_key(|item| !item.is_new);
        let has_new = items.iter().any(|item| item.is_new);
        let expanded = self.news_expanded;
        let visible = if expanded { items.len() } else { 1 };
        let mut dismissed = false;
        let mut opened = None;
        let mut toggle = false;
        design::card_frame(ui.ctx()).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 4.0;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                ui.scope(|ui| {
                    ui.visuals_mut().override_text_color = Some(colors.blue);
                    design::line_icon(ui, design::NavIcon::News, 18.0);
                });
                ui.label(design::heading(s.arch_news_title, 14.0));
                if has_new {
                    design::tag(ui, s.arch_news_new_badge, design::Notice::Warning);
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    dismissed = design::subtle_button(ui, s.arch_news_dismiss, false).clicked();
                });
            });
            ui.add_space(4.0);
            let divider_y = ui.cursor().top();
            ui.painter().hline(
                ui.available_rect_before_wrap().x_range(),
                divider_y,
                egui::Stroke::new(1.0, colors.separator),
            );
            ui.add_space(6.0);
            let total_items = items.len();
            let measure = ui.available_width().min(680.0);
            for (index, item) in items.iter().take(visible).enumerate() {
                if index > 0 {
                    ui.add_space(6.0);
                    let y = ui.cursor().top();
                    ui.painter().hline(
                        ui.available_rect_before_wrap().x_range(),
                        y,
                        egui::Stroke::new(1.0, colors.separator),
                    );
                    ui.add_space(6.0);
                }
                ui.allocate_ui(egui::vec2(measure, 0.0), |ui| {
                    ui.spacing_mut().item_spacing.y = 3.0;
                    ui.add(egui::Label::new(design::heading(&item.title, 14.5)).wrap());
                    ui.label(
                        RichText::new(&item.published)
                            .size(11.5)
                            .color(colors.secondary),
                    );
                    ui.add_space(2.0);
                    ui.add(
                        egui::Label::new(
                            RichText::new(&item.summary).size(12.5).color(colors.text),
                        )
                        .wrap(),
                    );
                });
                ui.add_space(4.0);
                let is_last = index + 1 == visible;
                ui.horizontal(|ui| {
                    if design::link_button(ui, s.arch_news_read_more).clicked() {
                        opened = Some(item.link.clone());
                    }
                    if is_last && total_items > 1 {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let label = if expanded {
                                s.arch_news_hide
                            } else {
                                s.arch_news_show_all
                            };
                            if design::subtle_button(ui, label, true).clicked() {
                                toggle = true;
                            }
                        });
                    }
                });
            }
        });
        if toggle {
            self.news_expanded = !expanded;
        }
        if let Some(link) = opened {
            self.open_link(&link);
        }
        if dismissed {
            self.news_dismissed = true;
        }
        ui.add_space(18.0);
    }
    fn maintenance_page(&mut self, ui: &mut egui::Ui) {
        let s = self.s();
        let colors = design::palette(ui.ctx());
        let report = self.maintenance.clone();
        let loading = self.maintenance_loading;
        let capabilities = self.capabilities.clone().unwrap_or_default();
        let subtitle = match &report {
            Some(report) if !loading => format!(
                "{} · {} · {}",
                s.subtitle_maintenance,
                self.lang
                    .plural(report.orphans.len(), s.package_one, s.package_many),
                maintenance::format_bytes(cache_total(&report.cache)),
            ),
            _ if loading => s.loading.to_owned(),
            _ => s.subtitle_maintenance.to_owned(),
        };
        let mut reload = false;
        page_header(ui, s.title_maintenance, &subtitle, |ui| {
            if design::pill_tone(ui, s.reload, !loading, design::Tone::Secondary, 0.0).clicked() {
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
                centered_loader(ui);
            }
            return;
        };
        let filter = self.query.trim().to_lowercase();
        let mut operation = None;
        egui::ScrollArea::vertical()
            .id_salt("maintenance")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 16.0;
                let orphans = report.orphans.clone();
                let names: Vec<String> = orphans.iter().map(|orphan| orphan.name.clone()).collect();
                let can_remove =
                    !names.is_empty() && self.allowed(&Operation::RemoveOrphans(names.clone()));
                let orphan_subtitle = if orphans.is_empty() {
                    s.maint_orphans_desc.to_owned()
                } else {
                    format!(
                        "{} · {}",
                        s.maint_orphans_desc,
                        self.lang
                            .plural(orphans.len(), s.package_one, s.package_many)
                    )
                };
                design::card_frame(ui.ctx()).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    let mut remove = false;
                    design::section_card_header(
                        ui,
                        design::NavIcon::Trash,
                        s.maint_orphans_title,
                        &orphan_subtitle,
                        |ui| {
                            remove = design::pill_tone(
                                ui,
                                s.maint_orphans_remove,
                                can_remove,
                                design::Tone::Danger,
                                0.0,
                            )
                            .clicked();
                        },
                    );
                    ui.add_space(10.0);
                    if orphans.is_empty() {
                        ui.label(
                            RichText::new(s.maint_orphans_empty)
                                .size(13.0)
                                .color(colors.secondary),
                        );
                    } else {
                        for (index, orphan) in orphans.iter().enumerate() {
                            if index > 0 {
                                let y = ui.cursor().top();
                                ui.painter().hline(
                                    ui.available_rect_before_wrap().x_range(),
                                    y,
                                    egui::Stroke::new(1.0, colors.separator),
                                );
                            }
                            let row_response = egui::Frame::new()
                                .corner_radius(8)
                                .inner_margin(egui::Margin::symmetric(0, 7))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.spacing_mut().item_spacing.y = 2.0;
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 8.0;
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(&orphan.name).size(13.5).strong(),
                                            )
                                            .truncate(),
                                        );
                                        ui.label(
                                            RichText::new(&orphan.version)
                                                .size(12.0)
                                                .color(colors.secondary),
                                        );
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                ui.label(
                                                    RichText::new(&orphan.installed_size)
                                                        .size(12.0)
                                                        .monospace()
                                                        .color(colors.secondary),
                                                );
                                            },
                                        );
                                    });
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(&orphan.description)
                                                .size(12.0)
                                                .color(colors.secondary),
                                        )
                                        .truncate(),
                                    );
                                })
                                .response;
                            if ui.rect_contains_pointer(row_response.rect) {
                                ui.painter().rect_stroke(
                                    row_response.rect.expand2(egui::vec2(6.0, 0.0)),
                                    8,
                                    egui::Stroke::new(1.0, colors.separator),
                                    egui::StrokeKind::Inside,
                                );
                            }
                        }
                    }
                    if remove {
                        operation = Some(Operation::RemoveOrphans(names.clone()));
                    }
                });
                let cache = report.cache.clone();
                let total = cache_total(&cache);
                design::card_frame(ui.ctx()).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    design::section_card_header(
                        ui,
                        design::NavIcon::Maintenance,
                        s.maint_cache_title,
                        s.maint_cache_desc,
                        |_| {},
                    );
                    ui.add_space(12.0);
                    if total > 0 {
                        let (bar_rect, _) = ui.allocate_exact_size(
                            egui::vec2(ui.available_width(), 6.0),
                            egui::Sense::hover(),
                        );
                        ui.painter().rect_filled(bar_rect, 3.0, colors.control);
                        let pac_ratio = (cache.pacman_bytes as f32 / total as f32).clamp(0.0, 1.0);
                        let pac_width = (bar_rect.width() * pac_ratio).round();
                        if pac_width > 0.0 {
                            let pac_rect = egui::Rect::from_min_size(
                                bar_rect.min,
                                egui::vec2(pac_width, bar_rect.height()),
                            );
                            ui.painter().rect_filled(pac_rect, 3.0, colors.blue);
                        }
                        if cache.aur_bytes > 0 {
                            let gap = if pac_width > 2.0 { 2.0 } else { 0.0 };
                            let aur_left =
                                (bar_rect.left() + pac_width + gap).min(bar_rect.right());
                            if bar_rect.right() - aur_left >= 2.0 {
                                let aur_rect = egui::Rect::from_min_max(
                                    egui::pos2(aur_left, bar_rect.top()),
                                    bar_rect.right_bottom(),
                                );
                                ui.painter().rect_filled(aur_rect, 3.0, colors.warning);
                            }
                        }
                        ui.add_space(10.0);
                    }
                    ui.spacing_mut().item_spacing.y = 6.0;
                    for (label, bytes, files, dot) in [
                        (
                            s.maint_cache_pacman,
                            cache.pacman_bytes,
                            cache.pacman_files,
                            Some(colors.blue),
                        ),
                        (
                            s.maint_cache_aur,
                            cache.aur_bytes,
                            cache.aur_files,
                            Some(colors.warning),
                        ),
                    ] {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;
                            if let Some(color) = dot {
                                let (dot_rect, _) = ui.allocate_exact_size(
                                    egui::vec2(8.0, 14.0),
                                    egui::Sense::hover(),
                                );
                                ui.painter().circle_filled(dot_rect.center(), 3.5, color);
                            }
                            ui.label(RichText::new(label).size(12.5).color(colors.secondary));
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.label(
                                        RichText::new(format!(
                                            "{} · {}",
                                            maintenance::format_bytes(bytes),
                                            self.lang.plural(files, s.file_one, s.file_many)
                                        ))
                                        .size(12.5)
                                        .monospace()
                                        .color(colors.text),
                                    );
                                },
                            );
                        });
                    }
                    let y = ui.cursor().top() + 2.0;
                    ui.painter().hline(
                        ui.available_rect_before_wrap().x_range(),
                        y,
                        egui::Stroke::new(1.0, colors.separator),
                    );
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(s.maint_cache_total)
                                .size(12.5)
                                .strong()
                                .color(colors.text),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(
                                RichText::new(format!(
                                    "{} · {}",
                                    maintenance::format_bytes(total),
                                    self.lang.plural(
                                        cache.pacman_files + cache.aur_files,
                                        s.file_one,
                                        s.file_many,
                                    )
                                ))
                                .size(12.5)
                                .strong()
                                .monospace()
                                .color(colors.text),
                            );
                        });
                    });
                    ui.add_space(12.0);
                    let runnable = !self.running;
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = egui::vec2(8.0, 8.0);
                        if design::pill_tone(
                            ui,
                            s.maint_cache_clean_old,
                            runnable && capabilities.paccache && cache.pacman_bytes > 0,
                            design::Tone::Secondary,
                            0.0,
                        )
                        .clicked()
                        {
                            operation = Some(Operation::CleanCache(CacheTarget::PacmanKeepRecent));
                        }
                        if design::pill_tone(
                            ui,
                            s.maint_cache_clean_unused,
                            runnable && cache.pacman_bytes > 0,
                            design::Tone::Secondary,
                            0.0,
                        )
                        .clicked()
                        {
                            operation = Some(Operation::CleanCache(CacheTarget::PacmanUnused));
                        }
                        if design::pill_tone(
                            ui,
                            s.maint_cache_clean_aur,
                            runnable && capabilities.has_aur_helper() && cache.aur_bytes > 0,
                            design::Tone::Secondary,
                            0.0,
                        )
                        .clicked()
                        {
                            operation = Some(Operation::CleanCache(CacheTarget::Aur));
                        }
                    });
                });
                let pacnew = report.pacnew_files.clone();
                design::card_frame(ui.ctx()).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    design::section_card_header(
                        ui,
                        design::NavIcon::News,
                        s.maint_pacnew_title,
                        s.maint_pacnew_desc,
                        |_| {},
                    );
                    ui.add_space(10.0);
                    if pacnew.is_empty() {
                        ui.label(
                            RichText::new(s.maint_pacnew_empty)
                                .size(13.0)
                                .color(colors.secondary),
                        );
                    } else {
                        ui.spacing_mut().item_spacing.y = 6.0;
                        for (index, file) in pacnew.iter().enumerate() {
                            if index > 0 {
                                let y = ui.cursor().top();
                                ui.painter().hline(
                                    ui.available_rect_before_wrap().x_range(),
                                    y,
                                    egui::Stroke::new(1.0, colors.separator),
                                );
                            }
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 10.0;
                                design::aligned_tag(ui, &file.kind, design::Notice::Warning, 64.0);
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(&file.path).size(12.0).monospace(),
                                    )
                                    .truncate(),
                                );
                            });
                        }
                        ui.add_space(8.0);
                        egui::Frame::new()
                            .fill(colors.control)
                            .corner_radius(8)
                            .inner_margin(egui::Margin::symmetric(12, 8))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing = egui::vec2(8.0, 4.0);
                                    ui.label(
                                        RichText::new(s.maint_pacnew_hint)
                                            .size(12.0)
                                            .color(colors.secondary),
                                    );
                                    egui::Frame::new()
                                        .fill(colors.background)
                                        .stroke(egui::Stroke::new(1.0, colors.separator))
                                        .corner_radius(5)
                                        .inner_margin(egui::Margin::symmetric(6, 2))
                                        .show(ui, |ui| {
                                            ui.label(
                                                RichText::new("sudo pacdiff")
                                                    .size(11.5)
                                                    .monospace()
                                                    .color(colors.text),
                                            );
                                        });
                                });
                            });
                    }
                });
                let history = report.history.clone();
                let entries: Vec<&maintenance::HistoryEntry> = history
                    .iter()
                    .filter(|entry| {
                        filter.is_empty()
                            || format!("{} {} {}", entry.date, entry.package, entry.details)
                                .to_lowercase()
                                .contains(&filter)
                    })
                    .collect();
                design::card_frame(ui.ctx()).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    design::section_card_header(
                        ui,
                        design::NavIcon::Updates,
                        s.maint_history_title,
                        "",
                        |_| {},
                    );
                    ui.add_space(10.0);
                    if entries.is_empty() {
                        ui.label(
                            RichText::new(s.maint_history_empty)
                                .size(13.0)
                                .color(colors.secondary),
                        );
                    }
                    ui.spacing_mut().item_spacing.y = 6.0;
                    let mut current = String::new();
                    for entry in entries {
                        if entry.date != current {
                            if !current.is_empty() {
                                ui.add_space(6.0);
                            }
                            current = entry.date.clone();
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 10.0;
                                ui.label(
                                    RichText::new(&current)
                                        .size(11.5)
                                        .strong()
                                        .color(colors.secondary),
                                );
                                let rest = ui.available_rect_before_wrap();
                                ui.painter().hline(
                                    rest.x_range(),
                                    rest.center().y,
                                    egui::Stroke::new(1.0, colors.separator),
                                );
                            });
                            ui.add_space(2.0);
                        }
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 10.0;
                            ui.add_sized(
                                [46.0, 20.0],
                                egui::Label::new(
                                    RichText::new(&entry.time)
                                        .size(12.0)
                                        .monospace()
                                        .color(colors.secondary),
                                ),
                            );
                            let (label, notice) = match entry.action {
                                maintenance::HistoryAction::Installed => {
                                    (s.maint_history_installed, design::Notice::Info)
                                }
                                maintenance::HistoryAction::Upgraded => {
                                    (s.maint_history_upgraded, design::Notice::Warning)
                                }
                                maintenance::HistoryAction::Removed => {
                                    (s.maint_history_removed, design::Notice::Error)
                                }
                            };
                            design::aligned_tag(ui, label, notice, 82.0);
                            ui.add(
                                egui::Label::new(RichText::new(&entry.package).size(13.0).strong())
                                    .truncate(),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(&entry.details)
                                                .size(12.0)
                                                .monospace()
                                                .color(colors.secondary),
                                        )
                                        .truncate(),
                                    );
                                },
                            );
                        });
                    }
                });
                for warning in &report.warnings {
                    ui.label(RichText::new(warning).size(12.0).color(colors.secondary));
                }
                ui.add_space(28.0);
            });
        if let Some(operation) = operation {
            self.ask(operation);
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
            .backdrop_color(Color32::from_black_alpha(if dark { 150 } else { 80 }))
            .frame(
                egui::Frame::new()
                    .fill(colors.background)
                    .stroke(egui::Stroke::new(1.0, colors.separator))
                    .corner_radius(16)
                    .inner_margin(24)
                    .shadow(ctx.global_style().visuals.window_shadow),
            )
            .show(ctx, |ui| {
                ui.set_width(450.0);
                ui.spacing_mut().item_spacing.y = 8.0;
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 12.0;
                    let (icon_rect, _) =
                        ui.allocate_exact_size(egui::vec2(38.0, 38.0), egui::Sense::hover());
                    ui.painter()
                        .rect_filled(icon_rect, 10.0, colors.accent_soft);
                    let mut icon_ui = ui.new_child(egui::UiBuilder::new().max_rect(
                        egui::Rect::from_center_size(icon_rect.center(), egui::vec2(20.0, 20.0)),
                    ));
                    icon_ui.visuals_mut().override_text_color = Some(colors.blue);
                    design::line_icon(&mut icon_ui, design::NavIcon::Queue, 20.0);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        ui.add(egui::Label::new(design::heading(s.queue_modal_title, 19.0)).wrap());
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
                ui.add_space(6.0);
                if empty {
                    ui.label(
                        RichText::new(s.queue_empty)
                            .size(13.0)
                            .color(colors.secondary),
                    );
                } else {
                    egui::ScrollArea::vertical()
                        .id_salt("queue_list")
                        .max_height(280.0)
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 12.0;
                            if !self.queue_install.is_empty() {
                                queue_section(ui, s.queue_to_install, &mut self.queue_install, s);
                            }
                            if !self.queue_remove.is_empty() {
                                queue_section(ui, s.queue_to_remove, &mut self.queue_remove, s);
                            }
                        });
                }
                if !self.queue_remove.is_empty() {
                    ui.add_space(2.0);
                    design::checkbox_row(
                        ui,
                        &mut self.remove_recursive,
                        s.confirm_remove_recursive,
                    );
                }
                if self.demo {
                    design::callout(ui, design::Notice::Info, s.demo_no_command_notice);
                }
                ui.add_space(10.0);
                ui.allocate_ui_with_layout(
                    egui::vec2(ui.available_width(), 28.0),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        if !empty {
                            clear = design::subtle_button(ui, s.queue_clear, false).clicked();
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;
                            run = design::pill_tone(
                                ui,
                                s.queue_run,
                                allowed,
                                design::Tone::Primary,
                                96.0,
                            )
                            .clicked();
                            close = design::pill_tone(
                                ui,
                                s.cancel,
                                true,
                                design::Tone::Secondary,
                                96.0,
                            )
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
impl eframe::App for Store {
    fn ui(&mut self, root: &mut egui::Ui, _frame: &mut eframe::Frame) {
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
        let s = self.s();
        let search_id = egui::Id::new("sidebar_search");
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::F)) {
            ctx.memory_mut(|m| m.request_focus(search_id));
        }
        if self.selected.is_some()
            && self.confirm.is_none()
            && !ctx.memory(|m| m.focused().is_some())
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
        {
            self.close_package();
        }
        egui::Panel::left("navigation")
            .exact_size(230.0)
            .resizable(false)
            .frame(
                egui::Frame::new()
                    .fill(design::palette(ctx).sidebar)
                    .inner_margin(egui::Margin {
                        left: 14,
                        right: 14,
                        top: 22,
                        bottom: 16,
                    }),
            )
            .show(root, |ui| {
                ui.horizontal(|ui| {
                    // Grade da barra lateral: ícones centrados em 18,5 px e
                    // textos a 38 px da margem, iguais na busca e na navegação.
                    ui.spacing_mut().item_spacing.x = 0.0;
                    ui.add_space(8.5);
                    design::pacman_logo(ui, 20.0);
                    ui.add_space(9.5);
                    ui.add(egui::Label::new(design::heading("PacManager", 16.0)).selectable(false));
                });
                ui.add_space(14.0);
                let focused = ui.memory(|m| m.has_focus(search_id));
                let colors = design::palette(ui.ctx());
                let search_width = ui.available_width();
                let mut filters = None;
                let search_frame = egui::Frame::new()
                    .fill(if focused {
                        colors.background
                    } else {
                        colors.search
                    })
                    .stroke(if focused {
                        egui::Stroke::new(1.5, colors.blue.gamma_multiply(0.8))
                    } else {
                        egui::Stroke::new(1.0, Color32::TRANSPARENT)
                    })
                    .corner_radius(8.0)
                    .inner_margin(egui::Margin {
                        left: 10,
                        right: 7,
                        top: 6,
                        bottom: 6,
                    })
                    .show(ui, |ui| {
                        ui.set_width((search_width - 19.0).max(0.0));
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 12.0;
                            ui.scope(|ui| {
                                ui.visuals_mut().override_text_color = Some(colors.secondary);
                                design::line_icon(ui, design::NavIcon::Search, 15.0);
                            });
                            let text_width =
                                (ui.available_width() - 16.0 - ui.spacing().item_spacing.x)
                                    .max(0.0);
                            let response = ui.add(
                                egui::TextEdit::singleline(&mut self.query)
                                    .id(search_id)
                                    .font(egui::FontId::proportional(13.0))
                                    .frame(egui::Frame::NONE)
                                    .hint_text(match self.tab {
                                        Tab::Installed => s.search_filter_installed,
                                        Tab::Updates => s.search_filter_updates,
                                        Tab::Maintenance => s.search_filter_maintenance,
                                        _ => s.search_packages,
                                    })
                                    .desired_width(text_width),
                            );
                            if response.changed()
                                && self.tab == Tab::Categories
                                && !self.query.trim().is_empty()
                            {
                                self.tab = Tab::Explore;
                            }
                            if response.changed() && self.tab == Tab::Explore {
                                self.schedule_search(ctx, Instant::now());
                            }
                            if response.lost_focus()
                                && ui.input(|i| i.key_pressed(egui::Key::Enter))
                            {
                                self.selected = None;
                                if self.tab == Tab::Explore {
                                    self.search();
                                }
                            }
                            filters = Some(design::filter_button_labeled(ui, self.aur, s.filters));
                        });
                    });
                if let Some(filters) = filters {
                    let field = search_frame.response.rect;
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
                ui.add_space(18.0);
                ui.spacing_mut().item_spacing.y = 2.0;
                for (tab, label, icon) in [
                    (Tab::Explore, s.nav_explore, design::NavIcon::Discover),
                    (
                        Tab::Categories,
                        s.nav_categories,
                        design::NavIcon::Categories,
                    ),
                    (Tab::Installed, s.nav_installed, design::NavIcon::Installed),
                    (Tab::Updates, s.nav_updates, design::NavIcon::Updates),
                    (
                        Tab::Maintenance,
                        s.nav_maintenance,
                        design::NavIcon::Maintenance,
                    ),
                ] {
                    let (rect, _) = ui.allocate_exact_size(
                        egui::vec2(ui.available_width(), 34.0),
                        egui::Sense::hover(),
                    );
                    let response = ui
                        .interact(rect, ui.id().with(("nav", tab as u8)), egui::Sense::click())
                        .on_hover_cursor(egui::CursorIcon::PointingHand);
                    response.widget_info(|| {
                        egui::WidgetInfo::selected(
                            egui::WidgetType::SelectableLabel,
                            true,
                            self.tab == tab,
                            label,
                        )
                    });
                    let selected = self.tab == tab;
                    let colors = design::palette(ui.ctx());
                    let hover = ui.ctx().animate_bool_with_time(
                        response.id.with("nav_hover"),
                        response.hovered(),
                        0.12,
                    );
                    let fill = if selected {
                        colors.nav_selected
                    } else {
                        Color32::TRANSPARENT.lerp_to_gamma(colors.nav_hover, hover)
                    };
                    ui.painter().rect_filled(rect, 8.0, fill);
                    let mut child = ui.new_child(
                        egui::UiBuilder::new()
                            .max_rect(rect.shrink2(egui::vec2(10.0, 8.0)))
                            .layout(egui::Layout::left_to_right(egui::Align::Center)),
                    );
                    child.visuals_mut().override_text_color =
                        Some(if selected { colors.blue } else { colors.text });
                    child.spacing_mut().item_spacing.x = 11.0;
                    design::line_icon(&mut child, icon, 17.0);
                    let text = RichText::new(label).size(14.0);
                    child.add(
                        egui::Label::new(if selected { text.strong() } else { text })
                            .selectable(false),
                    );
                    if tab == Tab::Updates && !self.updates.is_empty() {
                        child.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            design::badge(ui, &self.updates.len().to_string(), true);
                        });
                    }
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
                }
                let has_queue = self.queue_len() > 0;
                let footer_height = if has_queue { 76.0 } else { 34.0 };
                let footer = egui::Rect::from_min_size(
                    egui::pos2(ui.max_rect().left(), ui.max_rect().bottom() - footer_height),
                    egui::vec2(ui.max_rect().width(), footer_height),
                );
                let mut footer_ui = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(footer)
                        .layout(egui::Layout::top_down(egui::Align::Min)),
                );
                footer_ui.spacing_mut().item_spacing.y = 4.0;
                if has_queue {
                    let queue = queue_button(&mut footer_ui, self.queue_len(), s);
                    if queue.clicked() {
                        self.queue_review = true;
                    }
                }
                let preferences = design::sidebar_button(
                    &mut footer_ui,
                    design::NavIcon::Appearance,
                    s.nav_preferences,
                );
                self.preferences_menu(&preferences);
            });
        if !self.status.is_empty() || self.running {
            egui::Panel::bottom("status")
                .resizable(false)
                .frame(
                    egui::Frame::new()
                        .fill(design::palette(ctx).sidebar)
                        .inner_margin(egui::Margin::symmetric(20, 9)),
                )
                .show(root, |ui| {
                    ui.horizontal(|ui| {
                        if self.running {
                            ui.add(egui::Spinner::new().size(14.0));
                        }
                        ui.add(
                            egui::Label::new(
                                RichText::new(&self.status)
                                    .size(12.0)
                                    .color(design::palette(ui.ctx()).secondary),
                            )
                            .truncate(),
                        );
                        if !self.running {
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                RichText::new(s.dismiss)
                                                    .size(12.0)
                                                    .color(design::palette(ui.ctx()).blue),
                                            )
                                            .frame(false),
                                        )
                                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                                        .clicked()
                                    {
                                        self.status.clear();
                                    }
                                },
                            );
                        }
                    });
                });
        }
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(design::palette(ctx).background)
                    .inner_margin(egui::Margin {
                        left: 32,
                        right: 32,
                        top: 26,
                        bottom: 0,
                    }),
            )
            .show(root, |ui| {
                if let Some(package) = self.selected.clone() {
                    self.package_page(ui, &package);
                    return;
                }
                if self.tab == Tab::Maintenance {
                    self.maintenance_page(ui);
                    return;
                }
                let browsing = self.tab == Tab::Explore && self.query.trim().is_empty();
                let loading = match self.tab {
                    Tab::Explore => self.searching || self.search_due.is_some(),
                    Tab::Installed => self.installed_loading,
                    Tab::Updates => self.updates_loading,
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
                            self.allowed(&upgrade)
                                && !self.updates_loading
                                && !self.updates.is_empty(),
                            design::Tone::Primary,
                            110.0,
                        )
                        .clicked()
                        {
                            self.ask(upgrade);
                        }
                        if self.capabilities.as_ref().is_some_and(|c| c.checkupdates) {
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
                        } else {
                            let sync = Operation::SyncRepositories;
                            if design::pill_tone(
                                ui,
                                s.sync_repos,
                                self.allowed(&sync)
                                    && !self.installed_loading
                                    && !self.updates_loading,
                                design::Tone::Secondary,
                                0.0,
                            )
                            .on_hover_text(s.sync_repos_tooltip)
                            .clicked()
                            {
                                self.ask(sync);
                            }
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
                    self.news_card(ui);
                }
                if browsing {
                    self.explore(ui);
                    return;
                }
                if self.tab == Tab::Categories {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = egui::vec2(8.0, 8.0);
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
                    });
                    ui.add_space(14.0);
                }
                if let Some(error) = &self.error {
                    design::callout(ui, design::Notice::Error, error);
                    ui.add_space(10.0);
                }
                if loading {
                    centered_loader(ui);
                    return;
                }
                if self.tab == Tab::Categories {
                    if let Some(error) = &self.catalog_error {
                        design::callout(ui, design::Notice::Error, error);
                    }
                    let indices = category_indices(&self.catalog, self.collection.as_deref());
                    if indices.is_empty() {
                        design::empty_state(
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
                        .show_rows(ui, 80.0, rows, |ui, range| {
                            let start = range.start * columns;
                            let end = (range.end * columns).min(indices.len());
                            self.catalog_grid(ui, &indices[start..end], "category");
                        });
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
            });
        if let Some(operation) = self.confirm.clone() {
            let colors = design::palette(ctx);
            let dark = ctx.theme() == egui::Theme::Dark;
            let mut proceed = false;
            let mut cancel = false;
            let destructive = has_removal(&operation);
            let modal = egui::Modal::new(egui::Id::new("confirm_operation"))
                .backdrop_color(Color32::from_black_alpha(if dark { 150 } else { 80 }))
                .frame(
                    egui::Frame::new()
                        .fill(colors.background)
                        .stroke(egui::Stroke::new(1.0, colors.separator))
                        .corner_radius(16)
                        .inner_margin(24)
                        .shadow(ctx.global_style().visuals.window_shadow),
                )
                .show(ctx, |ui| {
                    ui.set_width(400.0);
                    ui.spacing_mut().item_spacing.y = 8.0;
                    let text = confirmation(&operation, s);
                    match &operation {
                        Operation::Install(p) | Operation::Update(p) | Operation::Remove(p) => {
                            design::app_icon_static(ui, p, 56.0);
                        }
                        Operation::RemoveRecursive(p) => {
                            design::app_icon_static(ui, p, 56.0);
                        }
                        Operation::Upgrade | Operation::SyncRepositories => {
                            modal_icon(ui, colors, design::NavIcon::Updates);
                        }
                        Operation::Batch { .. } => {
                            modal_icon(ui, colors, design::NavIcon::Queue);
                        }
                        Operation::RemoveOrphans(_) | Operation::CleanCache(_) => {
                            modal_icon(ui, colors, design::NavIcon::Trash);
                        }
                    }
                    ui.add_space(4.0);
                    ui.add(egui::Label::new(design::heading(text.title, 19.0)).wrap());
                    ui.add(
                        egui::Label::new(
                            RichText::new(text.body).size(13.0).color(colors.secondary),
                        )
                        .wrap(),
                    );
                    match &operation {
                        Operation::Install(package) | Operation::Update(package) => {
                            ui.label(
                                RichText::new(format!(
                                    "{} · {}",
                                    source_label(&package.source, s),
                                    package.version
                                ))
                                .size(12.0)
                                .color(colors.secondary),
                            );
                        }
                        Operation::Batch {
                            install, remove, ..
                        } => {
                            ui.label(
                                RichText::new(format!(
                                    "{}: {} · {}: {}",
                                    s.queue_to_install,
                                    install.len(),
                                    s.queue_to_remove,
                                    remove.len()
                                ))
                                .size(12.0)
                                .color(colors.secondary),
                            );
                        }
                        Operation::Remove(package) | Operation::RemoveRecursive(package) => {
                            ui.label(
                                RichText::new(format!(
                                    "{} · {}",
                                    source_label(&package.source, s),
                                    package.version
                                ))
                                .size(12.0)
                                .color(colors.secondary),
                            );
                        }
                        Operation::RemoveOrphans(names) => {
                            ui.label(
                                RichText::new(plural(names.len(), s.package_one, s.package_many))
                                    .size(12.0)
                                    .color(colors.secondary),
                            );
                        }
                        _ => {}
                    }
                    if let Some(note) = text.note {
                        ui.add_space(2.0);
                        design::callout(ui, design::Notice::Warning, note);
                    }
                    if destructive {
                        ui.add_space(2.0);
                        design::checkbox_row(
                            ui,
                            &mut self.remove_recursive,
                            s.confirm_remove_recursive,
                        );
                    }
                    if self.demo {
                        design::callout(ui, design::Notice::Info, s.demo_no_command_notice);
                    }
                    ui.add_space(10.0);
                    ui.allocate_ui_with_layout(
                        egui::vec2(ui.available_width(), 28.0),
                        egui::Layout::right_to_left(egui::Align::Center),
                        |ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;
                            proceed = design::pill_tone(
                                ui,
                                text.action,
                                self.allowed(&operation),
                                text.tone,
                                96.0,
                            )
                            .clicked();
                            cancel = design::pill_tone(
                                ui,
                                s.cancel,
                                true,
                                design::Tone::Secondary,
                                96.0,
                            )
                            .clicked();
                        },
                    );
                });
            if proceed {
                self.confirm = None;
                self.execute(with_recursion(operation, self.remove_recursive));
            } else if cancel || modal.should_close() {
                self.confirm = None;
            }
        }
        if self.queue_review {
            self.queue_modal(ctx);
        }
    }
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
        Operation::Update(package) => {
            let official = matches!(package.source, Source::Official(_));
            Confirmation {
                title: format!("{} {}", s.update, package.display_name),
                body: if official {
                    s.confirm_update_official_body
                } else {
                    s.confirm_update_aur_body
                },
                note: official.then_some(s.confirm_partial_upgrade_note),
                action: s.update,
                tone: primary,
            }
        }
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
        Operation::SyncRepositories => Confirmation {
            title: s.confirm_sync_title.into(),
            body: s.confirm_sync_body,
            note: Some(s.confirm_sync_note),
            action: s.confirm_sync_action,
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
/// Título de seção com link opcional "Ver todos"; devolve se o link foi clicado.
fn section_header(ui: &mut egui::Ui, title: &str, see_all: bool, label: &str) -> bool {
    let mut clicked = false;
    ui.horizontal(|ui| {
        ui.label(design::heading(title, 20.0));
        if see_all {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                clicked = ui
                    .link(
                        RichText::new(label)
                            .size(13.0)
                            .color(design::palette(ui.ctx()).blue),
                    )
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked();
            });
        }
    });
    ui.add_space(4.0);
    clicked
}
/// Bloco agrupado de metadados em uma ou duas faixas separadas por divisória horizontal.
fn metadata_rows_card(ui: &mut egui::Ui, row1: &[(&str, String)], row2: &[(&str, String)]) {
    let colors = design::palette(ui.ctx());
    let row_height = 66.0;
    let rows = if row2.is_empty() { 1 } else { 2 };
    let (rect, _) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), row_height * rows as f32),
        egui::Sense::hover(),
    );
    ui.painter().rect_filled(rect, 12.0, colors.card);
    let first_rect = egui::Rect::from_min_size(rect.min, egui::vec2(rect.width(), row_height));
    draw_metadata_row(ui, first_rect, row1, colors);
    if !row2.is_empty() {
        let split_y = rect.top() + row_height;
        ui.painter().hline(
            rect.x_range().shrink(16.0),
            split_y,
            egui::Stroke::new(1.0, colors.separator),
        );
        let second_rect = egui::Rect::from_min_size(
            egui::pos2(rect.left(), split_y),
            egui::vec2(rect.width(), row_height),
        );
        draw_metadata_row(ui, second_rect, row2, colors);
    }
}

fn draw_metadata_row(
    ui: &mut egui::Ui,
    rect: egui::Rect,
    items: &[(&str, String)],
    colors: design::Palette,
) {
    if items.is_empty() {
        return;
    }
    let desired: Vec<f32> = items
        .iter()
        .map(|(label, value)| {
            let label_w = ui
                .painter()
                .layout_no_wrap((*label).into(), design::bold_font(10.5), colors.secondary)
                .size()
                .x;
            let value_w = ui
                .painter()
                .layout_no_wrap(value.into(), egui::FontId::proportional(13.5), colors.text)
                .size()
                .x;
            label_w.max(value_w) + 32.0
        })
        .collect();
    let total_desired: f32 = desired.iter().sum();
    let widths: Vec<f32> = if total_desired <= rect.width() {
        let extra = (rect.width() - total_desired) / items.len() as f32;
        desired.iter().map(|w| w + extra).collect()
    } else {
        let floor = (rect.width() / items.len() as f32).min(90.0);
        let flex_total: f32 = desired.iter().map(|w| (w - floor).max(0.0)).sum();
        let remaining = (rect.width() - floor * items.len() as f32).max(0.0);
        desired
            .iter()
            .map(|w| {
                if flex_total > 0.0 {
                    floor + remaining * ((w - floor).max(0.0) / flex_total)
                } else {
                    rect.width() / items.len() as f32
                }
            })
            .collect()
    };
    let mut x = rect.left();
    for (index, ((label, value), width)) in items.iter().zip(widths).enumerate() {
        let column =
            egui::Rect::from_min_size(egui::pos2(x, rect.top()), egui::vec2(width, rect.height()));
        x += width;
        if index > 0 {
            ui.painter().vline(
                column.left(),
                column.y_range().shrink(15.0),
                egui::Stroke::new(1.0, colors.separator),
            );
        }
        let mut cell = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(column.shrink2(egui::vec2(16.0, 13.0)))
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        cell.spacing_mut().item_spacing.y = 3.0;
        cell.add(
            egui::Label::new(
                RichText::new(*label)
                    .size(10.5)
                    .strong()
                    .color(colors.secondary),
            )
            .selectable(false),
        );
        cell.add(egui::Label::new(RichText::new(value).size(13.5)).truncate())
            .on_hover_text(value);
    }
}

/// Consolidated AUR security and status notice card on the package page.
fn aur_notice_card(ui: &mut egui::Ui, aur: Option<&AurInfo>, s: &i18n::Strings) {
    let colors = design::palette(ui.ctx());
    let out_of_date = aur.is_some_and(|info| info.out_of_date.is_some());
    let orphaned = aur.is_some_and(|info| info.maintainer.is_none());
    if !out_of_date && !orphaned {
        design::callout(ui, design::Notice::Warning, s.aur_warning_notice);
        return;
    }
    design::callout_with(ui, design::Notice::Warning, |ui| {
        ui.spacing_mut().item_spacing.y = 6.0;
        ui.add(
            egui::Label::new(
                RichText::new(s.aur_warning_notice)
                    .size(13.0)
                    .color(colors.text),
            )
            .wrap(),
        );
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(6.0, 4.0);
            if out_of_date {
                design::outlined_tag(ui, s.aur_tag_out_of_date, design::Notice::Warning);
            }
            if orphaned {
                design::outlined_tag(ui, s.aur_tag_orphan, design::Notice::Warning);
            }
        });
        let detail = match (out_of_date, orphaned) {
            (true, true) => format!("{} {}", s.aur_out_of_date_warning, s.aur_orphan_warning),
            (true, false) => s.aur_out_of_date_warning.to_owned(),
            (false, true) => s.aur_orphan_warning.to_owned(),
            (false, false) => String::new(),
        };
        if !detail.is_empty() {
            ui.add(egui::Label::new(RichText::new(detail).size(12.5).color(colors.text)).wrap());
        }
    });
}
const HEADER_HEIGHT: f32 = 56.0;
/// Título grande à esquerda, subtítulo e ações alinhadas à direita.
fn page_header(
    ui: &mut egui::Ui,
    title: &str,
    subtitle: &str,
    actions: impl FnOnce(&mut egui::Ui),
) -> egui::Rect {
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
    text.add(egui::Label::new(design::heading(title, 28.0)).selectable(false));
    text.add(
        egui::Label::new(
            RichText::new(subtitle)
                .size(13.0)
                .color(design::palette(ui.ctx()).secondary),
        )
        .truncate()
        .selectable(false),
    );
    let mut actions_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect)
            .layout(egui::Layout::right_to_left(egui::Align::Center)),
    );
    actions_ui.spacing_mut().item_spacing.x = 8.0;
    actions(&mut actions_ui);
    ui.add_space(18.0);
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
fn columns(width: f32) -> usize {
    if width >= 960.0 {
        3
    } else if width >= 600.0 {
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
fn theme_preference(setting: config::ThemeSetting) -> egui::ThemePreference {
    match setting {
        config::ThemeSetting::Light => egui::ThemePreference::Light,
        config::ThemeSetting::Dark => egui::ThemePreference::Dark,
        config::ThemeSetting::System => egui::ThemePreference::System,
    }
}
/// Small heading that separates the groups inside a popup menu.
fn menu_section(ui: &mut egui::Ui, label: &str, divider: bool) {
    let colors = design::palette(ui.ctx());
    if divider {
        ui.add_space(5.0);
        let y = ui.cursor().top();
        ui.painter().hline(
            ui.available_rect_before_wrap().x_range().shrink(8.0),
            y,
            egui::Stroke::new(1.0, colors.separator),
        );
        ui.add_space(6.0);
    } else {
        ui.add_space(4.0);
    }
    ui.horizontal(|ui| {
        ui.add_space(10.0);
        ui.label(
            RichText::new(label)
                .size(11.0)
                .strong()
                .color(colors.secondary),
        );
    });
    ui.add_space(2.0);
}
/// Queue indicator in the sidebar, with the number of queued packages.
fn queue_button(ui: &mut egui::Ui, count: usize, s: &i18n::Strings) -> egui::Response {
    let colors = design::palette(ui.ctx());
    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 34.0), egui::Sense::click());
    let hover =
        ui.ctx()
            .animate_bool_with_time(response.id.with("queue_hover"), response.hovered(), 0.12);
    let rest = colors.accent_soft.gamma_multiply(0.55);
    ui.painter()
        .rect_filled(rect, 8.0, rest.lerp_to_gamma(colors.accent_soft, hover));
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect.shrink2(egui::vec2(10.0, 8.0)))
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    child.visuals_mut().override_text_color = Some(colors.blue);
    child.spacing_mut().item_spacing.x = 11.0;
    design::line_icon(&mut child, design::NavIcon::Queue, 17.0);
    child.add(
        egui::Label::new(RichText::new(s.queue_label).size(14.0).color(colors.text))
            .selectable(false),
    );
    child.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        design::badge(ui, &count.to_string(), true);
    });
    response
        .widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, s.queue_label));
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}
/// One list inside the queue review modal, with an icon and remove button per package.
fn queue_section(ui: &mut egui::Ui, title: &str, packages: &mut Vec<Package>, s: &i18n::Strings) {
    let colors = design::palette(ui.ctx());
    ui.label(
        RichText::new(title)
            .size(11.0)
            .strong()
            .color(colors.secondary),
    );
    ui.add_space(4.0);
    let mut dropped = None;
    egui::Frame::new()
        .fill(colors.card)
        .corner_radius(10)
        .inner_margin(egui::Margin::symmetric(12, 6))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 0.0;
            for (index, package) in packages.iter().enumerate() {
                if index > 0 {
                    let y = ui.cursor().top();
                    ui.painter().hline(
                        ui.available_rect_before_wrap().x_range(),
                        y,
                        egui::Stroke::new(1.0, colors.separator),
                    );
                }
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    design::app_icon_static(ui, package, 28.0);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 1.0;
                        ui.add(
                            egui::Label::new(
                                RichText::new(&package.display_name).size(13.0).strong(),
                            )
                            .truncate(),
                        );
                        ui.label(
                            RichText::new(format!(
                                "{} · {}",
                                source_label(&package.source, s),
                                package.version
                            ))
                            .size(11.5)
                            .color(colors.secondary),
                        );
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if design::remove_icon_button(ui, s.remove_from_queue).clicked() {
                            dropped = Some(package.name.clone());
                        }
                    });
                });
                ui.add_space(6.0);
            }
        });
    if let Some(name) = dropped {
        packages.retain(|package| package.name != name);
    }
}
/// Rounded square with a line icon, used by the non package confirmations.
fn modal_icon(ui: &mut egui::Ui, colors: design::Palette, icon: design::NavIcon) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(56.0, 56.0), egui::Sense::hover());
    ui.painter().rect_filled(rect, 14.0, colors.accent_soft);
    ui.scope_builder(
        egui::UiBuilder::new().max_rect(egui::Rect::from_center_size(
            rect.center(),
            egui::vec2(26.0, 26.0),
        )),
        |ui| {
            ui.visuals_mut().override_text_color = Some(colors.blue);
            design::line_icon(ui, icon, 26.0);
        },
    );
    ui.add_space(6.0);
}
fn cache_total(cache: &maintenance::CacheStats) -> u64 {
    cache.pacman_bytes + cache.aur_bytes
}
/// `YYYY-MM-DD` from a Unix timestamp, without pulling in a date library.
fn format_date(timestamp: i64) -> String {
    let days = timestamp.div_euclid(86_400);
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_position = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_position + 2) / 5 + 1;
    let month = if month_position < 10 {
        month_position + 3
    } else {
        month_position - 9
    };
    let year = if month <= 2 { year + 1 } else { year };
    format!("{year:04}-{month:02}-{day:02}")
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
        let package = store.demo_packages[0].clone();
        store.execute(Operation::Update(package));
        assert!(!store.running);
        assert!(store.receiver.try_recv().is_err());
        assert_eq!(store.status, store.s().status_demo_noop);
    }
    #[test]
    fn repository_sync_respects_capabilities_and_demo_mode() {
        let mut store = demo();
        let op = Operation::SyncRepositories;
        store.capabilities.as_mut().unwrap().yay = false;
        assert!(store.allowed(&op));
        store.running = true;
        assert!(!store.allowed(&op));
        store.running = false;
        store.capabilities.as_mut().unwrap().terminal = false;
        assert!(!store.allowed(&op));
        store.capabilities.as_mut().unwrap().terminal = true;
        store.capabilities.as_mut().unwrap().pacman = false;
        assert!(!store.allowed(&op));
        store.capabilities.as_mut().unwrap().pacman = true;
        store.execute(op);
        assert!(!store.running);
        assert!(store.receiver.try_recv().is_err());
        assert_eq!(store.status, store.s().status_demo_noop);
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
    fn arch_news_card_lists_new_items_first_and_is_dismissible() {
        let ctx = egui::Context::default();
        design::install(&ctx);
        let mut store = demo();
        store.lang = Lang::PtBr;
        store.news = news::demo();
        assert!(store.news.items.iter().any(|item| item.is_new));
        let texts = render(&ctx, |ui| store.news_card(ui));
        assert!(shows(&texts, "Notícias do Arch"), "{texts:?}");
        assert!(shows(&texts, "NOVA"), "the new badge is shown");
        assert!(
            shows(&texts, &store.news.items[0].title),
            "the newest item is listed first"
        );
        let older = store.news.items[1].title.clone();
        assert!(
            !shows(&texts, &older),
            "older news stays collapsed by default"
        );
        store.news_expanded = true;
        let texts = render(&ctx, |ui| store.news_card(ui));
        assert!(shows(&texts, &older), "the toggle reveals older news");
        store.news_dismissed = true;
        let texts = render(&ctx, |ui| store.news_card(ui));
        assert!(texts.is_empty(), "a dismissed banner draws nothing");
        store.news_dismissed = false;
        store.open_link("https://archlinux.org/news/");
        assert_eq!(store.status, store.s().status_demo_noop);
        assert!(store.error.is_none());
    }
    #[test]
    fn maintenance_page_renders_every_section_and_filters_the_history() {
        let ctx = egui::Context::default();
        design::install(&ctx);
        let mut store = demo();
        store.lang = Lang::PtBr;
        store.maintenance = Some(maintenance::demo());
        let texts = render(&ctx, |ui| store.maintenance_page(ui));
        for section in [
            "Manutenção",
            "Pacotes órfãos",
            "Cache de pacotes",
            "Arquivos .pacnew",
            "Histórico de transações",
            "Remover órfãos",
            "Remover versões antigas",
            "Remover pacotes não instalados",
            "Limpar cache do AUR",
        ] {
            assert!(shows(&texts, section), "missing {section}: {texts:?}");
        }
        assert!(shows(&texts, "javascriptcoregtk-4.1"), "{texts:?}");
        assert!(shows(&texts, "pacnew"), "pacnew files are tagged");
        assert!(shows(&texts, "mpv"), "the history is listed");
        store.query = "mpv".into();
        let texts = render(&ctx, |ui| store.maintenance_page(ui));
        assert!(shows(&texts, "mpv"), "{texts:?}");
        assert!(
            !shows(&texts, "ffmpeg"),
            "the search box filters the history"
        );
        store.query.clear();
        store.maintenance = None;
        store.maintenance_loading = true;
        let texts = render(&ctx, |ui| store.maintenance_page(ui));
        assert!(!shows(&texts, "Pacotes órfãos"), "loading hides the cards");
        store.maintenance_loading = false;
        store.maintenance = Some(maintenance::demo());
        let texts = render(&ctx, |ui| store.maintenance_page(ui));
        assert!(shows(&texts, "Arquivos .pacnew"), "{texts:?}");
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
            queue_button(ui, store.queue_len(), store.s());
        });
        assert!(shows(&texts, "Fila"), "{texts:?}");
        assert!(shows(&texts, "2"), "the badge counts the queue");
        let operation = store.queue_operation();
        store.execute(operation);
        assert_eq!(store.status, store.s().status_demo_noop);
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
    fn package_page_shows_aur_context_metadata_and_dependencies() {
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
            "Spotify",
            "Comunidade · AUR",
            "sem mantenedor",
            "desatualizado",
            "Votos",
            "Popularidade",
            "TAMANHO INSTALADO",
            "LICENÇA",
            "Dependências opcionais",
            "Dependências",
            "Ver PKGBUILD",
        ] {
            assert!(shows(&texts, expected), "missing {expected}: {texts:?}");
        }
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
        assert!(shows(&texts, "Ver página no AUR"), "{texts:?}");
        store.open_demo_package("gimp");
        let package = store.selected.clone().unwrap();
        let texts = render(&ctx, |ui| store.package_page(ui, &package));
        for expected in [
            "MANTENEDOR",
            "TAMANHO DO DOWNLOAD",
            "Necessário para",
            "gimp-plugin-gmic",
        ] {
            assert!(shows(&texts, expected), "missing {expected}: {texts:?}");
        }
        assert!(
            !shows(&texts, "Comunidade · AUR"),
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
        for expected in ["INSTALADO", "Abrir", "Remover"] {
            assert!(shows(&texts, expected), "missing {expected}: {texts:?}");
        }
        store.launch(package.desktop_file.as_deref().unwrap());
        assert_eq!(store.status, store.s().status_demo_noop);
        assert!(store.error.is_none());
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
        assert_eq!(format_date(0), "1970-01-01");
        assert_eq!(format_date(1_735_689_600), "2025-01-01");
        assert_eq!(format_date(1_746_000_000), "2025-04-30");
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
        assert_eq!(store.status, store.s().status_demo_noop);
        assert!(store.receiver.try_recv().is_err());
        assert!(!store.updates_loading);
        assert!(store.allowed(&Operation::SyncRepositories));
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
            Tab::Maintenance,
        ] {
            store.tab = tab;
            let texts = render(&mut store, &mut frame);
            assert!(shows(&texts, "PacManager"), "the sidebar is drawn");
            assert!(
                shows(&texts, "Preferências"),
                "preferences live in the sidebar"
            );
            if tab == Tab::Updates {
                assert!(shows(&texts, "Notícias do Arch"), "{texts:?}");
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
            shows(&texts, "DISPONÍVEL"),
            "the package page renders: {texts:?}"
        );
        assert!(shows(&texts, "Descrição"), "the long description renders");
        assert!(shows(&texts, "Site oficial"), "the homepage link renders");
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
