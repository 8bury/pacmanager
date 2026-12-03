//! Theme-aware store styling and resolution-independent vector artwork.
use eframe::egui::{self, Color32, Rect, Response, RichText, Stroke, Vec2};
use pacmanager::model::Package;
use std::f32::consts::{FRAC_PI_2, PI, TAU};

/// Gama aplicado à cobertura do texto no tema claro. O Chrome rasteriza o
/// Inter com hastes de 1 px; sem o ajuste o egui espalha a mesma tinta em
/// 2 px mais claros, o que lê como texto mais leve que o protótipo. Com
/// `font_hinting` desligado, 1.08 iguala a escuridão média do rótulo
/// "Maintenance" da barra lateral à do protótipo.
const TEXT_GAMMA_LIGHT: f32 = 1.08;
/// O mesmo no tema escuro, onde a cobertura do egui já sai mais forte.
const TEXT_GAMMA_DARK: f32 = 0.88;

/// Tokens do tema, com os mesmos valores do protótipo.
#[derive(Clone, Copy)]
#[allow(dead_code)] // Tokens de estado que nenhuma tela usa hoje.
pub struct Palette {
    /// Texto principal (`label`).
    pub text: Color32,
    pub secondary: Color32,
    pub tertiary: Color32,
    /// Preenchimento das ações primárias (`accent`).
    pub accent: Color32,
    /// Texto de ações e links (`accentText`).
    pub accent_text: Color32,
    /// Mesmo valor de `accent_text`, mantido para as telas existentes.
    pub blue: Color32,
    pub accent_soft: Color32,
    pub sidebar: Color32,
    pub sidebar_stroke: Color32,
    pub separator: Color32,
    /// Fundo da coluna de conteúdo (`window`).
    pub background: Color32,
    /// Fundo dos campos de texto e da busca (`field`).
    pub search: Color32,
    pub field: Color32,
    /// Fundo do item selecionado na navegação (`selection`).
    pub nav_selected: Color32,
    pub nav_hover: Color32,
    pub row_hover: Color32,
    /// Fundo das listas agrupadas (`group`).
    pub group: Color32,
    pub group_hover: Color32,
    pub selection: Color32,
    pub control: Color32,
    pub control_hover: Color32,
    pub error: Color32,
    pub error_soft: Color32,
    pub danger: Color32,
    pub warning: Color32,
    pub warning_soft: Color32,
    pub success: Color32,
    pub success_soft: Color32,
    pub orange: Color32,
    pub orange_text: Color32,
    pub orange_soft: Color32,
    pub green: Color32,
    pub green_text: Color32,
    pub red: Color32,
    pub red_text: Color32,
    pub red_soft: Color32,
    pub indigo: Color32,
    pub gray: Color32,
    pub code_bg: Color32,
    /// Fundo de cartões e faixas de metadados; igual a `group`.
    pub card: Color32,
    /// Fundo de menus, popovers e janelas.
    pub sheet: Color32,
    pub sheet_stroke: Color32,
}

const fn hex(value: u32) -> Color32 {
    Color32::from_rgb((value >> 16) as u8, (value >> 8) as u8, value as u8)
}

const LIGHT: Palette = Palette {
    text: hex(0x1D1D1F),
    secondary: hex(0x6E6E73),
    tertiary: hex(0xA1A1A6),
    accent: hex(0x0071E3),
    accent_text: hex(0x0066CC),
    blue: hex(0x0066CC),
    accent_soft: hex(0xE8F1FC),
    sidebar: hex(0xF4F4F6),
    sidebar_stroke: hex(0xE4E4E8),
    separator: hex(0xE3E3E7),
    background: hex(0xFFFFFF),
    search: hex(0xE9E9EC),
    field: hex(0xE9E9EC),
    nav_selected: hex(0xE3E3E8),
    nav_hover: hex(0xEDEDF0),
    row_hover: hex(0xEDEDF0),
    group: hex(0xF5F5F7),
    group_hover: hex(0xEDEDF0),
    selection: hex(0xE3E3E8),
    control: hex(0xEDEDF0),
    control_hover: hex(0xE3E3E8),
    error: hex(0xD70015),
    error_soft: hex(0xFDECEC),
    danger: hex(0xFF3B30),
    warning: hex(0xB25E00),
    warning_soft: hex(0xFFF3E0),
    success: hex(0x1E8E3E),
    success_soft: hex(0xE9F7EE),
    orange: hex(0xFF9500),
    orange_text: hex(0xB25E00),
    orange_soft: hex(0xFFF3E0),
    green: hex(0x34C759),
    green_text: hex(0x1E8E3E),
    red: hex(0xFF3B30),
    red_text: hex(0xD70015),
    red_soft: hex(0xFDECEC),
    indigo: hex(0x5856D6),
    gray: hex(0x8E8E93),
    code_bg: hex(0xF0F0F3),
    card: hex(0xF5F5F7),
    sheet: hex(0xFFFFFF),
    sheet_stroke: hex(0xDADADF),
};

const DARK: Palette = Palette {
    text: hex(0xF5F5F7),
    secondary: hex(0x98989F),
    tertiary: hex(0x636368),
    accent: hex(0x0A84FF),
    accent_text: hex(0x4CA2FF),
    blue: hex(0x4CA2FF),
    accent_soft: hex(0x1B2C44),
    sidebar: hex(0x252527),
    sidebar_stroke: hex(0x333336),
    separator: hex(0x38383B),
    background: hex(0x1C1C1E),
    search: hex(0x323235),
    field: hex(0x323235),
    nav_selected: hex(0x38383B),
    nav_hover: hex(0x424246),
    row_hover: hex(0x313134),
    group: hex(0x2A2A2D),
    group_hover: hex(0x313134),
    selection: hex(0x38383B),
    control: hex(0x38383B),
    control_hover: hex(0x424246),
    error: hex(0xFF6961),
    error_soft: hex(0x3D1F1F),
    danger: hex(0xFF453A),
    warning: hex(0xFFB340),
    warning_soft: hex(0x3A2C17),
    success: hex(0x4CD964),
    success_soft: hex(0x1D3524),
    orange: hex(0xFF9F0A),
    orange_text: hex(0xFFB340),
    orange_soft: hex(0x3A2C17),
    green: hex(0x30D158),
    green_text: hex(0x4CD964),
    red: hex(0xFF453A),
    red_text: hex(0xFF6961),
    red_soft: hex(0x3D1F1F),
    indigo: hex(0x5E5CE6),
    gray: hex(0x636366),
    code_bg: hex(0x232325),
    card: hex(0x2A2A2D),
    sheet: hex(0x2A2A2D),
    sheet_stroke: hex(0x3E3E42),
};

fn theme_palette(theme: egui::Theme) -> Palette {
    if theme == egui::Theme::Dark {
        DARK
    } else {
        LIGHT
    }
}

pub fn palette(ctx: &egui::Context) -> Palette {
    theme_palette(ctx.theme())
}

/// Cor sólida de "sistema" para blocos de ícone, com glifo branco em cima.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tint {
    Blue,
    Orange,
    Indigo,
    Gray,
    Green,
    Red,
}

/// Preenchimento sólido do tom no tema em uso.
pub fn tint_color(ctx: &egui::Context, tint: Tint) -> Color32 {
    let dark = ctx.theme() == egui::Theme::Dark;
    let (light, dark_rgb) = match tint {
        Tint::Blue => ((0, 122, 255), (10, 132, 255)),
        Tint::Orange => ((255, 149, 0), (255, 159, 10)),
        Tint::Indigo => ((88, 86, 214), (94, 92, 230)),
        Tint::Gray => ((142, 142, 147), (99, 99, 102)),
        Tint::Green => ((52, 199, 89), (48, 209, 88)),
        Tint::Red => ((255, 59, 48), (255, 69, 58)),
    };
    let (r, g, b) = if dark { dark_rgb } else { light };
    Color32::from_rgb(r, g, b)
}

fn preference_path() -> Option<std::path::PathBuf> {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(std::path::PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| {
            std::env::var_os("HOME").map(|home| std::path::PathBuf::from(home).join(".config"))
        })
        .map(|root| root.join("pacmanager/theme"))
}

fn parse_preference(value: &str) -> egui::ThemePreference {
    match value.trim() {
        "light" => egui::ThemePreference::Light,
        "dark" => egui::ThemePreference::Dark,
        _ => egui::ThemePreference::System,
    }
}

pub fn theme_preference() -> egui::ThemePreference {
    preference_path()
        .and_then(|path| std::fs::read_to_string(path).ok())
        .map(|value| parse_preference(&value))
        .unwrap_or(egui::ThemePreference::System)
}

pub fn set_theme(
    ctx: &egui::Context,
    preference: egui::ThemePreference,
    persist: bool,
) -> Result<(), String> {
    ctx.set_theme(preference);
    if persist {
        let path = preference_path().ok_or("Não foi possível localizar a pasta de configuração")?;
        std::fs::create_dir_all(path.parent().expect("theme has a parent"))
            .map_err(|error| format!("Não foi possível salvar o tema: {error}"))?;
        let value = match preference {
            egui::ThemePreference::Light => "light",
            egui::ThemePreference::Dark => "dark",
            egui::ThemePreference::System => "system",
        };
        std::fs::write(path, value)
            .map_err(|error| format!("Não foi possível salvar o tema: {error}"))?;
    }
    Ok(())
}

/// Fontes Inter embutidas no binário, com a licença OFL em `assets/fonts`.
const INTER_REGULAR: &[u8] = include_bytes!("../assets/fonts/Inter-Regular.ttf");
const INTER_SEMIBOLD: &[u8] = include_bytes!("../assets/fonts/Inter-SemiBold.ttf");
const INTER_BOLD: &[u8] = include_bytes!("../assets/fonts/Inter-Bold.ttf");

const FAMILY_REGULAR: &str = "inter";
const FAMILY_SEMIBOLD: &str = "inter-semibold";
const FAMILY_BOLD: &str = "inter-bold";

fn install_fonts(fonts: &mut egui::FontDefinitions) {
    for (name, bytes) in [
        (FAMILY_REGULAR, INTER_REGULAR),
        (FAMILY_SEMIBOLD, INTER_SEMIBOLD),
        (FAMILY_BOLD, INTER_BOLD),
    ] {
        fonts
            .font_data
            .insert(name.into(), egui::FontData::from_static(bytes).into());
    }
    fonts
        .families
        .entry(egui::FontFamily::Proportional)
        .or_default()
        .insert(0, FAMILY_REGULAR.into());
    // As famílias com peso próprio repetem a proporcional como reserva, para
    // símbolos como "≥", que a Inter não desenha.
    let fallback = fonts.families[&egui::FontFamily::Proportional].clone();
    for name in [FAMILY_SEMIBOLD, FAMILY_BOLD] {
        let mut family = vec![name.to_owned()];
        family.extend(fallback.iter().cloned());
        fonts
            .families
            .insert(egui::FontFamily::Name(name.into()), family);
    }
}

pub fn install(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    install_fonts(&mut fonts);
    ctx.set_fonts(fonts);
    for theme in [egui::Theme::Light, egui::Theme::Dark] {
        let colors = theme_palette(theme);
        let mut style = (*ctx.style_of(theme)).clone();
        style.visuals = match theme {
            egui::Theme::Light => egui::Visuals::light(),
            egui::Theme::Dark => egui::Visuals::dark(),
        };
        style.visuals.override_text_color = Some(colors.text);
        // O Chrome aplica correção de gama na cobertura do texto; sem ela as
        // hastes do Inter saem mais finas e mais claras que no protótipo.
        style.visuals.text_options.color_transfer_function = match theme {
            egui::Theme::Light => egui::epaint::FontColorTransferFunction::Gamma(TEXT_GAMMA_LIGHT),
            egui::Theme::Dark => egui::epaint::FontColorTransferFunction::Gamma(TEXT_GAMMA_DARK),
        };
        style.visuals.text_options.font_hinting = false;
        style.visuals.panel_fill = colors.background;
        style.visuals.window_fill = colors.sheet;
        style.visuals.window_stroke = Stroke::new(1.0, colors.sheet_stroke);
        style.visuals.extreme_bg_color = colors.field;
        style.visuals.faint_bg_color = colors.group;
        style.visuals.code_bg_color = colors.code_bg;
        style.visuals.selection.stroke = Stroke::new(1.0, colors.accent);
        style.visuals.selection.bg_fill = colors.accent.gamma_multiply(0.28);
        style.visuals.hyperlink_color = colors.accent_text;
        style.visuals.error_fg_color = colors.red_text;
        style.visuals.text_cursor.stroke = Stroke::new(2.0, colors.accent);
        for visuals in [
            &mut style.visuals.widgets.inactive,
            &mut style.visuals.widgets.noninteractive,
            &mut style.visuals.widgets.hovered,
            &mut style.visuals.widgets.active,
            &mut style.visuals.widgets.open,
        ] {
            visuals.fg_stroke = Stroke::new(1.0, colors.text);
            visuals.bg_stroke = Stroke::new(1.0, colors.separator);
            visuals.corner_radius = 8.into();
        }
        style.visuals.widgets.inactive.bg_fill = colors.control;
        style.visuals.widgets.inactive.weak_bg_fill = colors.control;
        style.visuals.widgets.hovered.bg_fill = colors.control_hover;
        style.visuals.widgets.hovered.weak_bg_fill = colors.control_hover;
        style.visuals.widgets.active.bg_fill = colors.control_hover;
        style.visuals.widgets.active.weak_bg_fill = colors.control_hover;
        style.visuals.widgets.open.bg_fill = colors.control;
        style.visuals.widgets.open.weak_bg_fill = colors.control;
        style.visuals.window_corner_radius = 16.into();
        style.visuals.menu_corner_radius = 12.into();
        let shadow_alpha = if theme == egui::Theme::Dark { 120 } else { 24 };
        style.visuals.popup_shadow = egui::Shadow {
            offset: [0, 8],
            blur: 24,
            spread: 0,
            color: Color32::from_black_alpha(shadow_alpha),
        };
        style.visuals.window_shadow = egui::Shadow {
            offset: [0, 12],
            blur: 40,
            spread: 0,
            color: Color32::from_black_alpha(shadow_alpha + 12),
        };
        style.spacing.scroll = egui::style::ScrollStyle::floating();
        style.spacing.scroll.bar_width = 8.0;
        style.spacing.item_spacing = egui::vec2(10.0, 10.0);
        style.spacing.button_padding = egui::vec2(12.0, 6.0);
        // Tween deliberado para expandir, recolher e deslizar seleções.
        style.animation_time = 0.18;
        style
            .text_styles
            .insert(egui::TextStyle::Body, egui::FontId::proportional(13.0));
        style
            .text_styles
            .insert(egui::TextStyle::Button, font(TextRole::Headline));
        style
            .text_styles
            .insert(egui::TextStyle::Heading, font(TextRole::LargeTitle));
        style
            .text_styles
            .insert(egui::TextStyle::Small, egui::FontId::proportional(11.0));
        style
            .text_styles
            .insert(egui::TextStyle::Monospace, font(TextRole::Mono));
        ctx.set_style_of(theme, style);
    }
    ctx.set_theme(theme_preference());
}

/// Estilos de texto do protótipo: tamanho e peso de cada papel.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum TextRole {
    /// 26 Bold.
    LargeTitle,
    /// 19 Bold.
    Title2,
    /// 15 SemiBold.
    Title3,
    /// 13 SemiBold.
    Headline,
    /// 13 Regular.
    Body,
    /// 12 Regular.
    Callout,
    /// 11 Regular.
    Caption,
    /// 10,5 SemiBold em caixa alta.
    CaptionStrong,
    /// 11,5 Hack.
    Mono,
}

impl TextRole {
    pub fn size(self) -> f32 {
        match self {
            Self::LargeTitle => 26.0,
            Self::Title2 => 19.0,
            Self::Title3 => 15.0,
            Self::Headline | Self::Body => 13.0,
            Self::Callout => 12.0,
            Self::Caption => 11.0,
            Self::CaptionStrong => 10.5,
            Self::Mono => 11.5,
        }
    }
}

pub fn semibold_font(size: f32) -> egui::FontId {
    egui::FontId::new(size, egui::FontFamily::Name(FAMILY_SEMIBOLD.into()))
}

pub fn bold_font(size: f32) -> egui::FontId {
    egui::FontId::new(size, egui::FontFamily::Name(FAMILY_BOLD.into()))
}

/// Fonte de um papel tipográfico do protótipo.
pub fn font(role: TextRole) -> egui::FontId {
    match role {
        TextRole::LargeTitle | TextRole::Title2 => bold_font(role.size()),
        TextRole::Title3 | TextRole::Headline | TextRole::CaptionStrong => {
            semibold_font(role.size())
        }
        TextRole::Body | TextRole::Callout | TextRole::Caption => {
            egui::FontId::proportional(role.size())
        }
        TextRole::Mono => egui::FontId::monospace(role.size()),
    }
}

/// Texto com o papel tipográfico pedido.
pub fn text(role: TextRole, value: impl Into<String>) -> RichText {
    RichText::new(value).font(font(role))
}

/// Título em Bold, para largeTitle e title2.
pub fn heading(value: impl Into<String>, size: f32) -> RichText {
    RichText::new(value).font(bold_font(size))
}

/// Texto de destaque em SemiBold, para headlines e rótulos de ação.
pub fn headline(value: impl Into<String>, size: f32) -> RichText {
    RichText::new(value).font(semibold_font(size))
}

/// Moldura das folhas modais: fundo `sheet`, raio 16, 24 px de margem e a
/// sombra alta do protótipo.
pub fn sheet_frame(ctx: &egui::Context) -> egui::Frame {
    let colors = palette(ctx);
    let dark = ctx.theme() == egui::Theme::Dark;
    egui::Frame::new()
        .fill(colors.sheet)
        .stroke(Stroke::new(1.0, colors.sheet_stroke))
        .corner_radius(16)
        .inner_margin(egui::Margin::same(24))
        .shadow(egui::epaint::Shadow {
            offset: [0, 20],
            blur: 50,
            spread: 0,
            color: Color32::from_black_alpha(if dark { 90 } else { 64 }),
        })
}

#[derive(Clone, Copy, PartialEq)]
pub enum Tone {
    /// Ação principal: azul preenchido.
    Primary,
    /// Ação secundária: fundo neutro e texto azul.
    Secondary,
    /// Ação destrutiva: vermelho preenchido.
    Danger,
}

/// Suaviza a troca entre cores de repouso e hover.
fn hover_mix(ui: &egui::Ui, id: egui::Id, hovered: bool, rest: Color32, hover: Color32) -> Color32 {
    let t = ui
        .ctx()
        .animate_bool_with_time(id.with("hover_mix"), hovered, 0.12);
    rest.lerp_to_gamma(hover, t)
}

/// Chave do sinalizador de foco vindo do teclado.
fn focus_visible_id() -> egui::Id {
    egui::Id::new("pm_focus_visible")
}

/// Id estável a partir de qualquer valor hash, sem exigir `Debug`.
fn salted(id: egui::Id, salt: impl std::hash::Hash) -> egui::Id {
    use std::hash::Hasher;
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    salt.hash(&mut hasher);
    id.with(hasher.finish())
}

/// Guarda se o último evento foi teclado ou ponteiro; chame uma vez por frame,
/// no topo de `App::ui`, para os anéis de foco só aparecerem no teclado.
pub fn track_focus_visibility(ctx: &egui::Context) {
    let (tab, pointer) = ctx.input(|i| {
        (
            i.key_pressed(egui::Key::Tab),
            i.pointer.any_pressed() || i.pointer.any_released(),
        )
    });
    if tab {
        ctx.data_mut(|d| d.insert_temp(focus_visible_id(), true));
    } else if pointer {
        ctx.data_mut(|d| d.insert_temp(focus_visible_id(), false));
    }
}

/// Anel de foco de teclado ao redor de `rect`, só quando o foco veio do teclado.
pub fn focus_ring(
    ui: &egui::Ui,
    response: &Response,
    rect: Rect,
    radius: impl Into<egui::CornerRadius>,
) {
    if !response.has_focus()
        || !ui
            .ctx()
            .data(|d| d.get_temp(focus_visible_id()).unwrap_or(false))
    {
        return;
    }
    ui.painter().rect_stroke(
        rect.expand(2.0),
        radius,
        Stroke::new(2.0, palette(ui.ctx()).blue.gamma_multiply(0.6)),
        egui::StrokeKind::Middle,
    );
}

/// Tipos de botão em cápsula do protótipo.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ButtonKind {
    /// Ação principal: fundo `accent` e texto branco.
    Primary,
    /// Ação secundária: fundo `control` e texto `accentText`.
    Secondary,
    /// Ação neutra: fundo `control` e texto principal.
    Neutral,
    /// Ação destrutiva: fundo `control` e texto vermelho.
    Destructive,
}

/// Alturas do protótipo: 28 px nas barras e 24 px nas linhas.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ButtonSize {
    Large,
    Small,
}

impl ButtonSize {
    fn height(self) -> f32 {
        match self {
            Self::Large => 28.0,
            Self::Small => 24.0,
        }
    }

    fn padding(self) -> f32 {
        match self {
            Self::Large => 14.0,
            Self::Small => 12.0,
        }
    }

    fn text_size(self) -> f32 {
        match self {
            Self::Large => 13.0,
            Self::Small => 12.0,
        }
    }
}

/// Botão em cápsula, com o peso e as cores do protótipo.
#[derive(Clone, Copy)]
pub struct Button<'a> {
    label: &'a str,
    kind: ButtonKind,
    size: ButtonSize,
    enabled: bool,
    active: bool,
    min_width: f32,
    icon: Option<NavIcon>,
}

impl<'a> Button<'a> {
    pub fn new(label: &'a str) -> Self {
        Self {
            label,
            kind: ButtonKind::Secondary,
            size: ButtonSize::Large,
            enabled: true,
            active: false,
            min_width: 0.0,
            icon: None,
        }
    }

    pub fn kind(mut self, kind: ButtonKind) -> Self {
        self.kind = kind;
        self
    }

    pub fn small(mut self) -> Self {
        self.size = ButtonSize::Small;
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Estado selecionado, para filtros que alternam.
    pub fn active(mut self, active: bool) -> Self {
        self.active = active;
        self
    }

    pub fn min_width(mut self, width: f32) -> Self {
        self.min_width = width;
        self
    }

    pub fn icon(mut self, icon: NavIcon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Largura que o botão ocupa, para reservar espaço antes de desenhá-lo.
    pub fn width(&self, ui: &egui::Ui) -> f32 {
        let galley = ui.painter().layout_no_wrap(
            self.label.into(),
            semibold_font(self.size.text_size()),
            Color32::WHITE,
        );
        (galley.size().x + if self.icon.is_some() { 20.0 } else { 0.0 } + self.size.padding() * 2.0)
            .max(self.min_width)
    }

    pub fn show(self, ui: &mut egui::Ui) -> Response {
        ui.add_enabled_ui(self.enabled, |ui| button_impl(ui, self))
            .inner
    }
}

fn button_impl(ui: &mut egui::Ui, button: Button<'_>) -> Response {
    let colors = palette(ui.ctx());
    let height = button.size.height();
    let font = semibold_font(button.size.text_size());
    let icon_space = if button.icon.is_some() { 20.0 } else { 0.0 };
    let galley_width = ui
        .painter()
        .layout_no_wrap(button.label.into(), font.clone(), colors.text)
        .size()
        .x;
    let width = (galley_width + icon_space + button.size.padding() * 2.0).max(button.min_width);
    let (rest, hover, text) = match button.kind {
        ButtonKind::Primary => (
            colors.accent,
            colors.accent.lerp_to_gamma(Color32::WHITE, 0.12),
            Color32::WHITE,
        ),
        ButtonKind::Secondary | ButtonKind::Neutral | ButtonKind::Destructive if button.active => (
            colors.accent_soft,
            colors.accent_soft.lerp_to_gamma(colors.accent, 0.14),
            colors.accent_text,
        ),
        ButtonKind::Secondary => (colors.control, colors.control_hover, colors.accent_text),
        ButtonKind::Neutral => (colors.control, colors.control_hover, colors.text),
        ButtonKind::Destructive => (colors.control, colors.control_hover, colors.red_text),
    };
    let (rect, response) = ui.allocate_exact_size(
        egui::vec2(width, height),
        if ui.is_enabled() {
            egui::Sense::click()
        } else {
            egui::Sense::hover()
        },
    );
    let fill = if !ui.is_enabled() {
        colors.control
    } else if response.is_pointer_button_down_on() {
        colors.control_hover.lerp_to_gamma(rest, 0.35)
    } else {
        hover_mix(ui, response.id, response.hovered(), rest, hover)
    };
    let color = if ui.is_enabled() {
        text
    } else {
        colors.tertiary
    };
    ui.painter().rect_filled(rect, height * 0.5, fill);
    let galley = ui
        .painter()
        .layout_no_wrap(button.label.into(), font, color);
    let content = galley_width + icon_space;
    let mut left = rect.center().x - content * 0.5;
    if let Some(icon) = button.icon {
        draw_symbol(
            ui.painter(),
            Rect::from_min_size(egui::pos2(left, rect.center().y - 7.0), Vec2::splat(14.0)),
            icon,
            color,
        );
        left += icon_space;
    }
    ui.painter()
        .with_clip_rect(rect.shrink2(egui::vec2(4.0, 0.0)))
        .galley(
            egui::pos2(left, rect.center().y - galley.size().y * 0.5),
            galley,
            color,
        );
    response.widget_info(|| {
        egui::WidgetInfo::selected(
            egui::WidgetType::Button,
            ui.is_enabled(),
            button.active,
            button.label,
        )
    });
    focus_ring(ui, &response, rect, height * 0.5);
    if ui.is_enabled() {
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        response
    }
}

/// Cápsula principal de 28 px, com largura mínima própria.
pub fn pill(ui: &mut egui::Ui, label: &str, enabled: bool, primary: bool) -> Response {
    pill_sized(ui, label, enabled, primary, 88.0)
}

pub fn pill_sized(
    ui: &mut egui::Ui,
    label: &str,
    enabled: bool,
    primary: bool,
    width: f32,
) -> Response {
    let tone = if primary {
        Tone::Primary
    } else {
        Tone::Secondary
    };
    pill_tone(ui, label, enabled, tone, width)
}

/// Botão em cápsula; cresce para caber o rótulo quando `min_width` não basta.
pub fn pill_tone(
    ui: &mut egui::Ui,
    label: &str,
    enabled: bool,
    tone: Tone,
    min_width: f32,
) -> Response {
    let kind = match tone {
        Tone::Primary => ButtonKind::Primary,
        Tone::Secondary => ButtonKind::Secondary,
        Tone::Danger => ButtonKind::Destructive,
    };
    Button::new(label)
        .kind(kind)
        .enabled(enabled)
        .min_width(min_width)
        .show(ui)
}

/// Cápsula compacta para ações secundárias dentro de uma linha de conteúdo.
pub fn small_pill(ui: &mut egui::Ui, label: &str, enabled: bool, active: bool) -> Response {
    Button::new(label)
        .small()
        .enabled(enabled)
        .active(active)
        .show(ui)
}

/// Botão discreto para ações secundárias em cartões e rodapés.
pub fn subtle_button(ui: &mut egui::Ui, label: &str, accent: bool) -> Response {
    let colors = palette(ui.ctx());
    let font = semibold_font(ButtonSize::Small.text_size());
    let galley_width = ui
        .painter()
        .layout_no_wrap(label.into(), font.clone(), colors.secondary)
        .size()
        .x;
    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(galley_width + 20.0, 24.0), egui::Sense::click());
    let hover_bg = if accent {
        colors.accent_soft
    } else {
        colors.control_hover
    };
    let fill = if response.is_pointer_button_down_on() {
        hover_bg
    } else {
        hover_mix(
            ui,
            response.id,
            response.hovered(),
            Color32::TRANSPARENT,
            hover_bg,
        )
    };
    ui.painter().rect_filled(rect, 12.0, fill);
    let text_color = if accent {
        colors.accent_text
    } else if response.hovered() {
        colors.text
    } else {
        colors.secondary
    };
    let galley = ui.painter().layout_no_wrap(label.into(), font, text_color);
    ui.painter()
        .galley(rect.center() - galley.size() * 0.5, galley, text_color);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label));
    focus_ring(ui, &response, rect, 12);
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Botão circular compacto com ícone de remoção (`×`).
pub fn remove_icon_button(ui: &mut egui::Ui, tooltip: &str) -> Response {
    let colors = palette(ui.ctx());
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(24.0), egui::Sense::click());
    let fill = if response.is_pointer_button_down_on() {
        colors.red_soft
    } else {
        hover_mix(
            ui,
            response.id,
            response.hovered(),
            Color32::TRANSPARENT,
            colors.red_soft,
        )
    };
    ui.painter().circle_filled(rect.center(), 12.0, fill);
    let color = if response.hovered() {
        colors.red_text
    } else {
        colors.secondary
    };
    let r = 4.0;
    let c = rect.center();
    let stroke = Stroke::new(1.5, color);
    ui.painter()
        .line_segment([c + egui::vec2(-r, -r), c + egui::vec2(r, r)], stroke);
    ui.painter()
        .line_segment([c + egui::vec2(-r, r), c + egui::vec2(r, -r)], stroke);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, tooltip));
    response
        .on_hover_text(tooltip)
        .on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Desenha um glifo de navegação dentro de `rect`, na cor pedida.
pub fn line_icon_in(painter: &egui::Painter, rect: Rect, kind: NavIcon, color: Color32) {
    draw_symbol(painter, rect, kind, color);
}

/// Filtro em cápsula de 28 px com estado selecionado.
pub fn chip(ui: &mut egui::Ui, label: &str, selected: bool) -> Response {
    let colors = palette(ui.ctx());
    let font = if selected {
        semibold_font(TextRole::Body.size())
    } else {
        egui::FontId::proportional(TextRole::Body.size())
    };
    let galley_width = ui
        .painter()
        .layout_no_wrap(label.into(), font.clone(), colors.text)
        .size()
        .x;
    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(galley_width + 24.0, 28.0), egui::Sense::click());
    let (fill, text) = if selected {
        (colors.text, colors.background)
    } else {
        (
            hover_mix(
                ui,
                response.id,
                response.hovered(),
                colors.control,
                colors.control_hover,
            ),
            colors.text,
        )
    };
    ui.painter().rect_filled(rect, 14.0, fill);
    let galley = ui.painter().layout_no_wrap(label.into(), font, text);
    ui.painter()
        .galley(rect.center() - galley.size() * 0.5, galley, text);
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::Button, true, selected, label)
    });
    focus_ring(ui, &response, rect, 14);
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Interruptor com rótulo à esquerda.
pub fn toggle(ui: &mut egui::Ui, on: &mut bool, label: &str) -> Response {
    let colors = palette(ui.ctx());
    let font = egui::FontId::proportional(13.0);
    let galley = ui.painter().layout_no_wrap(label.into(), font, colors.text);
    let (rect, mut response) = ui.allocate_exact_size(
        egui::vec2(galley.size().x + 10.0 + SWITCH.x, 28.0),
        egui::Sense::click(),
    );
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    response
        .widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Checkbox, true, *on, label));
    let text_pos = egui::pos2(rect.left(), rect.center().y - galley.size().y * 0.5);
    ui.painter().galley(text_pos, galley, colors.text);
    draw_switch(
        ui,
        &response,
        *on,
        rect.right_center() - egui::vec2(SWITCH.x * 0.5, 0.0),
    );
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

const SWITCH: Vec2 = egui::vec2(34.0, 20.0);

fn draw_switch(ui: &egui::Ui, response: &Response, on: bool, center: egui::Pos2) {
    let colors = palette(ui.ctx());
    let t = ui.ctx().animate_bool_with_time(response.id, on, 0.15);
    let track = Rect::from_center_size(center, SWITCH);
    let off = colors.control;
    let fill = off.lerp_to_gamma(colors.accent, t);
    let fill = if ui.is_enabled() {
        fill
    } else {
        fill.gamma_multiply(0.5)
    };
    ui.painter().rect_filled(track, SWITCH.y * 0.5, fill);
    let knob_x = egui::lerp(
        (track.left() + SWITCH.y * 0.5)..=(track.right() - SWITCH.y * 0.5),
        t,
    );
    let knob = egui::pos2(knob_x, track.center().y);
    ui.painter().circle_filled(
        knob + egui::vec2(0.0, 0.5),
        SWITCH.y * 0.5 - 1.5,
        Color32::from_black_alpha(40),
    );
    ui.painter()
        .circle_filled(knob, SWITCH.y * 0.5 - 2.0, Color32::WHITE);
}

/// Linha de opção com título, descrição e interruptor alinhado à direita.
pub fn switch_row(ui: &mut egui::Ui, on: &mut bool, title: &str, detail: &str) -> Response {
    let colors = palette(ui.ctx());
    let (rect, mut response) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 40.0), egui::Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::Checkbox, ui.is_enabled(), *on, title)
    });
    let text = if ui.is_enabled() {
        colors.text
    } else {
        colors.secondary
    };
    ui.painter().text(
        rect.left_center() - egui::vec2(0.0, 8.0),
        egui::Align2::LEFT_CENTER,
        title,
        egui::FontId::proportional(13.0),
        text,
    );
    ui.painter().text(
        rect.left_center() + egui::vec2(0.0, 9.0),
        egui::Align2::LEFT_CENTER,
        detail,
        egui::FontId::proportional(11.0),
        colors.secondary,
    );
    draw_switch(
        ui,
        &response,
        *on,
        rect.right_center() - egui::vec2(SWITCH.x * 0.5, 0.0),
    );
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Caixa de seleção solta de 18 px, para o começo de uma linha. O rótulo fica
/// só para o leitor de tela: a linha já mostra o nome.
pub fn checkbox(ui: &mut egui::Ui, checked: &mut bool, label: &str) -> Response {
    let (rect, mut response) =
        ui.allocate_exact_size(Vec2::splat(CHECKBOX_SIZE), egui::Sense::click());
    if response.clicked() {
        *checked = !*checked;
        response.mark_changed();
    }
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::Checkbox, ui.is_enabled(), *checked, label)
    });
    draw_checkbox(ui, &response, rect, *checked);
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

const CHECKBOX_SIZE: f32 = 18.0;

/// O quadrado da caixa de seleção, com o mesmo desenho nas duas formas.
fn draw_checkbox(ui: &egui::Ui, response: &Response, box_rect: Rect, checked: bool) {
    let colors = palette(ui.ctx());
    let t = ui
        .ctx()
        .animate_bool_with_time(response.id.with("checked"), checked, 0.12);
    let hover = ui.ctx().animate_bool_with_time(
        response.id.with("hover"),
        response.hovered() && ui.is_enabled(),
        0.12,
    );
    let fill = colors.control.lerp_to_gamma(colors.accent, t);
    // O fio do `separator` some no fundo do grupo no tema claro; o contorno
    // vazio usa o tom do texto terciário para a caixa aparecer.
    let rest_border = colors.tertiary.lerp_to_gamma(colors.accent, hover * 0.6);
    let border = rest_border.lerp_to_gamma(colors.accent, t);
    ui.painter().rect_filled(box_rect, 5, fill);
    ui.painter().rect_stroke(
        box_rect,
        5,
        Stroke::new(1.0, border),
        egui::StrokeKind::Inside,
    );
    if t > 0.0 {
        draw_symbol(
            ui.painter(),
            box_rect.shrink(3.5),
            NavIcon::Check,
            Color32::WHITE.gamma_multiply(t),
        );
    }
}

/// Linha de confirmação com caixa de seleção desenhada.
pub fn checkbox_row(ui: &mut egui::Ui, checked: &mut bool, label: &str) -> Response {
    let colors = palette(ui.ctx());
    let font = egui::FontId::proportional(13.0);
    let wrap_width = (ui.available_width() - 28.0).max(80.0);
    let galley = ui
        .painter()
        .layout(label.into(), font, colors.text, wrap_width);
    let (rect, mut response) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), (galley.size().y + 10.0).max(26.0)),
        egui::Sense::click(),
    );
    if response.clicked() {
        *checked = !*checked;
        response.mark_changed();
    }
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::Checkbox, ui.is_enabled(), *checked, label)
    });
    let box_rect = Rect::from_center_size(
        egui::pos2(rect.left() + 9.0, rect.center().y),
        Vec2::splat(CHECKBOX_SIZE),
    );
    draw_checkbox(ui, &response, box_rect, *checked);
    let text = if ui.is_enabled() {
        colors.text
    } else {
        colors.secondary
    };
    ui.painter().galley(
        egui::pos2(
            box_rect.right() + 10.0,
            rect.center().y - galley.size().y * 0.5,
        ),
        galley,
        text,
    );
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Botão de filtros com rótulo e dica próprios.
pub fn filter_button_labeled(ui: &mut egui::Ui, active: bool, tooltip: &str) -> Response {
    filter_button_impl(ui, active, tooltip, None)
}

fn filter_button_impl(
    ui: &mut egui::Ui,
    active: bool,
    label: &str,
    active_tooltip: Option<&str>,
) -> Response {
    let colors = palette(ui.ctx());
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(16.0), egui::Sense::click());
    let open = egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&response));
    let background = Rect::from_center_size(rect.center(), Vec2::splat(24.0));
    let fill = if open {
        colors.selection
    } else {
        hover_mix(
            ui,
            response.id,
            response.hovered(),
            Color32::TRANSPARENT,
            colors.control_hover,
        )
    };
    ui.painter().rect_filled(background, 6.0, fill);
    let color = if active {
        colors.accent_text
    } else if open || response.hovered() {
        colors.text
    } else {
        colors.secondary
    };
    draw_symbol(ui.painter(), rect.shrink(0.5), NavIcon::Filters, color);
    if active {
        ui.painter()
            .circle_filled(rect.right_top() + egui::vec2(1.0, -1.0), 3.0, colors.accent);
    }
    response
        .widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Button, true, active, label));
    focus_ring(ui, &response, background, 6);
    let hint = if active {
        active_tooltip.unwrap_or(label)
    } else {
        label
    };
    response
        .on_hover_text(hint)
        .on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Botão discreto da barra lateral com ícone e rótulo, no estilo da navegação.
pub fn sidebar_button(ui: &mut egui::Ui, icon: NavIcon, label: &str) -> Response {
    let colors = palette(ui.ctx());
    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 28.0), egui::Sense::click());
    let open = egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&response));
    let fill = if open {
        colors.selection
    } else {
        hover_mix(
            ui,
            response.id,
            response.hovered(),
            Color32::TRANSPARENT,
            colors.control_hover,
        )
    };
    ui.painter().rect_filled(rect, 8.0, fill);
    let color = if open || response.hovered() {
        colors.text
    } else {
        colors.secondary
    };
    draw_symbol(
        ui.painter(),
        Rect::from_center_size(
            rect.left_center() + egui::vec2(16.0, 0.0),
            Vec2::splat(16.0),
        ),
        icon,
        color,
    );
    ui.painter().text(
        rect.left_center() + egui::vec2(32.0, 0.0),
        egui::Align2::LEFT_CENTER,
        label,
        font(TextRole::Body),
        color,
    );
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label));
    focus_ring(ui, &response, rect, 8);
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Item de menu com marca de seleção à esquerda.
pub fn menu_item(ui: &mut egui::Ui, label: &str, checked: bool) -> Response {
    let colors = palette(ui.ctx());
    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 28.0), egui::Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::RadioButton, true, checked, label)
    });
    let fill = hover_mix(
        ui,
        response.id,
        response.hovered(),
        Color32::TRANSPARENT,
        colors.control_hover,
    );
    ui.painter().rect_filled(rect, 8.0, fill);
    if checked {
        draw_symbol(
            ui.painter(),
            Rect::from_center_size(
                rect.left_center() + egui::vec2(16.0, 0.0),
                Vec2::splat(12.0),
            ),
            NavIcon::Check,
            colors.accent_text,
        );
    }
    ui.painter().text(
        rect.left_center() + egui::vec2(32.0, 0.0),
        egui::Align2::LEFT_CENTER,
        label,
        font(TextRole::Body),
        colors.text,
    );
    focus_ring(ui, &response, rect, 8);
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Desenha uma lista agrupada e devolve a resposta da área inteira.
pub fn group<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let response = egui::Frame::new()
        .fill(palette(ui.ctx()).group)
        .corner_radius(12)
        .inner_margin(egui::Margin::ZERO)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            add(ui)
        });
    response.inner
}

/// Linha de lista agrupada: 14 px de recuo, separador a partir de `inset` e
/// realce `groupHover` no hover. O separador não aparece na última linha.
pub fn row<R>(
    ui: &mut egui::Ui,
    id_salt: impl std::hash::Hash,
    height: f32,
    inset: f32,
    last: bool,
    add: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    row_impl(ui, id_salt, height, inset, last, false, add).1
}

/// Como `row`, mas a linha inteira responde ao clique, para abrir um item.
pub fn clickable_row<R>(
    ui: &mut egui::Ui,
    id_salt: impl std::hash::Hash,
    height: f32,
    inset: f32,
    last: bool,
    add: impl FnOnce(&mut egui::Ui) -> R,
) -> (Response, R) {
    row_impl(ui, id_salt, height, inset, last, true, add)
}

fn row_impl<R>(
    ui: &mut egui::Ui,
    id_salt: impl std::hash::Hash,
    height: f32,
    inset: f32,
    last: bool,
    clickable: bool,
    add: impl FnOnce(&mut egui::Ui) -> R,
) -> (Response, R) {
    let colors = palette(ui.ctx());
    let (rect, response) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), height),
        if clickable {
            egui::Sense::click()
        } else {
            egui::Sense::hover()
        },
    );
    let id = salted(ui.id(), id_salt);
    let hover = ui
        .ctx()
        .animate_bool_with_time(id.with("row_hover"), response.hovered(), 0.12);
    if hover > 0.0 {
        ui.painter().rect_filled(
            rect,
            0.0,
            colors.group.lerp_to_gamma(colors.group_hover, hover),
        );
    }
    if !last {
        ui.painter().rect_filled(
            Rect::from_min_max(
                egui::pos2(rect.left() + inset, rect.bottom() - 1.0),
                rect.right_bottom(),
            ),
            0.0,
            colors.separator,
        );
    }
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .id_salt(("row", id))
            .max_rect(egui::Rect::from_min_max(
                egui::pos2(rect.left() + 14.0, rect.top()),
                egui::pos2(rect.right() - 14.0, rect.bottom()),
            ))
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    child.spacing_mut().item_spacing.x = 12.0;
    let inner = add(&mut child);
    if clickable {
        focus_ring(ui, &response, rect, 0);
    }
    (response, inner)
}

/// Bloco quadrado com cantos arredondados e glifo branco, para cabeçalhos.
pub fn icon_tile(ui: &mut egui::Ui, icon: NavIcon, tint: Tint, size: f32) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::hover());
    let fill = tint_color(ui.ctx(), tint);
    ui.painter().rect_filled(rect, size * 0.25, fill);
    draw_symbol(
        ui.painter(),
        Rect::from_center_size(rect.center(), Vec2::splat(size * 0.57)),
        icon,
        Color32::WHITE,
    );
    response
}

/// Rótulo semibold acima de um grupo de lista, com um contador à direita.
pub fn group_label(ui: &mut egui::Ui, title: &str, right: &str) {
    let colors = palette(ui.ctx());
    let (rect, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 23.0), egui::Sense::hover());
    ui.painter().text(
        egui::pos2(rect.left() + 14.0, rect.top()),
        egui::Align2::LEFT_TOP,
        title,
        semibold_font(TextRole::Headline.size()),
        colors.secondary,
    );
    if !right.is_empty() {
        ui.painter().text(
            egui::pos2(rect.right() - 14.0, rect.top() + 8.5),
            egui::Align2::RIGHT_CENTER,
            right,
            egui::FontId::proportional(TextRole::Callout.size()),
            colors.secondary,
        );
    }
}

/// Como `group_label`, mas com controles à direita, antes do contador.
pub fn group_label_with<R>(
    ui: &mut egui::Ui,
    title: &str,
    right: &str,
    add: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let colors = palette(ui.ctx());
    // O título e o contador ficam na mesma altura de `group_label`; os botões
    // de 24 px se centram nessa linha e deixam 8 px de folga até a lista.
    let (rect, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 29.0), egui::Sense::hover());
    let line_y = rect.top() + 8.5;
    ui.painter().text(
        egui::pos2(rect.left() + 14.0, line_y),
        egui::Align2::LEFT_CENTER,
        title,
        semibold_font(TextRole::Headline.size()),
        colors.secondary,
    );
    let mut controls_right = rect.right() - 14.0;
    if !right.is_empty() {
        let galley = ui.painter().layout_no_wrap(
            right.to_owned(),
            egui::FontId::proportional(TextRole::Callout.size()),
            colors.secondary,
        );
        let size = galley.size();
        ui.painter().galley(
            egui::pos2(rect.right() - 14.0 - size.x, line_y - size.y * 0.5),
            galley,
            colors.secondary,
        );
        controls_right -= size.x + 12.0;
    }
    let max_rect = Rect::from_min_max(
        egui::pos2(rect.left() + 14.0, line_y - 12.0),
        egui::pos2(controls_right, line_y + 12.0),
    );
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .id_salt(("group_label", title))
            .max_rect(max_rect)
            .layout(egui::Layout::right_to_left(egui::Align::Center)),
    );
    child.spacing_mut().item_spacing.x = 10.0;
    add(&mut child)
}

/// Estado curto de uma linha: texto, atenção, sucesso ou carregando.
/// Estado curto de uma linha: texto, atenção, sucesso ou carregando.
pub enum Status<'a> {
    Text(&'a str),
    Attention(&'a str),
    Success(&'a str),
    Loading(&'a str),
}

/// Glifo opcional seguido do texto, na ordem visual pedida.
pub fn status_label(ui: &mut egui::Ui, status: Status) -> Response {
    let colors = palette(ui.ctx());
    let (text, kind) = match status {
        Status::Text(text) => (text, 0_u8),
        Status::Attention(text) => (text, 1),
        Status::Success(text) => (text, 2),
        Status::Loading(text) => (text, 3),
    };
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let galley =
            ui.painter()
                .layout_no_wrap(text.to_owned(), font(TextRole::Callout), colors.secondary);
        let (rect, response) = ui.allocate_exact_size(galley.size(), egui::Sense::hover());
        ui.painter().galley(rect.min, galley, colors.secondary);
        match kind {
            1 => {
                let (rect, _) = ui.allocate_exact_size(Vec2::splat(7.0), egui::Sense::hover());
                ui.painter()
                    .circle_filled(rect.center(), 3.5, colors.orange);
            }
            2 => {
                let (rect, _) = ui.allocate_exact_size(Vec2::splat(14.0), egui::Sense::hover());
                ui.painter()
                    .circle_filled(rect.center(), 7.0, tint_color(ui.ctx(), Tint::Green));
                let at = |x: f32, y: f32| rect.min + egui::vec2(x * 14.0, y * 14.0);
                ui.painter().add(egui::Shape::line(
                    vec![at(0.28, 0.52), at(0.44, 0.68), at(0.72, 0.34)],
                    Stroke::new(1.6, Color32::WHITE),
                ));
            }
            3 => {
                ui.add(egui::Spinner::new().size(13.0));
            }
            _ => {}
        }
        response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, text));
        response
    })
    .inner
}

/// Botão circular de 28 px com glifo e dica, para ações de linha.
pub fn icon_button(ui: &mut egui::Ui, icon: NavIcon, tooltip: &str) -> Response {
    icon_button_impl(ui, icon, tooltip, false, 28.0)
}

/// Botão circular de 24 px com glifo e dica, para ações dentro de linhas.
pub fn small_icon_button(ui: &mut egui::Ui, icon: NavIcon, tooltip: &str) -> Response {
    icon_button_impl(ui, icon, tooltip, false, 24.0)
}

/// Botão circular de 28 px com fundo `control`, como no protótipo.
pub fn bordered_icon_button(ui: &mut egui::Ui, icon: NavIcon, tooltip: &str) -> Response {
    icon_button_impl(ui, icon, tooltip, true, 28.0)
}

fn icon_button_impl(
    ui: &mut egui::Ui,
    icon: NavIcon,
    tooltip: &str,
    bordered: bool,
    size: f32,
) -> Response {
    let colors = palette(ui.ctx());
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::click());
    let rest = if bordered {
        colors.control
    } else {
        Color32::TRANSPARENT
    };
    let fill = if response.is_pointer_button_down_on() {
        colors.control_hover
    } else {
        hover_mix(
            ui,
            response.id,
            response.hovered(),
            rest,
            colors.control_hover,
        )
    };
    if bordered || fill != Color32::TRANSPARENT {
        ui.painter().circle_filled(rect.center(), size * 0.5, fill);
    }
    let color = if response.hovered() {
        colors.text
    } else {
        colors.secondary
    };
    draw_symbol(
        ui.painter(),
        Rect::from_center_size(rect.center(), Vec2::splat(16.0)),
        icon,
        color,
    );
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, tooltip));
    focus_ring(ui, &response, rect, size * 0.5);
    response
        .on_hover_text(tooltip)
        .on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Tempo em que a cápsula mostra a confirmação de cópia, em segundos.
const COPY_FEEDBACK: f64 = 1.5;

/// Copia `text` quando o botão é clicado e informa se a confirmação está no ar.
fn copy_feedback(ui: &mut egui::Ui, id: egui::Id, response: &Response, text: &str) -> bool {
    let now = ui.input(|i| i.time);
    let clicked_at = ui.data(|d| d.get_temp::<f64>(id));
    let mut copied = clicked_at.is_some_and(|at| now - at < COPY_FEEDBACK);
    if response.clicked() {
        ui.ctx().copy_text(text.to_owned());
        ui.data_mut(|d| d.insert_temp(id, now));
        copied = true;
    }
    if let Some(at) = clicked_at {
        let remaining = at + COPY_FEEDBACK - now;
        if remaining > 0.0 {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_secs_f64(remaining));
        }
    }
    copied
}

/// Largura estável da cápsula de cópia, com o maior dos dois rótulos.
fn copy_button_width(ui: &egui::Ui, label: &str, copied_label: &str) -> f32 {
    let font = bold_font(11.5);
    let widest = [label, copied_label].iter().fold(0.0_f32, |widest, text| {
        widest.max(
            ui.painter()
                .layout_no_wrap((*text).to_owned(), font.clone(), Color32::WHITE)
                .size()
                .x,
        )
    });
    widest + 36.0
}

/// Cápsula de cópia com glifo e confirmação temporária, de largura estável.
pub fn copy_button(
    ui: &mut egui::Ui,
    id_salt: impl std::hash::Hash,
    text: &str,
    label: &str,
    copied_label: &str,
) -> Response {
    let colors = palette(ui.ctx());
    let id = salted(ui.id(), id_salt);
    let (rect, response) = ui.allocate_exact_size(
        egui::vec2(copy_button_width(ui, label, copied_label), 24.0),
        egui::Sense::click(),
    );
    let copied = copy_feedback(ui, id, &response, text);
    let fill = hover_mix(
        ui,
        response.id,
        response.hovered(),
        Color32::TRANSPARENT,
        colors.accent_soft,
    );
    ui.painter().rect_filled(rect, 12, fill);
    let color = if copied { colors.success } else { colors.blue };
    draw_symbol(
        ui.painter(),
        Rect::from_center_size(
            egui::pos2(rect.left() + 16.0, rect.center().y),
            Vec2::splat(12.0),
        ),
        if copied {
            NavIcon::Check
        } else {
            NavIcon::Copy
        },
        color,
    );
    let font = bold_font(11.5);
    let galley = ui.painter().layout_no_wrap(
        if copied { copied_label } else { label }.to_owned(),
        font,
        color,
    );
    ui.painter().galley(
        egui::pos2(rect.left() + 26.0, rect.center().y - galley.size().y * 0.5),
        galley,
        color,
    );
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label));
    focus_ring(ui, &response, rect, 12);
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Botão circular de copiar, com a mesma confirmação temporária da cápsula.
pub fn copy_icon_button(
    ui: &mut egui::Ui,
    id_salt: impl std::hash::Hash,
    text: &str,
    tooltip: &str,
    copied_tooltip: &str,
) -> Response {
    let id = salted(ui.id(), id_salt);
    let colors = palette(ui.ctx());
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(24.0), egui::Sense::click());
    let copied = copy_feedback(ui, id, &response, text);
    let fill = hover_mix(
        ui,
        response.id,
        response.hovered(),
        Color32::TRANSPARENT,
        colors.control_hover,
    );
    if fill != Color32::TRANSPARENT {
        ui.painter().circle_filled(rect.center(), 12.0, fill);
    }
    let color = if copied {
        colors.success
    } else {
        colors.secondary
    };
    draw_symbol(
        ui.painter(),
        Rect::from_center_size(rect.center(), Vec2::splat(14.0)),
        if copied {
            NavIcon::Check
        } else {
            NavIcon::Copy
        },
        color,
    );
    let label = if copied { copied_tooltip } else { tooltip };
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label));
    focus_ring(ui, &response, rect, 12);
    response
        .on_hover_text(label)
        .on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Linha de comando de um modal: glifo de terminal, comando em Hack e o botão
/// de copiar à direita.
pub fn command_row(
    ui: &mut egui::Ui,
    id_salt: impl std::hash::Hash,
    command: &str,
    tooltip: &str,
    copied_tooltip: &str,
) -> Response {
    let colors = palette(ui.ctx());
    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 34.0), egui::Sense::hover());
    ui.painter().rect_filled(rect, 8.0, colors.code_bg);
    ui.painter().rect_stroke(
        rect,
        8.0,
        Stroke::new(1.0, colors.separator),
        egui::StrokeKind::Inside,
    );
    draw_symbol(
        ui.painter(),
        Rect::from_center_size(
            egui::pos2(rect.left() + 19.0, rect.center().y),
            Vec2::splat(14.0),
        ),
        NavIcon::Terminal,
        colors.tertiary,
    );
    let copy_rect = Rect::from_min_size(
        egui::pos2(rect.right() - 30.0, rect.center().y - 12.0),
        Vec2::splat(24.0),
    );
    let text_left = rect.left() + 34.0;
    let mut job = egui::text::LayoutJob::single_section(
        command.to_owned(),
        egui::TextFormat {
            font_id: egui::FontId::monospace(12.0),
            color: colors.text,
            ..Default::default()
        },
    );
    job.wrap = egui::text::TextWrapping {
        max_width: (copy_rect.left() - 8.0 - text_left).max(40.0),
        max_rows: 1,
        break_anywhere: true,
        overflow_character: Some('…'),
    };
    let galley = ui.painter().layout_job(job);
    ui.painter().galley(
        egui::pos2(text_left, rect.center().y - galley.size().y * 0.5),
        galley,
        colors.text,
    );
    let id = salted(ui.id(), id_salt);
    let mut copy_ui = ui.new_child(
        egui::UiBuilder::new()
            .id_salt(("copy", id))
            .max_rect(copy_rect),
    );
    copy_icon_button(&mut copy_ui, id, command, tooltip, copied_tooltip);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, command));
    response
}

/// Largura da cápsula de cópia para o rótulo em uso: 12 px de margem, o
/// glifo de 14 px, 6 px de respiro e o texto.
fn copy_capsule_width(ui: &egui::Ui, label: &str) -> f32 {
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), semibold_font(12.0), Color32::WHITE);
    galley.size().x + 44.0
}

/// Cápsula neutra de 24 px com glifo de cópia e confirmação temporária.
pub fn copy_capsule(
    ui: &mut egui::Ui,
    id_salt: impl std::hash::Hash,
    text: &str,
    label: &str,
    copied_label: &str,
) -> Response {
    let colors = palette(ui.ctx());
    let id = salted(ui.id(), id_salt);
    let font = semibold_font(12.0);
    let now = ui.input(|i| i.time);
    let clicked_at = ui.data(|d| d.get_temp::<f64>(id));
    let mut copied = clicked_at.is_some_and(|at| now - at < COPY_FEEDBACK);
    let label = if copied { copied_label } else { label };
    let width = copy_capsule_width(ui, label);
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, 24.0), egui::Sense::click());
    if response.clicked() {
        ui.ctx().copy_text(text.to_owned());
        ui.data_mut(|d| d.insert_temp(id, now));
        copied = true;
    }
    if let Some(at) = ui.data(|d| d.get_temp::<f64>(id)) {
        let remaining = at + COPY_FEEDBACK - now;
        if remaining > 0.0 {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_secs_f64(remaining));
        }
    }
    let fill = hover_mix(
        ui,
        response.id,
        response.hovered(),
        colors.control,
        colors.control_hover,
    );
    ui.painter().rect_filled(rect, 12.0, fill);
    draw_symbol(
        ui.painter(),
        Rect::from_center_size(
            egui::pos2(rect.left() + 19.0, rect.center().y),
            Vec2::splat(14.0),
        ),
        if copied {
            NavIcon::Check
        } else {
            NavIcon::Copy
        },
        colors.text,
    );
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font, colors.text);
    ui.painter().galley(
        egui::pos2(rect.left() + 32.0, rect.center().y - galley.size().y * 0.5),
        galley,
        colors.text,
    );
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label));
    focus_ring(ui, &response, rect, 12);
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Respiro lateral do código no meio de um parágrafo.
const INLINE_CODE_PAD_X: f32 = 4.0;
/// Respiro vertical do código no meio de um parágrafo.
const INLINE_CODE_PAD_Y: f32 = 1.0;
/// Quanto o chip sobe para ficar na linha do texto: o `horizontal_wrapped`
/// alinha o widget pela linha de base, abaixo do topo da linha.
const INLINE_CODE_RAISE: f32 = 1.0;

/// Código no meio de um parágrafo: mono 12 sobre `code_bg`, canto de 4 px e
/// 4 px de respiro lateral, ancorado na linha de `line_height` do texto para
/// não crescer a entrelinha.
pub fn inline_code(ui: &mut egui::Ui, text: &str, line_height: f32) -> Response {
    let colors = palette(ui.ctx());
    let mono = egui::FontId::monospace(12.0);
    let row = ui.fonts_mut(|fonts| fonts.row_height(&mono));
    let mut job = egui::text::LayoutJob::default();
    job.append(
        text,
        0.0,
        egui::TextFormat {
            font_id: mono,
            color: colors.text,
            line_height: Some(line_height),
            ..Default::default()
        },
    );
    let galley = ui.painter().layout_job(job);
    let width = galley.size().x + INLINE_CODE_PAD_X * 2.0;
    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(width, line_height), egui::Sense::hover());
    // O chip cobre a caixa da fonte mono com 1 px de respiro acima e abaixo,
    // como o `padding: 1px 4px` do protótipo. O `horizontal_wrapped` alinha o
    // widget pela linha de base, abaixo do topo da linha do texto, daí o recuo
    // de `INLINE_CODE_RAISE`.
    let chip = egui::Rect::from_min_size(
        egui::pos2(rect.left(), rect.top() - INLINE_CODE_RAISE),
        egui::vec2(width, row + INLINE_CODE_PAD_Y * 2.0),
    );
    ui.painter().rect_filled(chip, 4.0, colors.code_bg);
    ui.painter().galley(
        egui::pos2(rect.left() + INLINE_CODE_PAD_X, rect.top()),
        galley,
        colors.text,
    );
    response
}

/// Bloco de comando como no artigo do protótipo: fundo `codeBg`, canto de
/// 10 px, borda interna de 1 px e a cápsula neutra de cópia à direita.
pub fn code_block_reading(
    ui: &mut egui::Ui,
    id_salt: impl std::hash::Hash,
    code: &str,
    copy: &str,
    copied: &str,
) -> Response {
    let colors = palette(ui.ctx());
    let mono = egui::FontId::monospace(12.0);
    let row = ui.fonts_mut(|fonts| fonts.row_height(&mono));
    let capsule = copy_capsule_width(ui, copy).max(copy_capsule_width(ui, copied));
    // Margens do protótipo: 14 px à esquerda, 10 px à direita.
    let inner = (ui.available_width() - 24.0).max(60.0);
    let text_width = (inner - capsule - 12.0).max(40.0);
    let galley = ui
        .painter()
        .layout(code.to_owned(), mono, colors.text, text_width);
    let lines = ((galley.size().y / row).round() as usize).max(1);
    // Um comando de uma linha cabe na altura da cápsula de cópia e os dois
    // ficam centrados no bloco. Com mais linhas o texto manda e a cápsula fica
    // no centro da primeira linha.
    let height = if lines <= 1 { 24.0 } else { row * lines as f32 };
    let (pad_top, pad_bottom): (i8, i8) = if lines <= 1 { (10, 10) } else { (12, 10) };
    let response = egui::Frame::new()
        .fill(colors.code_bg)
        .corner_radius(10)
        .inner_margin(egui::Margin {
            left: 14,
            right: 10,
            top: pad_top,
            bottom: pad_bottom,
        })
        .show(ui, |ui| {
            let (rect, _) = ui.allocate_exact_size(
                egui::vec2(ui.available_width(), height),
                egui::Sense::hover(),
            );
            let line_center = rect.top() + if lines <= 1 { height * 0.5 } else { row * 0.5 };
            let copy_rect = egui::Rect::from_min_size(
                egui::pos2(rect.right() - capsule, line_center - 12.0),
                egui::vec2(capsule, 24.0),
            );
            let mut button = ui.new_child(
                egui::UiBuilder::new()
                    .id_salt("code_copy")
                    .max_rect(copy_rect)
                    .layout(egui::Layout::left_to_right(egui::Align::Center)),
            );
            copy_capsule(&mut button, id_salt, code, copy, copied);
            // O comando é desenhado com a caixa centrada na linha, como a
            // cápsula, para os dois ficarem na mesma altura.
            let mut text = ui.new_child(
                egui::UiBuilder::new()
                    .id_salt("code_text")
                    .max_rect(egui::Rect::from_min_size(
                        egui::pos2(rect.left(), rect.top() + (height - galley.size().y) * 0.5),
                        egui::vec2(text_width, galley.size().y),
                    ))
                    .layout(egui::Layout::top_down(egui::Align::Min)),
            );
            text.add(
                egui::Label::new(
                    RichText::new(code)
                        .monospace()
                        .size(12.0)
                        .color(colors.text),
                )
                .wrap()
                .selectable(true),
            );
        })
        .response;
    // A borda de 1 px fica por dentro do bloco, sem aumentar o tamanho dele.
    ui.painter().rect_stroke(
        response.rect,
        10.0,
        Stroke::new(1.0, colors.separator),
        egui::StrokeKind::Inside,
    );
    response
}

/// Controle segmentado com polegar animado entre as opções.
pub fn segmented_control(
    ui: &mut egui::Ui,
    id_salt: impl std::hash::Hash,
    labels: &[&str],
    selected: &mut usize,
) -> Response {
    let colors = palette(ui.ctx());
    let text_font = font(TextRole::Callout);
    let widest = labels.iter().fold(0.0_f32, |widest, label| {
        widest.max(
            ui.painter()
                .layout_no_wrap((*label).to_owned(), text_font.clone(), colors.text)
                .size()
                .x,
        )
    });
    let width = (widest + 16.0) * labels.len() as f32 + 4.0;
    segmented_control_width(ui, id_salt, labels, selected, width)
}

/// Controle segmentado com largura fixa; cada segmento ocupa a mesma fração.
pub fn segmented_control_width(
    ui: &mut egui::Ui,
    id_salt: impl std::hash::Hash,
    labels: &[&str],
    selected: &mut usize,
    width: f32,
) -> Response {
    let colors = palette(ui.ctx());
    let text_font = font(TextRole::Callout);
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, 24.0), egui::Sense::hover());
    let mut response = response;
    let id = salted(ui.id(), id_salt);
    ui.painter().rect_filled(rect, 7.0, colors.control);
    let segment = (width - 4.0) / labels.len().max(1) as f32;
    let slide = ui
        .ctx()
        .animate_value_with_time(id.with("thumb"), *selected as f32, 0.18);
    let thumb = Rect::from_min_size(
        egui::pos2(rect.left() + 2.0 + slide * segment, rect.top() + 2.0),
        egui::vec2(segment, 20.0),
    );
    // Sombra de 2 px sob o polegar, sem desfoque no tamanho do protótipo.
    ui.painter().rect_filled(
        thumb.translate(egui::vec2(0.0, 1.0)),
        5.0,
        Color32::from_black_alpha(if ui.visuals().dark_mode { 70 } else { 26 }),
    );
    ui.painter().rect_filled(thumb, 5.0, colors.sheet);
    for (index, label) in labels.iter().enumerate() {
        let cell = Rect::from_min_size(
            egui::pos2(rect.left() + 2.0 + index as f32 * segment, rect.top() + 2.0),
            egui::vec2(segment, 20.0),
        );
        let cell_response = ui.interact(cell, id.with(("segment", index)), egui::Sense::click());
        if cell_response.clicked() {
            *selected = index;
            response.mark_changed();
        }
        let active = index == *selected;
        let color = if active || cell_response.hovered() {
            colors.text
        } else {
            colors.secondary
        };
        let galley = ui.painter().layout_no_wrap(
            (*label).to_owned(),
            if active {
                semibold_font(TextRole::Callout.size())
            } else {
                text_font.clone()
            },
            color,
        );
        ui.painter()
            .galley(cell.center() - galley.size() * 0.5, galley, color);
        cell_response.widget_info(|| {
            egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, active, *label)
        });
        focus_ring(ui, &cell_response, cell, 5);
        let _ = cell_response.on_hover_cursor(egui::CursorIcon::PointingHand);
    }
    response
}

/// Resultado de uma seção retrátil: o pedido de alternância.
pub struct Disclosure {
    /// Verdadeiro no frame em que o cabeçalho foi ativado.
    pub toggled: bool,
}

#[derive(Clone, Copy)]
pub enum Notice {
    Info,
    Warning,
    Error,
}

fn notice_tone(colors: &Palette, kind: Notice) -> (Color32, Color32) {
    match kind {
        Notice::Info => (colors.accent_soft, colors.accent_text),
        Notice::Warning => (colors.orange_soft, colors.orange_text),
        Notice::Error => (colors.red_soft, colors.red_text),
    }
}

/// Etiqueta compacta para estados e ações, menor que um aviso.
pub fn tag(ui: &mut egui::Ui, text: &str, kind: Notice) -> Response {
    let (fill, accent) = notice_tone(&palette(ui.ctx()), kind);
    tag_impl(ui, text, fill, accent, false, 0.0)
}

/// Etiqueta com cores próprias, para aparecer sobre fundos coloridos, como o
/// item selecionado de uma lista.
pub fn tag_custom(ui: &mut egui::Ui, text: &str, text_color: Color32, fill: Color32) -> Response {
    let (rect, galley, response) = tag_box(ui, text, text_color, 0.0);
    ui.painter().rect_filled(rect, 4.0, fill);
    ui.painter()
        .galley(rect.center() - galley.size() * 0.5, galley, text_color);
    response
}

/// Etiqueta de largura mínima fixa para alinhar colunas de tabelas e histórico.
pub fn aligned_tag(ui: &mut egui::Ui, text: &str, kind: Notice, min_width: f32) -> Response {
    let (fill, accent) = notice_tone(&palette(ui.ctx()), kind);
    tag_impl(ui, text, fill, accent, false, min_width)
}

/// Etiqueta neutra, para o repositório de origem de um pacote.
pub fn neutral_tag(ui: &mut egui::Ui, text: &str) -> Response {
    let colors = palette(ui.ctx());
    tag_impl(ui, text, colors.control, colors.secondary, false, 0.0)
}

/// Tamanho do texto das etiquetas: o protótipo usa a captionStrong em 9,5 px.
const TAG_TEXT_SIZE: f32 = 9.5;

/// Espaço reservado por uma etiqueta, com o texto já em caixa alta.
fn tag_box(
    ui: &mut egui::Ui,
    text: &str,
    color: Color32,
    min_width: f32,
) -> (Rect, std::sync::Arc<egui::Galley>, Response) {
    let label = text.to_uppercase();
    let font = semibold_font(TAG_TEXT_SIZE);
    let galley = ui.painter().layout_no_wrap(label, font, color);
    let size = egui::vec2((galley.size().x + 12.0).max(20.0).max(min_width), 16.0);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::hover());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, text));
    (rect, galley, response)
}

fn tag_impl(
    ui: &mut egui::Ui,
    text: &str,
    fill: Color32,
    accent: Color32,
    outlined: bool,
    min_width: f32,
) -> Response {
    let (rect, galley, response) = tag_box(ui, text, accent, min_width);
    let bg = if outlined {
        fill.lerp_to_gamma(accent, 0.1)
    } else {
        fill
    };
    ui.painter().rect_filled(rect, 4.0, bg);
    if outlined {
        ui.painter().rect_stroke(
            rect,
            4.0,
            Stroke::new(1.0, accent.gamma_multiply(0.45)),
            egui::StrokeKind::Inside,
        );
    }
    ui.painter()
        .galley(rect.center() - galley.size() * 0.5, galley, accent);
    response
}

/// Aviso em faixa colorida com ícone circular e conteúdo simples.
pub fn callout(ui: &mut egui::Ui, kind: Notice, text: &str) -> Response {
    let colors = palette(ui.ctx());
    callout_with(ui, kind, |ui| {
        ui.add(egui::Label::new(RichText::new(text).size(13.0).color(colors.text)).wrap());
    })
}

/// Aviso em faixa colorida com ícone circular alinhado ao topo e corpo livre.
pub fn callout_with(ui: &mut egui::Ui, kind: Notice, body: impl FnOnce(&mut egui::Ui)) -> Response {
    let colors = palette(ui.ctx());
    let (fill, accent) = notice_tone(&colors, kind);
    let glyph = match kind {
        Notice::Info => "i",
        Notice::Warning | Notice::Error => "!",
    };
    egui::Frame::new()
        .fill(fill)
        .stroke(Stroke::new(1.0, accent.gamma_multiply(0.18)))
        .corner_radius(12)
        .inner_margin(egui::Margin::symmetric(14, 12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                let (rect, _) = ui.allocate_exact_size(Vec2::splat(18.0), egui::Sense::hover());
                ui.painter().circle_filled(rect.center(), 9.0, accent);
                ui.painter().text(
                    rect.center(),
                    egui::Align2::CENTER_CENTER,
                    glyph,
                    bold_font(12.0),
                    if ui.visuals().dark_mode {
                        Color32::BLACK
                    } else {
                        Color32::WHITE
                    },
                );
                ui.vertical(|ui| {
                    ui.set_width(ui.available_width());
                    body(ui);
                });
            });
        })
        .response
}

/// Estado centralizado no espaço restante: bloco de ícone, título em title3 e
/// corpo secundário, para os estados vazio, de erro e de carregamento.
pub fn state_block(ui: &mut egui::Ui, icon: NavIcon, tint: Tint, title: &str, message: &str) {
    let colors = palette(ui.ctx());
    let area = ui.available_rect_before_wrap();
    let height = 56.0 + 14.0 + 20.0 + 4.0 + 54.0;
    let top = area.top() + ((area.height() - height) * 0.42).max(24.0);
    let width = area.width().min(360.0);
    let column = Rect::from_min_size(
        egui::pos2(area.center().x - width * 0.5, top),
        egui::vec2(width, height),
    );
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(column)
            .layout(egui::Layout::top_down(egui::Align::Center)),
    );
    icon_tile(&mut child, icon, tint, 56.0);
    child.add_space(14.0);
    child.add(egui::Label::new(text(TextRole::Title3, title)).selectable(false));
    child.add_space(4.0);
    child.add(
        egui::Label::new(
            RichText::new(message)
                .font(font(TextRole::Body))
                .color(colors.secondary),
        )
        .halign(egui::Align::Center)
        .wrap(),
    );
}

/// Estado vazio centralizado no espaço restante.
pub fn empty_state(ui: &mut egui::Ui, icon: NavIcon, title: &str, message: &str) {
    state_block(ui, icon, Tint::Gray, title, message);
}

/// Estado vazio com o bloco de ícone no tom pedido, como o "tudo em dia".
pub fn empty_state_tinted(
    ui: &mut egui::Ui,
    icon: NavIcon,
    tint: Tint,
    title: &str,
    message: &str,
) {
    state_block(ui, icon, tint, title, message);
}

/// Largura de uma etiqueta, para reservar espaço antes de desenhá-la.
pub fn tag_width(ui: &egui::Ui, text: &str) -> f32 {
    let galley = ui.painter().layout_no_wrap(
        text.to_uppercase(),
        semibold_font(TAG_TEXT_SIZE),
        Color32::WHITE,
    );
    (galley.size().x + 12.0).max(20.0)
}

/// Carregamento centralizado: indicador e legenda em `secondary`.
pub fn loading_state(ui: &mut egui::Ui, label: &str) {
    let colors = palette(ui.ctx());
    let area = ui.available_rect_before_wrap();
    let height = 20.0 + 10.0 + 16.0;
    let top = area.top() + ((area.height() - height) * 0.42).max(24.0);
    let column = Rect::from_min_size(
        egui::pos2(area.left(), top),
        egui::vec2(area.width(), height),
    );
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(column)
            .layout(egui::Layout::top_down(egui::Align::Center)),
    );
    child.add(egui::Spinner::new().size(20.0));
    child.add_space(10.0);
    child.add(
        egui::Label::new(
            RichText::new(label)
                .font(font(TextRole::Caption))
                .color(colors.secondary),
        )
        .selectable(false),
    );
}

/// Botão de voltar com seta e rótulo próprio.
pub fn back_button_labeled(ui: &mut egui::Ui, label: &str) -> Response {
    let colors = palette(ui.ctx());
    let font = egui::FontId::proportional(13.0);
    let galley = ui.painter().layout_no_wrap(label.into(), font, colors.blue);
    let (rect, response) = ui.allocate_exact_size(
        egui::vec2(galley.size().x + 36.0, 28.0),
        egui::Sense::click(),
    );
    let fill = hover_mix(
        ui,
        response.id,
        response.hovered(),
        Color32::TRANSPARENT,
        colors.accent_soft,
    );
    ui.painter().rect_filled(rect, 14, fill);
    draw_symbol(
        ui.painter(),
        Rect::from_center_size(
            rect.left_center() + egui::vec2(15.0, 0.0),
            Vec2::splat(13.0),
        ),
        NavIcon::Back,
        colors.blue,
    );
    ui.painter().galley(
        egui::pos2(rect.left() + 26.0, rect.center().y - galley.size().y * 0.5),
        galley,
        colors.blue,
    );
    focus_ring(ui, &response, rect, 14);
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Link discreto para páginas externas, com ícone de saída e sublinhado no hover.
pub fn link_button(ui: &mut egui::Ui, label: &str) -> Response {
    link_button_icon(ui, label, NavIcon::ExternalLink)
}

/// Link que leva a outra tela do aplicativo: chevron no lugar do ícone de
/// saída, que prometeria uma página externa.
pub fn in_app_link_button(ui: &mut egui::Ui, label: &str) -> Response {
    link_button_icon(ui, label, NavIcon::Chevron)
}

fn link_button_icon(ui: &mut egui::Ui, label: &str, kind: NavIcon) -> Response {
    let colors = palette(ui.ctx());
    let font = egui::FontId::proportional(13.0);
    let galley = ui.painter().layout_no_wrap(label.into(), font, colors.blue);
    let icon = 12.0;
    let (rect, response) = ui.allocate_exact_size(
        egui::vec2(galley.size().x + icon + 7.0, 20.0),
        egui::Sense::click(),
    );
    let t =
        ui.ctx()
            .animate_bool_with_time(response.id.with("underline"), response.hovered(), 0.12);
    let text_rect = Rect::from_min_size(
        egui::pos2(rect.left(), rect.center().y - galley.size().y * 0.5),
        galley.size(),
    );
    ui.painter().galley(text_rect.min, galley, colors.blue);
    if t > 0.0 {
        ui.painter().line_segment(
            [
                egui::pos2(text_rect.left(), text_rect.bottom() + 1.0),
                egui::pos2(text_rect.right(), text_rect.bottom() + 1.0),
            ],
            Stroke::new(1.0, colors.blue.gamma_multiply(t)),
        );
    }
    draw_symbol(
        ui.painter(),
        Rect::from_center_size(
            egui::pos2(text_rect.right() + 3.0 + icon * 0.5, rect.center().y),
            Vec2::splat(icon),
        ),
        kind,
        colors.blue,
    );
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Link, true, label));
    focus_ring(ui, &response, rect, 10);
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Retângulo arredondado preenchido com uma cor por posição.
/// Um polígono sólido por baixo fornece a borda suavizada.
pub fn gradient_rect(
    painter: &egui::Painter,
    rect: Rect,
    radius: f32,
    color_at: impl Fn(f32, f32) -> Color32,
) {
    let radius = radius.min(rect.width() * 0.5).min(rect.height() * 0.5);
    let points = rounded_points(rect.shrink(0.5), (radius - 0.5).max(0.0));
    painter.rect_filled(rect, radius, color_at(0.5, 0.5));
    let mut mesh = egui::Mesh::default();
    let color = |p: egui::Pos2| {
        color_at(
            (p.x - rect.left()) / rect.width(),
            (p.y - rect.top()) / rect.height(),
        )
    };
    mesh.colored_vertex(rect.center(), color(rect.center()));
    for &point in &points {
        mesh.colored_vertex(point, color(point));
    }
    let count = points.len() as u32;
    for index in 0..count {
        mesh.add_triangle(0, 1 + index, 1 + (index + 1) % count);
    }
    painter.add(mesh);
}

fn rounded_points(rect: Rect, radius: f32) -> Vec<egui::Pos2> {
    use std::f32::consts::{FRAC_PI_2, PI};
    let corners = [
        (
            egui::pos2(rect.right() - radius, rect.top() + radius),
            -FRAC_PI_2,
        ),
        (
            egui::pos2(rect.right() - radius, rect.bottom() - radius),
            0.0,
        ),
        (
            egui::pos2(rect.left() + radius, rect.bottom() - radius),
            FRAC_PI_2,
        ),
        (egui::pos2(rect.left() + radius, rect.top() + radius), PI),
    ];
    let mut points = Vec::with_capacity(corners.len() * 9);
    for (center, start) in corners {
        for step in 0..=8 {
            let angle = start + step as f32 / 8.0 * FRAC_PI_2;
            points.push(center + radius * egui::vec2(angle.cos(), angle.sin()));
        }
    }
    points
}

/// Cor estável derivada do nome, para ícones genéricos com identidade própria.
pub fn identity_color(name: &str) -> Color32 {
    const HUES: [(u8, u8, u8); 8] = [
        (70, 120, 240),
        (130, 92, 230),
        (226, 84, 128),
        (235, 128, 52),
        (32, 160, 130),
        (40, 150, 210),
        (205, 78, 72),
        (98, 140, 60),
    ];
    let hash = name.bytes().fold(0x811c_9dc5_u32, |hash, byte| {
        (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193)
    });
    let (r, g, b) = HUES[hash as usize % HUES.len()];
    Color32::from_rgb(r, g, b)
}

/// Glifos de linha desenhados no quadrado unitário.
/// Os ícones novos entram com as telas de Manutenção e Notícias.
#[derive(Clone, Copy)]
pub enum NavIcon {
    Discover,
    Installed,
    Updates,
    Categories,
    Search,
    Back,
    Filters,
    Sliders,
    Check,
    Warning,
    Gear,
    Maintenance,
    Queue,
    ExternalLink,
    News,
    Trash,
    Package,
    Archive,
    Document,
    Clock,
    Terminal,
    Copy,
    Close,
    Plus,
    Minus,
    ArrowUp,
    Chevron,
    /// Chevron apontando para baixo, das linhas com menu próprio.
    ChevronDown,
    More,
}

pub fn line_icon(ui: &mut egui::Ui, kind: NavIcon, size: f32) -> Response {
    let clickable = matches!(kind, NavIcon::Back | NavIcon::Filters);
    let sense = if clickable {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(size), sense);
    if clickable && response.hovered() {
        let fill = if response.is_pointer_button_down_on() {
            palette(ui.ctx()).nav_selected
        } else {
            palette(ui.ctx()).nav_hover
        };
        ui.painter().circle_filled(rect.center(), size * 0.5, fill);
    }
    draw_symbol(ui.painter(), rect, kind, ui.visuals().text_color());
    if clickable {
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        response
    }
}

/// Desenha um glifo do protótipo: viewBox 16x16, traço 1.5, pontas e junções
/// redondas, como no componente `Icon` do `proto.jsx`.
struct Glyph<'a> {
    painter: &'a egui::Painter,
    rect: Rect,
    stroke: Stroke,
}

impl<'a> Glyph<'a> {
    fn new(painter: &'a egui::Painter, rect: Rect, color: Color32) -> Self {
        let scale = rect.width().min(rect.height()) / 16.0;
        Self {
            painter,
            rect,
            stroke: Stroke::new((1.5 * scale).max(0.75), color),
        }
    }

    fn scale(&self) -> f32 {
        self.rect.width().min(self.rect.height()) / 16.0
    }

    fn pos(&self, x: f32, y: f32) -> egui::Pos2 {
        self.rect.min + egui::vec2(x / 16.0 * self.rect.width(), y / 16.0 * self.rect.height())
    }

    /// Ponta arredondada, equivalente ao `stroke-linecap: round` do SVG.
    fn cap(&self, point: egui::Pos2) {
        self.painter
            .circle_filled(point, self.stroke.width * 0.5, self.stroke.color);
    }

    /// Polilinha aberta, com pontas e junções redondas.
    fn path(&self, points: &[(f32, f32)]) {
        let points: Vec<egui::Pos2> = points.iter().map(|&(x, y)| self.pos(x, y)).collect();
        self.painter
            .add(egui::Shape::line(points.clone(), self.stroke));
        for point in points {
            self.cap(point);
        }
    }

    /// Polígono fechado, com junções redondas.
    fn closed(&self, points: &[(f32, f32)]) {
        let points: Vec<egui::Pos2> = points.iter().map(|&(x, y)| self.pos(x, y)).collect();
        self.painter
            .add(egui::Shape::closed_line(points.clone(), self.stroke));
        for point in points {
            self.cap(point);
        }
    }

    /// Curva já amostrada: só as extremidades ganham a ponta redonda.
    fn curve(&self, points: &[(f32, f32)]) {
        let points: Vec<egui::Pos2> = points.iter().map(|&(x, y)| self.pos(x, y)).collect();
        if let (Some(&first), Some(&last)) = (points.first(), points.last()) {
            self.cap(first);
            self.cap(last);
        }
        self.painter.add(egui::Shape::line(points, self.stroke));
    }

    /// Curva fechada e densa, para cantos arredondados sem pontas.
    fn closed_curve(&self, points: &[(f32, f32)]) {
        let points: Vec<egui::Pos2> = points.iter().map(|&(x, y)| self.pos(x, y)).collect();
        self.painter
            .add(egui::Shape::closed_line(points, self.stroke));
    }

    fn arc(&self, center: (f32, f32), radius: f32, from: f32, to: f32) {
        self.curve(&arc_points(center, radius, from, to, 24));
    }

    fn circle(&self, center: (f32, f32), radius: f32) {
        self.painter.circle_stroke(
            self.pos(center.0, center.1),
            radius * self.scale(),
            self.stroke,
        );
    }

    fn dot(&self, center: (f32, f32), radius: f32) {
        self.painter.circle_filled(
            self.pos(center.0, center.1),
            radius * self.scale(),
            self.stroke.color,
        );
    }

    fn rounded(&self, x: f32, y: f32, w: f32, h: f32, radius: f32) {
        self.closed_curve(&rounded_path(x, y, w, h, radius));
    }
}

fn arc_points(
    center: (f32, f32),
    radius: f32,
    from: f32,
    to: f32,
    steps: usize,
) -> Vec<(f32, f32)> {
    (0..=steps)
        .map(|step| {
            let angle = from + (to - from) * step as f32 / steps as f32;
            (
                center.0 + radius * angle.cos(),
                center.1 + radius * angle.sin(),
            )
        })
        .collect()
}

fn cubic_points(
    from: (f32, f32),
    c1: (f32, f32),
    c2: (f32, f32),
    to: (f32, f32),
    steps: usize,
) -> Vec<(f32, f32)> {
    (1..=steps)
        .map(|step| {
            let t = step as f32 / steps as f32;
            let u = 1.0 - t;
            (
                u * u * u * from.0
                    + 3.0 * u * u * t * c1.0
                    + 3.0 * u * t * t * c2.0
                    + t * t * t * to.0,
                u * u * u * from.1
                    + 3.0 * u * u * t * c1.1
                    + 3.0 * u * t * t * c2.1
                    + t * t * t * to.1,
            )
        })
        .collect()
}

fn rounded_path(x: f32, y: f32, w: f32, h: f32, radius: f32) -> Vec<(f32, f32)> {
    let r = radius.min(w * 0.5).min(h * 0.5);
    if r <= 0.0 {
        return vec![(x, y), (x + w, y), (x + w, y + h), (x, y + h)];
    }
    let mut points = Vec::new();
    points.extend(arc_points((x + w - r, y + r), r, -FRAC_PI_2, 0.0, 5));
    points.extend(arc_points((x + w - r, y + h - r), r, 0.0, FRAC_PI_2, 5));
    points.extend(arc_points((x + r, y + h - r), r, FRAC_PI_2, PI, 5));
    points.extend(arc_points((x + r, y + r), r, PI, PI + FRAC_PI_2, 5));
    points
}

fn draw_symbol(p: &egui::Painter, rect: Rect, kind: NavIcon, color: Color32) {
    let g = Glyph::new(p, rect, color);
    match kind {
        NavIcon::Discover => g.closed(&[
            (8.0, 1.8),
            (9.8, 5.7),
            (14.0, 6.2),
            (10.9, 9.1),
            (11.7, 13.3),
            (8.0, 11.2),
            (4.3, 13.3),
            (5.1, 9.1),
            (2.0, 6.2),
            (6.2, 5.7),
        ]),
        NavIcon::Categories => {
            for (x, y) in [(2.0, 2.0), (9.0, 2.0), (2.0, 9.0), (9.0, 9.0)] {
                g.rounded(x, y, 5.0, 5.0, 1.4);
            }
        }
        NavIcon::Installed => {
            g.path(&[(8.0, 2.0), (8.0, 9.5)]);
            g.path(&[(5.0, 6.8), (8.0, 9.8), (11.0, 6.8)]);
            let mut tray = vec![(2.5, 10.5), (2.5, 12.5)];
            tray.extend(arc_points((4.0, 12.5), 1.5, PI, FRAC_PI_2, 5));
            tray.extend([(4.0, 14.0), (12.0, 14.0)]);
            tray.extend(arc_points((12.0, 12.5), 1.5, FRAC_PI_2, 0.0, 5));
            tray.extend([(13.5, 12.5), (13.5, 10.5)]);
            g.curve(&tray);
        }
        NavIcon::Updates => {
            g.arc((8.0, 8.05), 5.2, 0.0, TAU - 0.8);
            g.path(&[(11.9, 1.8), (11.9, 4.6), (9.1, 4.6)]);
        }
        NavIcon::News => {
            g.rounded(2.0, 2.8, 12.0, 10.4, 2.0);
            g.path(&[(4.8, 6.0), (11.2, 6.0)]);
            g.path(&[(4.8, 8.4), (11.2, 8.4)]);
            g.path(&[(4.8, 10.8), (8.6, 10.8)]);
        }
        NavIcon::Maintenance => {
            let mut shield = vec![(8.0, 1.8), (13.0, 3.8), (13.0, 7.8)];
            shield.extend(cubic_points(
                (13.0, 7.8),
                (13.0, 10.9),
                (10.8, 13.1),
                (8.0, 14.2),
                8,
            ));
            shield.extend(cubic_points(
                (8.0, 14.2),
                (5.2, 13.1),
                (3.0, 10.9),
                (3.0, 7.8),
                8,
            ));
            shield.push((8.0, 1.8));
            g.curve(&shield);
            g.path(&[(5.8, 8.0), (7.4, 9.6), (10.4, 6.4)]);
        }
        NavIcon::Search => {
            g.circle((7.0, 7.0), 4.5);
            g.path(&[(10.4, 10.4), (13.8, 13.8)]);
        }
        NavIcon::Filters => {
            for (y, knob) in [(5.0, 10.0), (11.0, 6.0)] {
                g.path(&[(2.5, y), (knob - 1.6, y)]);
                g.circle((knob, y), 1.6);
                g.path(&[(knob + 1.6, y), (13.5, y)]);
            }
        }
        NavIcon::Back => g.path(&[(10.0, 3.0), (5.0, 8.0), (10.0, 13.0)]),
        NavIcon::Chevron => g.path(&[(6.0, 3.0), (11.0, 8.0), (6.0, 13.0)]),
        NavIcon::ChevronDown => g.path(&[(3.5, 6.0), (8.0, 10.5), (12.5, 6.0)]),
        NavIcon::Gear => {
            g.circle((8.0, 8.0), 2.2);
            for spoke in [
                [(8.0, 1.8), (8.0, 3.4)],
                [(8.0, 12.6), (8.0, 14.2)],
                [(1.8, 8.0), (3.4, 8.0)],
                [(12.6, 8.0), (14.2, 8.0)],
                [(3.6, 3.6), (4.7, 4.7)],
                [(11.3, 11.3), (12.4, 12.4)],
                [(3.6, 12.4), (4.7, 11.3)],
                [(11.3, 4.7), (12.4, 3.6)],
            ] {
                g.path(&spoke);
            }
        }
        NavIcon::Check => g.path(&[(3.5, 8.4), (6.5, 11.4), (12.5, 4.8)]),
        NavIcon::Queue => {
            g.path(&[(2.5, 4.0), (13.5, 4.0)]);
            g.path(&[(2.5, 8.0), (13.5, 8.0)]);
            g.path(&[(2.5, 12.0), (8.5, 12.0)]);
        }
        NavIcon::ExternalLink => {
            g.path(&[(9.0, 2.5), (13.5, 2.5), (13.5, 7.0)]);
            g.path(&[(13.5, 2.5), (7.5, 8.5)]);
            let mut box_path = vec![(11.5, 9.5), (11.5, 12.5)];
            box_path.extend(arc_points((10.0, 12.5), 1.5, 0.0, FRAC_PI_2, 5));
            box_path.push((4.0, 14.0));
            box_path.extend(arc_points((4.0, 12.5), 1.5, FRAC_PI_2, PI, 5));
            box_path.push((2.5, 6.5));
            box_path.extend(arc_points((4.0, 6.5), 1.5, PI, PI + FRAC_PI_2, 5));
            box_path.push((7.0, 5.0));
            g.curve(&box_path);
        }
        NavIcon::Trash => {
            g.path(&[(2.8, 4.2), (13.2, 4.2)]);
            g.path(&[(6.2, 4.2), (6.2, 2.8), (9.8, 2.8), (9.8, 4.2)]);
            let mut bin = vec![(4.2, 4.2), (4.8, 13.2)];
            bin.extend(arc_points((5.8, 13.2), 1.0, PI, FRAC_PI_2, 5));
            bin.extend([(5.8, 14.1), (10.2, 14.1)]);
            bin.extend(arc_points((10.2, 13.2), 1.0, FRAC_PI_2, 0.0, 5));
            bin.extend([(11.2, 13.2), (11.8, 4.2)]);
            g.curve(&bin);
        }
        NavIcon::Package => {
            g.closed(&[
                (8.0, 1.8),
                (13.5, 4.8),
                (13.5, 11.2),
                (8.0, 14.2),
                (2.5, 11.2),
                (2.5, 4.8),
            ]);
            g.path(&[(2.5, 4.8), (8.0, 7.8), (13.5, 4.8)]);
            g.path(&[(8.0, 7.8), (8.0, 14.2)]);
        }
        NavIcon::Archive => {
            g.rounded(2.0, 3.0, 12.0, 3.4, 1.0);
            let mut body = vec![(3.0, 6.4), (3.0, 12.4)];
            body.extend(arc_points((4.5, 12.4), 1.5, PI, FRAC_PI_2, 5));
            body.extend([(4.5, 13.9), (11.5, 13.9)]);
            body.extend(arc_points((11.5, 12.4), 1.5, FRAC_PI_2, 0.0, 5));
            body.extend([(13.0, 12.4), (13.0, 6.4)]);
            g.curve(&body);
            g.path(&[(6.5, 9.0), (9.5, 9.0)]);
        }
        NavIcon::Document => {
            let mut page = vec![(4.0, 1.8), (9.0, 1.8), (12.5, 5.3), (12.5, 13.3)];
            page.extend(arc_points((11.5, 13.3), 1.0, 0.0, FRAC_PI_2, 5));
            page.extend([(11.5, 14.3), (4.0, 14.3)]);
            page.extend(arc_points((4.0, 13.3), 1.0, FRAC_PI_2, PI, 5));
            page.extend([(3.0, 2.8)]);
            page.extend(arc_points((4.0, 2.8), 1.0, PI, PI + FRAC_PI_2, 5));
            g.curve(&page);
            g.path(&[(9.0, 1.8), (9.0, 5.3), (12.5, 5.3)]);
            g.path(&[(5.5, 9.0), (10.5, 9.0)]);
            g.path(&[(5.5, 11.4), (9.0, 11.4)]);
        }
        NavIcon::Clock => {
            g.circle((8.0, 8.0), 6.0);
            g.path(&[(8.0, 4.6), (8.0, 8.0), (10.3, 9.5)]);
        }
        NavIcon::Copy => {
            g.rounded(5.5, 5.5, 8.0, 8.0, 1.8);
            let mut back = vec![(10.5, 3.2), (10.5, 3.0)];
            back.extend(arc_points((9.0, 3.0), 1.5, 0.0, -FRAC_PI_2, 5));
            back.push((4.0, 1.5));
            back.extend(arc_points((4.0, 3.0), 1.5, -FRAC_PI_2, -PI, 5));
            back.extend([(2.5, 3.0), (2.5, 8.0)]);
            back.extend(arc_points((4.0, 8.0), 1.5, PI, FRAC_PI_2, 5));
            back.push((4.3, 9.5));
            g.curve(&back);
        }
        NavIcon::Close => {
            g.path(&[(4.0, 4.0), (12.0, 12.0)]);
            g.path(&[(12.0, 4.0), (4.0, 12.0)]);
        }
        NavIcon::Plus => {
            g.path(&[(8.0, 3.0), (8.0, 13.0)]);
            g.path(&[(3.0, 8.0), (13.0, 8.0)]);
        }
        NavIcon::Minus => g.path(&[(3.0, 8.0), (13.0, 8.0)]),
        NavIcon::More => {
            for x in [3.5, 8.0, 12.5] {
                g.dot((x, 8.0), 1.3);
            }
        }
        NavIcon::Warning => {
            g.closed(&[(8.0, 2.2), (14.2, 13.2), (1.8, 13.2)]);
            g.path(&[(8.0, 6.5), (8.0, 9.5)]);
            g.dot((8.0, 11.4), 0.4);
        }
        NavIcon::Terminal => {
            g.rounded(1.8, 2.8, 12.4, 10.4, 2.0);
            g.path(&[(4.6, 6.4), (6.8, 8.0), (4.6, 9.6)]);
            g.path(&[(8.6, 10.2), (11.4, 10.2)]);
        }
        NavIcon::Sliders => {
            // Duas trilhas com um botão vazado em cada, como no protótipo.
            g.path(&[(2.5, 5.0), (8.4, 5.0)]);
            g.path(&[(11.6, 5.0), (13.5, 5.0)]);
            g.circle((10.0, 5.0), 1.6);
            g.path(&[(2.5, 11.0), (4.4, 11.0)]);
            g.path(&[(7.6, 11.0), (13.5, 11.0)]);
            g.circle((6.0, 11.0), 1.6);
        }
        NavIcon::ArrowUp => {
            g.path(&[(8.0, 13.5), (8.0, 2.5)]);
            g.path(&[(5.5, 5.0), (8.0, 2.5), (10.5, 5.0)]);
        }
    }
}

/// Desenha um glifo do conjunto de ícones na cor pedida, sem criar widget.
pub fn symbol(painter: &egui::Painter, rect: Rect, kind: NavIcon, color: Color32) {
    draw_symbol(painter, rect, kind, color);
}

/// Chevron de 16 px que gira de 0 (apontando à direita) a 1 (para baixo).
pub fn chevron(
    painter: &egui::Painter,
    center: egui::Pos2,
    size: f32,
    openness: f32,
    color: Color32,
) {
    let angle = openness.clamp(0.0, 1.0) * std::f32::consts::FRAC_PI_2;
    let (sin, cos) = angle.sin_cos();
    let points: Vec<egui::Pos2> = [(-0.24, -0.42), (0.24, 0.0), (-0.24, 0.42)]
        .iter()
        .map(|&(x, y)| {
            let offset = egui::vec2(x * size, y * size);
            center
                + egui::vec2(
                    offset.x * cos - offset.y * sin,
                    offset.x * sin + offset.y * cos,
                )
        })
        .collect();
    painter.add(egui::Shape::line(
        points,
        Stroke::new((size / 7.0).clamp(1.3, 2.0), color),
    ));
}

fn pacman_shapes(rect: Rect, color: Color32, background: Color32) -> [egui::Shape; 2] {
    let radius = rect.width() * 0.5;
    let half_mouth = std::f32::consts::PI * 0.22;
    // Native circle and convex-path tessellation supply a one-pixel alpha fringe.
    let mouth_height = radius * half_mouth.tan();
    [
        egui::Shape::circle_filled(rect.center(), radius, color),
        egui::Shape::convex_polygon(
            vec![
                rect.center(),
                egui::pos2(rect.right(), rect.center().y - mouth_height),
                egui::pos2(rect.right(), rect.center().y + mouth_height),
            ],
            background,
            Stroke::NONE,
        ),
    ]
}

pub fn pacman_logo(ui: &mut egui::Ui, size: f32) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::hover());
    let color = palette(ui.ctx()).text;
    ui.painter()
        .extend(pacman_shapes(rect, color, palette(ui.ctx()).sidebar));
    response
}

pub fn app_icon_static(ui: &mut egui::Ui, package: &Package, size: f32) -> Response {
    render_app_icon(ui, package, size, false)
}

fn icon_feedback(ui: &egui::Ui, response: Response, clickable: bool) -> Response {
    if clickable {
        if response.hovered() {
            ui.painter().rect_stroke(
                response.rect,
                response.rect.width() * 0.2,
                Stroke::new(1.5, palette(ui.ctx()).blue.gamma_multiply(0.45)),
                egui::StrokeKind::Inside,
            );
        }
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        response
    }
}

fn render_app_icon(ui: &mut egui::Ui, package: &Package, size: f32, clickable: bool) -> Response {
    let sense = if clickable {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let dimensions = Vec2::splat(size);
    if let Some(path) = &package.icon_path {
        let image = egui::Image::new(format!("file://{path}"))
            .fit_to_exact_size(dimensions)
            .sense(sense);
        if image.load_for_size(ui.ctx(), dimensions).is_ok() {
            let response = ui.add(image);
            return icon_feedback(ui, response, clickable);
        }
    }
    let (rect, response) = ui.allocate_exact_size(dimensions, sense);
    monogram(ui.painter(), rect, package);
    icon_feedback(ui, response, clickable)
}

/// Ícone genérico: inicial do nome sobre um gradiente com a cor do pacote.
pub fn monogram(painter: &egui::Painter, rect: Rect, package: &Package) {
    let size = rect.width();
    let base = identity_color(&package.name);
    let top = base.lerp_to_gamma(Color32::WHITE, 0.22);
    let bottom = base.lerp_to_gamma(Color32::BLACK, 0.12);
    let shape = rect.shrink(size * 0.04);
    gradient_rect(painter, shape, size * 0.22, |x, y| {
        top.lerp_to_gamma(bottom, (y * 0.8 + x * 0.2).clamp(0.0, 1.0))
    });
    let letter: String = package
        .display_name
        .chars()
        .find(|c| c.is_alphanumeric())
        .unwrap_or('?')
        .to_uppercase()
        .collect();
    painter.text(
        shape.center() + egui::vec2(0.0, size * 0.01),
        egui::Align2::CENTER_CENTER,
        letter,
        bold_font(size * 0.44),
        Color32::WHITE,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bold_titles_fall_back_to_fonts_with_math_symbols() {
        let ctx = egui::Context::default();
        install(&ctx);
        let mut output = ctx.run_ui(egui::RawInput::default(), |_| {});
        output.textures_delta.clear();
        // Real Arch news titles use "≥", which Noto Sans Bold does not draw.
        let symbols = "≥ ≤";
        assert!(ctx.fonts_mut(|fonts| fonts.has_glyphs(&bold_font(14.0), symbols)));
        assert!(ctx.fonts_mut(|fonts| fonts.has_glyphs(&semibold_font(13.0), symbols)));
        assert!(
            ctx.fonts_mut(|fonts| fonts.has_glyphs(&egui::FontId::proportional(13.0), symbols))
        );
    }

    fn hover_cursor(enabled: bool) -> egui::CursorIcon {
        let ctx = egui::Context::default();
        install(&ctx);
        let mut target = egui::Pos2::ZERO;
        let mut initial = ctx.run_ui(egui::RawInput::default(), |ui| {
            let response = pill(ui, "Instalar", enabled, false);
            target = response.rect.center();
        });
        initial.textures_delta.clear();
        let input = egui::RawInput {
            events: vec![egui::Event::PointerMoved(target)],
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| {
            let response = pill(ui, "Instalar", enabled, false);
            assert!(!response.clicked());
        });
        output.textures_delta.clear();
        output.platform_output.cursor_icon
    }

    fn luminance(color: Color32) -> f32 {
        let channels = [color.r(), color.g(), color.b()].map(|channel| {
            let value = f32::from(channel) / 255.0;
            if value <= 0.04045 {
                value / 12.92
            } else {
                ((value + 0.055) / 1.055).powf(2.4)
            }
        });
        channels[0] * 0.2126 + channels[1] * 0.7152 + channels[2] * 0.0722
    }

    #[test]
    fn both_palettes_keep_text_readable_on_content_and_navigation() {
        for theme in [egui::Theme::Light, egui::Theme::Dark] {
            let colors = theme_palette(theme);
            for background in [
                colors.background,
                colors.sidebar,
                colors.search,
                colors.nav_selected,
                colors.nav_hover,
                colors.row_hover,
                colors.card,
                colors.control,
                colors.accent_soft,
                colors.warning_soft,
                colors.error_soft,
            ] {
                let foreground = luminance(colors.text);
                let background = luminance(background);
                assert!(
                    (foreground.max(background) + 0.05) / (foreground.min(background) + 0.05)
                        >= 7.0
                );
            }
        }
    }

    #[test]
    fn logo_keeps_its_open_mouth_and_antialiased_edges_at_both_pixel_scales() {
        let ctx = egui::Context::default();
        let mut initial = ctx.run_ui(egui::RawInput::default(), |_| {});
        initial.textures_delta.clear();
        let rect = Rect::from_min_size(egui::Pos2::ZERO, Vec2::splat(28.0));
        for theme in [egui::Theme::Light, egui::Theme::Dark] {
            let colors = theme_palette(theme);
            let gray = Color32::from_gray(if theme == egui::Theme::Dark { 205 } else { 128 });
            let contrast = (luminance(gray).max(luminance(colors.sidebar)) + 0.05)
                / (luminance(gray).min(luminance(colors.sidebar)) + 0.05);
            assert!(contrast > 3.0);
            for scale in [1.0, 2.0] {
                let shapes = pacman_shapes(rect, gray, colors.sidebar);
                let egui::Shape::Circle(circle) = &shapes[0] else {
                    panic!("logo body must be a circle")
                };
                assert_eq!(circle.fill, gray);
                let egui::Shape::Path(mouth) = &shapes[1] else {
                    panic!("mouth must be a convex path")
                };
                assert_eq!(mouth.fill, colors.sidebar);
                assert_eq!(mouth.points[0], rect.center());
                assert!(mouth.points[1].y < rect.center().y);
                assert!(mouth.points[2].y > rect.center().y);
                assert_eq!(mouth.points[1].x, rect.right());
                let primitives = ctx.tessellate(
                    shapes
                        .into_iter()
                        .map(|shape| egui::epaint::ClippedShape {
                            clip_rect: rect.expand(2.0),
                            shape,
                        })
                        .collect(),
                    scale,
                );
                let vertices: Vec<_> = primitives
                    .iter()
                    .flat_map(|primitive| {
                        let egui::epaint::Primitive::Mesh(mesh) = &primitive.primitive else {
                            panic!("expected mesh")
                        };
                        assert!(mesh.is_valid());
                        &mesh.vertices
                    })
                    .collect();
                assert!(
                    vertices.iter().any(|vertex| vertex.color.a() == 0),
                    "alpha fringe missing at scale {scale}"
                );
                assert!(
                    vertices.iter().any(|vertex| vertex.color == gray),
                    "opaque logo fill missing"
                );
            }
        }
    }

    #[test]
    fn preferences_accept_saved_values_and_recover_from_invalid_input() {
        assert_eq!(parse_preference("dark\n"), egui::ThemePreference::Dark);
        assert_eq!(parse_preference("light"), egui::ThemePreference::Light);
        assert_eq!(parse_preference("system"), egui::ThemePreference::System);
        assert_eq!(parse_preference("invalid"), egui::ThemePreference::System);
    }

    #[test]
    fn logo_is_static_and_filter_control_offers_pointer_in_both_themes() {
        for theme in [egui::ThemePreference::Light, egui::ThemePreference::Dark] {
            for filter in [false, true] {
                let ctx = egui::Context::default();
                install(&ctx);
                set_theme(&ctx, theme, false).unwrap();
                let mut target = egui::Pos2::ZERO;
                let draw = |ui: &mut egui::Ui| {
                    if filter {
                        line_icon(ui, NavIcon::Filters, 24.0)
                    } else {
                        pacman_logo(ui, 32.0)
                    }
                };
                let mut initial = ctx.run_ui(egui::RawInput::default(), |ui| {
                    target = draw(ui).rect.center()
                });
                initial.textures_delta.clear();
                let mut output = ctx.run_ui(
                    egui::RawInput {
                        events: vec![egui::Event::PointerMoved(target)],
                        ..Default::default()
                    },
                    |ui| {
                        let response = draw(ui);
                        assert_eq!(response.sense.senses_click(), filter);
                    },
                );
                output.textures_delta.clear();
                assert_eq!(
                    output.platform_output.cursor_icon == egui::CursorIcon::PointingHand,
                    filter
                );
            }
        }
    }

    fn click_at(ctx: &egui::Context, pos: egui::Pos2, mut draw: impl FnMut(&mut egui::Ui)) {
        for pressed in [true, false] {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    events: vec![
                        egui::Event::PointerMoved(pos),
                        egui::Event::PointerButton {
                            pos,
                            button: egui::PointerButton::Primary,
                            pressed,
                            modifiers: egui::Modifiers::NONE,
                        },
                    ],
                    ..Default::default()
                },
                &mut draw,
            );
            output.textures_delta.clear();
        }
    }

    #[test]
    fn toggle_flips_and_reports_change() {
        let ctx = egui::Context::default();
        install(&ctx);
        let mut on = false;
        let mut target = egui::Pos2::ZERO;
        let mut initial = ctx.run_ui(egui::RawInput::default(), |ui| {
            target = toggle(ui, &mut on, "AUR").rect.right_center() - egui::vec2(8.0, 0.0);
        });
        initial.textures_delta.clear();
        let mut changed = false;
        click_at(&ctx, target, |ui| {
            changed |= toggle(ui, &mut on, "AUR").changed()
        });
        assert!(on && changed);
    }

    #[test]
    fn menu_items_click_and_report_selection() {
        let ctx = egui::Context::default();
        install(&ctx);
        let mut target = egui::Pos2::ZERO;
        let mut initial = ctx.run_ui(egui::RawInput::default(), |ui| {
            target = menu_item(ui, "Escuro", true).rect.center();
        });
        initial.textures_delta.clear();
        let mut clicked = false;
        click_at(&ctx, target, |ui| {
            clicked |= menu_item(ui, "Escuro", true).clicked()
        });
        assert!(clicked);
    }

    #[test]
    fn tokens_match_the_prototype_palettes() {
        let light = theme_palette(egui::Theme::Light);
        assert_eq!(light.background, Color32::from_rgb(0xFF, 0xFF, 0xFF));
        assert_eq!(light.sidebar, Color32::from_rgb(0xF4, 0xF4, 0xF6));
        assert_eq!(light.sidebar_stroke, Color32::from_rgb(0xE4, 0xE4, 0xE8));
        assert_eq!(light.group, Color32::from_rgb(0xF5, 0xF5, 0xF7));
        assert_eq!(light.separator, Color32::from_rgb(0xE3, 0xE3, 0xE7));
        assert_eq!(light.text, Color32::from_rgb(0x1D, 0x1D, 0x1F));
        assert_eq!(light.accent, Color32::from_rgb(0x00, 0x71, 0xE3));
        assert_eq!(light.accent_text, Color32::from_rgb(0x00, 0x66, 0xCC));
        assert_eq!(light.field, Color32::from_rgb(0xE9, 0xE9, 0xEC));
        assert_eq!(light.selection, Color32::from_rgb(0xE3, 0xE3, 0xE8));
        let dark = theme_palette(egui::Theme::Dark);
        assert_eq!(dark.background, Color32::from_rgb(0x1C, 0x1C, 0x1E));
        assert_eq!(dark.sidebar, Color32::from_rgb(0x25, 0x25, 0x27));
        assert_eq!(dark.group, Color32::from_rgb(0x2A, 0x2A, 0x2D));
        assert_eq!(dark.text, Color32::from_rgb(0xF5, 0xF5, 0xF7));
        assert_eq!(dark.accent, Color32::from_rgb(0x0A, 0x84, 0xFF));
        assert_eq!(dark.sheet, Color32::from_rgb(0x2A, 0x2A, 0x2D));
    }

    #[test]
    fn text_weight_follows_the_prototype_coverage_transfer() {
        let ctx = egui::Context::default();
        install(&ctx);
        for theme in [egui::Theme::Light, egui::Theme::Dark] {
            let options = ctx.style_of(theme).visuals.text_options;
            assert!(
                !options.font_hinting,
                "o protótipo rasteriza com métricas fracionárias"
            );
        }
        assert_eq!(
            ctx.style_of(egui::Theme::Light)
                .visuals
                .text_options
                .color_transfer_function,
            egui::epaint::FontColorTransferFunction::Gamma(TEXT_GAMMA_LIGHT)
        );
        assert_eq!(
            ctx.style_of(egui::Theme::Dark)
                .visuals
                .text_options
                .color_transfer_function,
            egui::epaint::FontColorTransferFunction::Gamma(TEXT_GAMMA_DARK)
        );
    }

    #[test]
    fn fonts_follow_the_type_ramp() {
        assert_eq!(font(TextRole::LargeTitle).size, 26.0);
        assert_eq!(font(TextRole::Title2).size, 19.0);
        assert_eq!(font(TextRole::Title3).size, 15.0);
        assert_eq!(font(TextRole::Headline).size, 13.0);
        assert_eq!(font(TextRole::CaptionStrong).size, 10.5);
        assert_eq!(font(TextRole::Mono).size, 11.5);
        assert_eq!(font(TextRole::LargeTitle).family, bold_font(26.0).family);
        assert_eq!(font(TextRole::Headline).family, semibold_font(13.0).family);
        assert_eq!(font(TextRole::Body).family, egui::FontFamily::Proportional);
    }

    #[test]
    fn capsule_buttons_use_the_prototype_heights() {
        let ctx = egui::Context::default();
        install(&ctx);
        let mut large = Rect::NOTHING;
        let mut small = Rect::NOTHING;
        let mut bordered = Rect::NOTHING;
        let mut plain = Rect::NOTHING;
        let mut chip_rect = Rect::NOTHING;
        let mut initial = ctx.run_ui(egui::RawInput::default(), |ui| {
            large = Button::new("Atualizar tudo")
                .kind(ButtonKind::Primary)
                .min_width(160.0)
                .show(ui)
                .rect;
            small = Button::new("Atualizar").small().show(ui).rect;
            bordered = bordered_icon_button(ui, NavIcon::Updates, "Recarregar").rect;
            plain = icon_button(ui, NavIcon::Close, "Fechar").rect;
            chip_rect = chip(ui, "Categorias", false).rect;
        });
        initial.textures_delta.clear();
        assert_eq!(large.height(), 28.0);
        assert_eq!(large.width(), 160.0);
        assert_eq!(small.height(), 24.0);
        assert_eq!(bordered.size(), Vec2::splat(28.0));
        assert_eq!(plain.size(), Vec2::splat(28.0));
        assert_eq!(chip_rect.height(), 28.0);
    }

    #[test]
    fn identity_colors_are_stable_and_varied() {
        assert_eq!(identity_color("gimp"), identity_color("gimp"));
        let names = ["gimp", "vlc", "blender", "inkscape", "krita", "obs-studio"];
        let distinct: std::collections::HashSet<_> =
            names.iter().map(|name| identity_color(name)).collect();
        assert!(distinct.len() >= 3);
    }

    #[test]
    fn enabled_actions_offer_pointer_cursor() {
        assert_eq!(hover_cursor(true), egui::CursorIcon::PointingHand);
    }

    #[test]
    fn disabled_action_does_not_offer_pointer_cursor() {
        assert_ne!(hover_cursor(false), egui::CursorIcon::PointingHand);
    }

    fn click_first(ctx: &egui::Context, mut draw: impl FnMut(&mut egui::Ui) -> Response) -> bool {
        let mut target = egui::Pos2::ZERO;
        let mut initial = ctx.run_ui(egui::RawInput::default(), |ui| {
            target = draw(ui).rect.center();
        });
        initial.textures_delta.clear();
        let mut clicked = false;
        click_at(ctx, target, |ui| {
            clicked |= draw(ui).clicked();
        });
        clicked
    }

    #[test]
    fn every_icon_variant_draws_its_own_geometry_in_both_themes() {
        let ctx = egui::Context::default();
        install(&ctx);
        let icons = [
            (NavIcon::Discover, 1),
            (NavIcon::Installed, 3),
            (NavIcon::Updates, 2),
            (NavIcon::Categories, 4),
            (NavIcon::Search, 2),
            (NavIcon::Back, 1),
            (NavIcon::Filters, 6),
            (NavIcon::Sliders, 6),
            (NavIcon::Check, 1),
            (NavIcon::Warning, 3),
            (NavIcon::Maintenance, 2),
            (NavIcon::Queue, 5),
            (NavIcon::ExternalLink, 3),
            (NavIcon::News, 4),
            (NavIcon::Trash, 5),
            (NavIcon::Package, 4),
            (NavIcon::Archive, 3),
            (NavIcon::Document, 4),
            (NavIcon::Clock, 3),
            (NavIcon::Terminal, 3),
            (NavIcon::Copy, 2),
            (NavIcon::Close, 2),
            (NavIcon::Plus, 2),
            (NavIcon::Minus, 1),
            (NavIcon::ArrowUp, 2),
            (NavIcon::Chevron, 1),
        ];
        for preference in [egui::ThemePreference::Light, egui::ThemePreference::Dark] {
            set_theme(&ctx, preference, false).unwrap();
            for (index, (icon, shapes)) in icons.iter().enumerate() {
                let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                    let response = line_icon(ui, *icon, 18.0);
                    assert_eq!(response.rect.size(), Vec2::splat(18.0));
                });
                output.textures_delta.clear();
                assert!(
                    output.shapes.len() >= *shapes,
                    "icon {index} drew {} of {shapes} shapes",
                    output.shapes.len()
                );
            }
        }
    }

    #[test]
    fn tag_sets_state_without_offering_click() {
        let ctx = egui::Context::default();
        install(&ctx);
        for kind in [Notice::Info, Notice::Warning, Notice::Error] {
            let mut initial = ctx.run_ui(egui::RawInput::default(), |ui| {
                let response = tag(ui, "NOVO", kind);
                assert_eq!(response.rect.height(), 16.0);
                assert!(!response.sense.senses_click());
            });
            initial.textures_delta.clear();
        }
    }

    #[test]
    fn link_button_opens_with_pointer_cursor() {
        let ctx = egui::Context::default();
        install(&ctx);
        assert!(click_first(&ctx, |ui| link_button(ui, "Homepage")));
    }

    #[test]
    fn small_pill_clicks_only_while_enabled() {
        let ctx = egui::Context::default();
        install(&ctx);
        assert!(click_first(&ctx, |ui| small_pill(
            ui, "+ Fila", true, false
        )));
        assert!(!click_first(&ctx, |ui| {
            small_pill(ui, "+ Fila", false, false)
        }));
    }

    #[test]
    fn checkbox_row_flips_the_confirmation_option() {
        let ctx = egui::Context::default();
        install(&ctx);
        let mut checked = false;
        let toggled = {
            let mut draw =
                |ui: &mut egui::Ui| checkbox_row(ui, &mut checked, "Remover dependências");
            click_first(&ctx, &mut draw)
        };
        assert!(toggled && checked);
    }

    #[test]
    fn back_button_labeled_keeps_the_back_arrow_and_click() {
        let ctx = egui::Context::default();
        install(&ctx);
        let mut narrow = Rect::NOTHING;
        let mut wide = Rect::NOTHING;
        let mut initial = ctx.run_ui(egui::RawInput::default(), |ui| {
            narrow = back_button_labeled(ui, "Voltar").rect;
            wide = back_button_labeled(ui, "Voltar para o aplicativo").rect;
        });
        initial.textures_delta.clear();
        assert!(wide.width() > narrow.width());
        assert!(click_first(&ctx, |ui| back_button_labeled(ui, "Voltar")));
    }

    #[test]
    fn filter_button_labeled_keeps_selection_clickable() {
        let ctx = egui::Context::default();
        install(&ctx);
        for active in [false, true] {
            assert!(click_first(&ctx, |ui| filter_button_labeled(
                ui, active, "Filtros"
            )));
        }
    }

    #[test]
    fn subtle_and_remove_buttons_are_clickable_and_compact() {
        let ctx = egui::Context::default();
        install(&ctx);
        assert!(click_first(&ctx, |ui| subtle_button(
            ui,
            "Dispensar",
            false
        )));
        assert!(click_first(&ctx, |ui| subtle_button(ui, "Ver todas", true)));
        assert!(click_first(&ctx, |ui| remove_icon_button(
            ui,
            "Remover da fila"
        )));
    }

    #[test]
    fn aligned_tag_keeps_a_fixed_non_click_geometry() {
        let ctx = egui::Context::default();
        install(&ctx);
        let mut initial = ctx.run_ui(egui::RawInput::default(), |ui| {
            let aligned = aligned_tag(ui, "pacnew", Notice::Warning, 68.0);
            assert!(aligned.rect.width() >= 68.0);
            assert_eq!(aligned.rect.height(), 16.0);
            assert!(!aligned.sense.senses_click());
        });
        initial.textures_delta.clear();
    }

    fn click_events(pos: egui::Pos2) -> Vec<Vec<egui::Event>> {
        vec![
            vec![egui::Event::PointerMoved(pos)],
            vec![egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            }],
            vec![egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }],
        ]
    }

    #[test]
    fn segmented_control_click_selects_the_third_segment() {
        let ctx = egui::Context::default();
        install(&ctx);
        let labels = ["Todas", "Instalações", "Atualizações"];
        let mut selected = 0_usize;
        let mut rect = Rect::NOTHING;
        let mut initial = ctx.run_ui(egui::RawInput::default(), |ui| {
            rect = segmented_control(ui, "filtro", &labels, &mut selected).rect;
        });
        initial.textures_delta.clear();
        assert_eq!(rect.height(), 24.0);
        let segment = (rect.width() - 4.0) / 3.0;
        let target = egui::pos2(rect.left() + 2.0 + 2.5 * segment, rect.center().y);
        click_at(&ctx, target, |ui| {
            segmented_control(ui, "filtro", &labels, &mut selected);
        });
        assert_eq!(selected, 2);
    }

    fn shape_texts(shape: &egui::Shape, out: &mut Vec<String>) {
        match shape {
            egui::Shape::Text(text) => out.push(text.galley.job.text.clone()),
            egui::Shape::Vec(shapes) => {
                for shape in shapes {
                    shape_texts(shape, out);
                }
            }
            _ => {}
        }
    }

    #[test]
    fn copy_button_copies_the_text_and_confirms_before_reverting() {
        let ctx = egui::Context::default();
        install(&ctx);
        let mut rect = Rect::NOTHING;
        let mut initial = ctx.run_ui(egui::RawInput::default(), |ui| {
            rect = copy_button(ui, "comando", "sudo pacdiff", "Copiar", "Copiado").rect;
        });
        initial.textures_delta.clear();
        assert_eq!(rect.height(), 24.0);
        let pos = rect.center();
        let mut time = 0.0;
        let mut commands = Vec::new();
        for events in click_events(pos) {
            time += 0.02;
            let mut output = ctx.run_ui(
                egui::RawInput {
                    time: Some(time),
                    events,
                    ..Default::default()
                },
                |ui| {
                    copy_button(ui, "comando", "sudo pacdiff", "Copiar", "Copiado");
                },
            );
            output.textures_delta.clear();
            commands.extend(output.platform_output.commands.clone());
        }
        assert!(
            commands.iter().any(|command| matches!(
                command,
                egui::OutputCommand::CopyText(text) if text == "sudo pacdiff"
            )),
            "{commands:?}"
        );
        let later = ctx.run_ui(
            egui::RawInput {
                time: Some(time + 0.3),
                ..Default::default()
            },
            |ui| {
                copy_button(ui, "comando", "sudo pacdiff", "Copiar", "Copiado");
            },
        );
        let mut labels = Vec::new();
        for clipped in &later.shapes {
            shape_texts(&clipped.shape, &mut labels);
        }
        assert!(labels.iter().any(|label| label == "Copiado"), "{labels:?}");
        let settled = ctx.run_ui(
            egui::RawInput {
                time: Some(time + 2.0),
                ..Default::default()
            },
            |ui| {
                copy_button(ui, "comando", "sudo pacdiff", "Copiar", "Copiado");
            },
        );
        let mut labels = Vec::new();
        for clipped in &settled.shapes {
            shape_texts(&clipped.shape, &mut labels);
        }
        assert!(labels.iter().any(|label| label == "Copiar"), "{labels:?}");
    }
}
