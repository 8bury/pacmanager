//! Theme-aware store styling and resolution-independent vector artwork.
use eframe::egui::{self, Color32, Rect, Response, RichText, Stroke, Vec2};
use pacmanager::model::Package;

#[derive(Clone, Copy)]
pub struct Palette {
    pub text: Color32,
    pub secondary: Color32,
    pub blue: Color32,
    pub sidebar: Color32,
    pub separator: Color32,
    pub background: Color32,
    pub search: Color32,
    pub nav_selected: Color32,
    pub nav_hover: Color32,
    pub row_hover: Color32,
    pub error: Color32,
    /// Fundo de cartões e faixas de metadados.
    pub card: Color32,
    /// Fundo de botões secundários e chips.
    pub control: Color32,
    /// Realce suave do azul: hover de botões e avisos informativos.
    pub accent_soft: Color32,
    pub danger: Color32,
    pub warning: Color32,
    pub warning_soft: Color32,
    pub error_soft: Color32,
    /// Texto e glifos de sucesso.
    #[allow(dead_code)] // Usado pela tela de Manutenção.
    pub success: Color32,
    /// Fundo suave de sucesso.
    #[allow(dead_code)] // Usado pela tela de Manutenção.
    pub success_soft: Color32,
    /// Pontos de atenção e o segmento do AUR no cache.
    #[allow(dead_code)] // Usado pela tela de Manutenção.
    pub orange: Color32,
}

fn theme_palette(theme: egui::Theme) -> Palette {
    if theme == egui::Theme::Dark {
        Palette {
            text: Color32::from_rgb(236, 236, 239),
            secondary: Color32::from_rgb(172, 172, 181),
            blue: Color32::from_rgb(110, 174, 255),
            sidebar: Color32::from_rgb(30, 30, 34),
            separator: Color32::from_rgb(58, 58, 65),
            background: Color32::from_rgb(23, 23, 27),
            search: Color32::from_rgb(43, 43, 49),
            nav_selected: Color32::from_rgb(57, 57, 66),
            nav_hover: Color32::from_rgb(46, 46, 53),
            row_hover: Color32::from_rgb(34, 34, 40),
            error: Color32::from_rgb(255, 133, 133),
            card: Color32::from_rgb(32, 32, 37),
            control: Color32::from_rgb(43, 43, 49),
            accent_soft: Color32::from_rgb(33, 47, 69),
            danger: Color32::from_rgb(207, 64, 64),
            warning: Color32::from_rgb(242, 190, 98),
            warning_soft: Color32::from_rgb(51, 42, 24),
            error_soft: Color32::from_rgb(60, 29, 31),
            success: Color32::from_rgb(90, 205, 120),
            success_soft: Color32::from_rgb(24, 48, 32),
            orange: Color32::from_rgb(255, 159, 10),
        }
    } else {
        Palette {
            text: Color32::from_rgb(29, 29, 31),
            secondary: Color32::from_rgb(110, 110, 115),
            blue: Color32::from_rgb(0, 102, 218),
            sidebar: Color32::from_rgb(238, 238, 240),
            separator: Color32::from_rgb(228, 228, 231),
            background: Color32::WHITE,
            search: Color32::from_rgb(225, 225, 228),
            nav_selected: Color32::from_rgb(218, 218, 223),
            nav_hover: Color32::from_rgb(229, 229, 233),
            row_hover: Color32::from_rgb(247, 247, 249),
            error: Color32::from_rgb(180, 40, 40),
            card: Color32::from_rgb(246, 246, 248),
            control: Color32::from_rgb(240, 240, 246),
            accent_soft: Color32::from_rgb(230, 239, 252),
            danger: Color32::from_rgb(209, 43, 43),
            warning: Color32::from_rgb(146, 88, 0),
            warning_soft: Color32::from_rgb(255, 246, 224),
            error_soft: Color32::from_rgb(253, 236, 236),
            success: Color32::from_rgb(30, 130, 60),
            success_soft: Color32::from_rgb(230, 245, 234),
            orange: Color32::from_rgb(232, 120, 0),
        }
    }
}

pub fn palette(ctx: &egui::Context) -> Palette {
    theme_palette(ctx.theme())
}

/// Cor sólida de "sistema" para blocos de ícone, com glifo branco em cima.
#[allow(dead_code)] // Usado pelas telas de Manutenção e Notícias.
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
#[allow(dead_code)] // Usado pelas telas de Manutenção e Notícias.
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

pub fn install(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    for (name, file) in [
        ("store-regular", "NotoSans-Regular.ttf"),
        ("store-bold", "NotoSans-Bold.ttf"),
    ] {
        if let Ok(bytes) = std::fs::read(format!("/usr/share/fonts/noto/{file}")) {
            fonts
                .font_data
                .insert(name.into(), egui::FontData::from_owned(bytes).into());
            if name == "store-regular" {
                fonts
                    .families
                    .entry(egui::FontFamily::Proportional)
                    .or_default()
                    .insert(0, name.into());
            } else {
                // Noto Sans Bold lacks symbols such as "≥", which Arch news
                // titles use; without fallbacks they would render as "?".
                let mut family = vec![name.to_owned()];
                family.extend(
                    fonts
                        .families
                        .get(&egui::FontFamily::Proportional)
                        .cloned()
                        .unwrap_or_default(),
                );
                fonts
                    .families
                    .insert(egui::FontFamily::Name(name.into()), family);
            }
        }
    }
    // The named family remains valid on systems without Noto Sans.
    if !fonts
        .families
        .contains_key(&egui::FontFamily::Name("store-bold".into()))
    {
        let fallback = fonts.families[&egui::FontFamily::Proportional].clone();
        fonts
            .families
            .insert(egui::FontFamily::Name("store-bold".into()), fallback);
    }
    ctx.set_fonts(fonts);
    for theme in [egui::Theme::Light, egui::Theme::Dark] {
        let colors = theme_palette(theme);
        let mut style = (*ctx.style_of(theme)).clone();
        style.visuals = match theme {
            egui::Theme::Light => egui::Visuals::light(),
            egui::Theme::Dark => egui::Visuals::dark(),
        };
        style.visuals.override_text_color = Some(colors.text);
        style.visuals.panel_fill = colors.background;
        style.visuals.window_fill = colors.background;
        style.visuals.extreme_bg_color = colors.row_hover;
        style.visuals.faint_bg_color = colors.row_hover;
        style.visuals.selection.stroke = Stroke::new(1.0, colors.blue);
        style.visuals.hyperlink_color = colors.blue;
        style.visuals.error_fg_color = colors.error;
        for visuals in [
            &mut style.visuals.widgets.inactive,
            &mut style.visuals.widgets.noninteractive,
            &mut style.visuals.widgets.hovered,
            &mut style.visuals.widgets.active,
            &mut style.visuals.widgets.open,
        ] {
            visuals.fg_stroke = Stroke::new(1.0, colors.text);
            visuals.bg_stroke = Stroke::new(1.0, colors.separator);
            visuals.corner_radius = 6.into();
        }
        style.visuals.widgets.inactive.bg_fill = colors.search;
        style.visuals.widgets.hovered.bg_fill = colors.nav_hover;
        style.visuals.widgets.active.bg_fill = colors.nav_selected;
        style.visuals.widgets.open.bg_fill = colors.nav_selected;
        style.visuals.window_corner_radius = 14.into();
        style.visuals.menu_corner_radius = 10.into();
        style.visuals.window_stroke = Stroke::new(1.0, colors.separator);
        let shadow_alpha = if theme == egui::Theme::Dark { 110 } else { 28 };
        style.visuals.popup_shadow = egui::Shadow {
            offset: [0, 6],
            blur: 18,
            spread: 0,
            color: Color32::from_black_alpha(shadow_alpha),
        };
        style.visuals.window_shadow = egui::Shadow {
            offset: [0, 12],
            blur: 40,
            spread: 0,
            color: Color32::from_black_alpha(shadow_alpha + 12),
        };
        style.visuals.text_cursor.stroke = Stroke::new(2.0, colors.blue);
        style.visuals.selection.bg_fill = colors.blue.gamma_multiply(0.3);
        style.spacing.scroll = egui::style::ScrollStyle::floating();
        style.spacing.scroll.bar_width = 8.0;
        style.spacing.item_spacing = egui::vec2(10.0, 10.0);
        style.spacing.button_padding = egui::vec2(12.0, 6.0);
        // Tween deliberado para expandir, recolher e deslizar seleções.
        style.animation_time = 0.18;
        style
            .text_styles
            .insert(egui::TextStyle::Body, egui::FontId::proportional(14.0));
        style
            .text_styles
            .insert(egui::TextStyle::Button, egui::FontId::proportional(13.0));
        style
            .text_styles
            .insert(egui::TextStyle::Heading, bold_font(28.0));
        ctx.set_style_of(theme, style);
    }
    ctx.set_theme(theme_preference());
}

pub fn bold_font(size: f32) -> egui::FontId {
    egui::FontId::new(size, egui::FontFamily::Name("store-bold".into()))
}

pub fn heading(text: impl Into<String>, size: f32) -> RichText {
    RichText::new(text).font(bold_font(size))
}

/// Moldura padrão dos cartões: mesmo canto e mesma margem em toda a aplicação.
pub fn card_frame(ctx: &egui::Context) -> egui::Frame {
    let colors = palette(ctx);
    egui::Frame::new()
        .fill(colors.card)
        .corner_radius(12)
        .inner_margin(egui::Margin::symmetric(16, 14))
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
    ui.add_enabled_ui(enabled, |ui| {
        let colors = palette(ui.ctx());
        let dark = ui.visuals().dark_mode;
        let font = bold_font(12.0);
        let galley_width = ui
            .painter()
            .layout_no_wrap(label.into(), font.clone(), colors.text)
            .size()
            .x;
        let width = min_width.max(galley_width + 32.0);
        let (rect, response) =
            ui.allocate_exact_size(egui::vec2(width, 28.0), egui::Sense::click());
        let (rest, hover, pressed, text) = match tone {
            Tone::Primary if dark => (
                Color32::from_rgb(35, 104, 194),
                Color32::from_rgb(47, 121, 219),
                Color32::from_rgb(25, 81, 155),
                Color32::WHITE,
            ),
            Tone::Primary => (
                colors.blue,
                Color32::from_rgb(0, 87, 193),
                Color32::from_rgb(0, 70, 164),
                Color32::WHITE,
            ),
            Tone::Danger => (
                colors.danger,
                colors.danger.lerp_to_gamma(Color32::BLACK, 0.1),
                colors.danger.lerp_to_gamma(Color32::BLACK, 0.22),
                Color32::WHITE,
            ),
            Tone::Secondary if dark => (
                colors.control,
                colors.accent_soft,
                colors.nav_selected,
                colors.blue,
            ),
            Tone::Secondary => (
                colors.control,
                colors.accent_soft,
                Color32::from_rgb(210, 226, 248),
                colors.blue,
            ),
        };
        let fill = if !enabled {
            colors.control
        } else if response.is_pointer_button_down_on() {
            pressed
        } else {
            hover_mix(ui, response.id, response.hovered(), rest, hover)
        };
        let painter = ui.painter();
        painter.rect_filled(rect, 14, fill);
        let color = if enabled { text } else { colors.secondary };
        let galley = painter.layout_no_wrap(label.into(), font, color);
        painter
            .with_clip_rect(rect.shrink2(egui::vec2(6.0, 0.0)))
            .galley(rect.center() - galley.size() * 0.5, galley, color);
        focus_ring(ui, &response, rect, 14);
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    })
    .inner
}

/// Botão em cápsula com estado ativo/selecionado, na mesma altura de `pill_tone`.
pub fn pill_toggle(
    ui: &mut egui::Ui,
    label: &str,
    enabled: bool,
    active: bool,
    min_width: f32,
) -> Response {
    ui.add_enabled_ui(enabled, |ui| {
        let colors = palette(ui.ctx());
        let font = bold_font(12.0);
        let galley_width = ui
            .painter()
            .layout_no_wrap(label.into(), font.clone(), colors.blue)
            .size()
            .x;
        let width = min_width.max(galley_width + 32.0);
        let (rect, response) =
            ui.allocate_exact_size(egui::vec2(width, 28.0), egui::Sense::click());
        let (rest, hover) = if active {
            (
                colors.accent_soft,
                colors.accent_soft.lerp_to_gamma(colors.blue, 0.16),
            )
        } else {
            (colors.control, colors.accent_soft)
        };
        let fill = if !enabled {
            colors.control
        } else if response.is_pointer_button_down_on() {
            colors.nav_selected
        } else {
            hover_mix(ui, response.id, response.hovered(), rest, hover)
        };
        let painter = ui.painter();
        painter.rect_filled(rect, 14, fill);
        if active && enabled {
            painter.rect_stroke(
                rect,
                14,
                Stroke::new(1.0, colors.blue.gamma_multiply(0.35)),
                egui::StrokeKind::Inside,
            );
        }
        let color = if enabled {
            colors.blue
        } else {
            colors.secondary
        };
        let galley = painter.layout_no_wrap(label.into(), font, color);
        painter
            .with_clip_rect(rect.shrink2(egui::vec2(6.0, 0.0)))
            .galley(rect.center() - galley.size() * 0.5, galley, color);
        response.widget_info(|| {
            egui::WidgetInfo::selected(egui::WidgetType::Button, enabled, active, label)
        });
        focus_ring(ui, &response, rect, 14);
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    })
    .inner
}

/// Botão discreto para ações secundárias em cartões e rodapés.
pub fn subtle_button(ui: &mut egui::Ui, label: &str, accent: bool) -> Response {
    let colors = palette(ui.ctx());
    let font = bold_font(12.0);
    let galley_width = ui
        .painter()
        .layout_no_wrap(label.into(), font.clone(), colors.secondary)
        .size()
        .x;
    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(galley_width + 18.0, 24.0), egui::Sense::click());
    let hover_bg = if accent {
        colors.accent_soft
    } else {
        colors.nav_hover
    };
    let fill = if response.is_pointer_button_down_on() {
        colors.nav_selected
    } else {
        hover_mix(
            ui,
            response.id,
            response.hovered(),
            Color32::TRANSPARENT,
            hover_bg,
        )
    };
    ui.painter().rect_filled(rect, 12, fill);
    let text_color = if accent {
        colors.blue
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
        colors.error_soft
    } else {
        hover_mix(
            ui,
            response.id,
            response.hovered(),
            Color32::TRANSPARENT,
            colors.error_soft,
        )
    };
    ui.painter().rect_filled(rect, 12, fill);
    let color = if response.hovered() {
        colors.error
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

/// Cápsula compacta para ações secundárias dentro de uma linha de conteúdo.
pub fn small_pill(ui: &mut egui::Ui, label: &str, enabled: bool, active: bool) -> Response {
    ui.add_enabled_ui(enabled, |ui| {
        let colors = palette(ui.ctx());
        let font = bold_font(11.0);
        let galley = ui.painter().layout_no_wrap(label.into(), font, colors.blue);
        let (rect, response) = ui.allocate_exact_size(
            egui::vec2((galley.size().x + 22.0).max(52.0), 24.0),
            egui::Sense::click(),
        );
        let (rest, hover) = if active {
            (
                colors.accent_soft,
                colors.accent_soft.lerp_to_gamma(colors.blue, 0.16),
            )
        } else {
            (colors.control, colors.accent_soft)
        };
        let fill = if enabled {
            hover_mix(ui, response.id, response.hovered(), rest, hover)
        } else {
            colors.control
        };
        ui.painter().rect_filled(rect, 12, fill);
        let text = if enabled {
            colors.blue
        } else {
            colors.secondary
        };
        ui.painter()
            .galley(rect.center() - galley.size() * 0.5, galley, text);
        response.widget_info(|| {
            egui::WidgetInfo::selected(egui::WidgetType::Button, enabled, active, label)
        });
        focus_ring(ui, &response, rect, 12);
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    })
    .inner
}

/// Filtro em cápsula com estado selecionado.
pub fn chip(ui: &mut egui::Ui, label: &str, selected: bool) -> Response {
    let colors = palette(ui.ctx());
    let font = egui::FontId::proportional(13.0);
    let galley = ui
        .painter()
        .layout_no_wrap(label.into(), font.clone(), colors.text);
    let (rect, response) = ui.allocate_exact_size(
        egui::vec2(galley.size().x + 28.0, 30.0),
        egui::Sense::click(),
    );
    let (fill, text) = if selected {
        (colors.text, colors.background)
    } else {
        (
            hover_mix(
                ui,
                response.id,
                response.hovered(),
                colors.control,
                colors.nav_hover,
            ),
            colors.text,
        )
    };
    ui.painter().rect_filled(rect, 15, fill);
    let galley = ui.painter().layout_no_wrap(label.into(), font, text);
    ui.painter()
        .galley(rect.center() - galley.size() * 0.5, galley, text);
    focus_ring(ui, &response, rect, 15);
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
    let off = if ui.visuals().dark_mode {
        colors.nav_selected
    } else {
        Color32::from_rgb(214, 214, 220)
    };
    let fill = off.lerp_to_gamma(colors.blue, t);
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
        Vec2::splat(18.0),
    );
    let t = ui
        .ctx()
        .animate_bool_with_time(response.id.with("checked"), *checked, 0.12);
    let hover = ui.ctx().animate_bool_with_time(
        response.id.with("hover"),
        response.hovered() && ui.is_enabled(),
        0.12,
    );
    let fill = colors.control.lerp_to_gamma(colors.blue, t);
    let rest_border = colors.separator.lerp_to_gamma(colors.blue, hover * 0.6);
    let border = rest_border.lerp_to_gamma(colors.blue, t);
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
        colors.nav_selected
    } else {
        hover_mix(
            ui,
            response.id,
            response.hovered(),
            Color32::TRANSPARENT,
            colors.nav_hover,
        )
    };
    ui.painter().rect_filled(background, 6, fill);
    let color = if active {
        colors.blue
    } else if open || response.hovered() {
        colors.text
    } else {
        colors.secondary
    };
    draw_symbol(ui.painter(), rect.shrink(0.5), NavIcon::Filters, color);
    if active {
        ui.painter()
            .circle_filled(rect.right_top() + egui::vec2(1.0, -1.0), 3.0, colors.blue);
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
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 34.0), egui::Sense::click());
    let open = egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&response));
    let fill = if open {
        colors.nav_selected
    } else {
        hover_mix(
            ui,
            response.id,
            response.hovered(),
            Color32::TRANSPARENT,
            colors.nav_hover,
        )
    };
    ui.painter().rect_filled(rect, 8, fill);
    let color = if open || response.hovered() {
        colors.text
    } else {
        colors.secondary
    };
    draw_symbol(
        ui.painter(),
        Rect::from_center_size(
            rect.left_center() + egui::vec2(18.5, 0.0),
            Vec2::splat(16.0),
        ),
        icon,
        color,
    );
    ui.painter().text(
        rect.left_center() + egui::vec2(37.0, 0.0),
        egui::Align2::LEFT_CENTER,
        label,
        egui::FontId::proportional(13.0),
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
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 30.0), egui::Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::RadioButton, true, checked, label)
    });
    let fill = hover_mix(
        ui,
        response.id,
        response.hovered(),
        Color32::TRANSPARENT,
        colors.nav_hover,
    );
    ui.painter().rect_filled(rect, 6, fill);
    if checked {
        draw_symbol(
            ui.painter(),
            Rect::from_center_size(
                rect.left_center() + egui::vec2(15.0, 0.0),
                Vec2::splat(12.0),
            ),
            NavIcon::Check,
            colors.blue,
        );
    }
    ui.painter().text(
        rect.left_center() + egui::vec2(30.0, 0.0),
        egui::Align2::LEFT_CENTER,
        label,
        egui::FontId::proportional(13.0),
        colors.text,
    );
    focus_ring(ui, &response, rect, 6);
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Contador em cápsula azul.
pub fn badge(ui: &mut egui::Ui, text: &str, emphasized: bool) -> Response {
    let colors = palette(ui.ctx());
    let font = bold_font(11.0);
    let (fill, color) = if emphasized {
        (colors.blue, Color32::WHITE)
    } else {
        (colors.accent_soft, colors.blue)
    };
    let galley = ui.painter().layout_no_wrap(text.into(), font, color);
    let size = egui::vec2((galley.size().x + 12.0).max(20.0), 18.0);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::hover());
    ui.painter().rect_filled(rect, 9, fill);
    ui.painter()
        .galley(rect.center() - galley.size() * 0.5, galley, color);
    response
}

/// Bloco quadrado com cantos arredondados e glifo branco, para cabeçalhos.
#[allow(dead_code)] // Usado pelas telas de Manutenção e Notícias.
pub fn icon_tile(ui: &mut egui::Ui, icon: NavIcon, tint: Tint, size: f32) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::hover());
    let fill = tint_color(ui.ctx(), tint);
    let top = fill.lerp_to_gamma(Color32::WHITE, 0.1);
    gradient_rect(ui.painter(), rect, size * 0.24, |_, y| {
        top.lerp_to_gamma(fill, y.clamp(0.0, 1.0))
    });
    draw_symbol(
        ui.painter(),
        Rect::from_center_size(rect.center(), Vec2::splat(size * 0.56)),
        icon,
        Color32::WHITE,
    );
    response
}

/// Estado curto de uma linha: texto, atenção, sucesso ou carregando.
#[allow(dead_code)] // Usado pelas telas de Manutenção e Notícias.
pub enum Status<'a> {
    Text(&'a str),
    Attention(&'a str),
    Success(&'a str),
    Loading(&'a str),
}

/// Glifo opcional seguido do texto, na ordem visual pedida.
#[allow(dead_code)] // Usado pelas telas de Manutenção e Notícias.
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
        let galley = ui.painter().layout_no_wrap(
            text.to_owned(),
            egui::FontId::proportional(12.5),
            colors.secondary,
        );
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
#[allow(dead_code)] // Usado pelas telas de Manutenção e Notícias.
pub fn icon_button(ui: &mut egui::Ui, icon: NavIcon, tooltip: &str) -> Response {
    let colors = palette(ui.ctx());
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(28.0), egui::Sense::click());
    let fill = if response.is_pointer_button_down_on() {
        colors.nav_selected
    } else {
        hover_mix(
            ui,
            response.id,
            response.hovered(),
            Color32::TRANSPARENT,
            colors.nav_hover,
        )
    };
    ui.painter().circle_filled(rect.center(), 14.0, fill);
    let color = if response.hovered() {
        colors.text
    } else {
        colors.secondary
    };
    draw_symbol(
        ui.painter(),
        Rect::from_center_size(rect.center(), Vec2::splat(14.0)),
        icon,
        color,
    );
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, tooltip));
    focus_ring(ui, &response, rect, 14);
    response
        .on_hover_text(tooltip)
        .on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Coluna de 10 px com o ponto azul de item não lido.
#[allow(dead_code)] // Usado pela tela de Notícias.
pub fn unread_dot(ui: &mut egui::Ui, unread: bool) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(10.0), egui::Sense::hover());
    if unread {
        ui.painter()
            .circle_filled(rect.center(), 4.0, palette(ui.ctx()).blue);
    }
    response
}

/// Tempo em que a cápsula mostra a confirmação de cópia, em segundos.
const COPY_FEEDBACK: f64 = 1.5;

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
#[allow(dead_code)] // Usado pelas telas de Manutenção e Notícias.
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
    let now = ui.input(|i| i.time);
    let clicked_at = ui.data(|d| d.get_temp::<f64>(id));
    let mut copied = clicked_at.is_some_and(|at| now - at < COPY_FEEDBACK);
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

/// Bloco de comando com fonte monoespaçada e botão de copiar no canto.
#[allow(dead_code)] // Usado pelas telas de Manutenção e Notícias.
pub fn code_block(
    ui: &mut egui::Ui,
    id_salt: impl std::hash::Hash,
    code: &str,
    copy: &str,
    copied: &str,
) -> Response {
    let colors = palette(ui.ctx());
    let button_width = copy_button_width(ui, copy, copied);
    egui::Frame::new()
        .fill(colors.control)
        .stroke(Stroke::new(1.0, colors.separator))
        .corner_radius(8)
        .inner_margin(egui::Margin {
            left: 12,
            right: 12,
            top: 10,
            bottom: 10,
        })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                let text_width = (ui.available_width() - button_width - 10.0).max(60.0);
                ui.allocate_ui_with_layout(
                    egui::vec2(text_width, 0.0),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        ui.set_width(text_width);
                        ui.add(
                            egui::Label::new(
                                RichText::new(code)
                                    .monospace()
                                    .size(12.5)
                                    .color(colors.text),
                            )
                            .wrap()
                            .selectable(true),
                        );
                    },
                );
                copy_button(ui, id_salt, code, copy, copied);
            });
        })
        .response
}

/// Controle segmentado com polegar animado entre as opções.
#[allow(dead_code)] // Usado pela tela de Manutenção.
pub fn segmented_control(
    ui: &mut egui::Ui,
    id_salt: impl std::hash::Hash,
    labels: &[&str],
    selected: &mut usize,
) -> Response {
    let colors = palette(ui.ctx());
    let dark = ui.visuals().dark_mode;
    let font = egui::FontId::proportional(12.5);
    let widest = labels.iter().fold(0.0_f32, |widest, label| {
        widest.max(
            ui.painter()
                .layout_no_wrap((*label).to_owned(), font.clone(), colors.text)
                .size()
                .x,
        )
    });
    let segment = widest + 24.0;
    let (rect, response) = ui.allocate_exact_size(
        egui::vec2(segment * labels.len() as f32 + 4.0, 28.0),
        egui::Sense::hover(),
    );
    let id = salted(ui.id(), id_salt);
    let mut response = response;
    ui.painter().rect_filled(rect, 8, colors.control);
    let slide = ui
        .ctx()
        .animate_value_with_time(id.with("thumb"), *selected as f32, 0.18);
    let thumb_fill = if dark {
        colors.nav_selected
    } else {
        colors.background
    };
    let thumb = Rect::from_min_size(
        egui::pos2(rect.left() + 2.0 + slide * segment, rect.top() + 2.0),
        egui::vec2(segment, 24.0),
    );
    ui.painter().rect_filled(thumb, 6, thumb_fill);
    ui.painter().rect_stroke(
        thumb,
        6,
        Stroke::new(1.0, colors.separator),
        egui::StrokeKind::Inside,
    );
    for (index, label) in labels.iter().enumerate() {
        let cell = Rect::from_min_size(
            egui::pos2(rect.left() + 2.0 + index as f32 * segment, rect.top() + 2.0),
            egui::vec2(segment, 24.0),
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
                bold_font(12.5)
            } else {
                font.clone()
            },
            color,
        );
        ui.painter()
            .galley(cell.center() - galley.size() * 0.5, galley, color);
        cell_response.widget_info(|| {
            egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, active, *label)
        });
        focus_ring(ui, &cell_response, cell, 6);
        let _ = cell_response.on_hover_cursor(egui::CursorIcon::PointingHand);
    }
    response
}

/// Resultado de `disclosure_card`: o cabeçalho e o pedido de alternância.
#[allow(dead_code)] // Usado pelas telas de Manutenção e Notícias.
pub struct Disclosure {
    /// Resposta do cabeçalho clicável (hover, foco e cliques).
    pub header: Response,
    /// Verdadeiro no frame em que o cabeçalho foi ativado.
    pub toggled: bool,
}

/// Cartão arredondado cujo cabeçalho alterna um corpo animado.
/// `open` pertence ao chamador: inverta-o quando `toggled` for verdadeiro.
#[allow(dead_code)] // Usado pelas telas de Manutenção e Notícias.
pub fn disclosure_card(
    ui: &mut egui::Ui,
    id: egui::Id,
    label: &str,
    open: bool,
    expandable: bool,
    header: impl FnOnce(&mut egui::Ui),
    body: impl FnOnce(&mut egui::Ui),
) -> Disclosure {
    let colors = palette(ui.ctx());
    egui::Frame::new()
        .fill(colors.card)
        .corner_radius(12)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            // The divider must touch the header: no item spacing between the
            // header and the body. The body gets the caller's spacing back.
            let item_spacing = ui.spacing().item_spacing;
            ui.spacing_mut().item_spacing.y = 0.0;
            let width = ui.available_width();
            let top = ui.available_rect_before_wrap().min;
            let (pad_x, pad_y, min_height) = (14.0, 12.0, 60.0);
            let chevron_width = if expandable { 28.0 } else { 0.0 };
            let content_width = (width - 2.0 * pad_x - chevron_width).max(0.0);
            let background = ui.painter().add(egui::Shape::Noop);
            let mut header_ui = ui.new_child(
                egui::UiBuilder::new()
                    .id_salt(id.with("header"))
                    .max_rect(Rect::from_min_size(
                        top + egui::vec2(pad_x, pad_y),
                        egui::vec2(content_width, min_height - 2.0 * pad_y),
                    ))
                    .layout(egui::Layout::left_to_right(egui::Align::Center)),
            );
            header_ui.style_mut().interaction.selectable_labels = false;
            header(&mut header_ui);
            let height = min_height.max(header_ui.min_rect().height() + 2.0 * pad_y);
            let header_rect = Rect::from_min_size(top, egui::vec2(width, height));
            ui.advance_cursor_after_rect(header_rect);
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
            let response = ui.interact(
                header_rect,
                id,
                if expandable {
                    egui::Sense::click()
                } else {
                    egui::Sense::hover()
                },
            );
            let radius = if open || openness > 0.0 {
                egui::CornerRadius {
                    nw: 12,
                    ne: 12,
                    sw: 0,
                    se: 0,
                }
            } else {
                egui::CornerRadius::same(12)
            };
            let hover = ui.ctx().animate_bool_with_time(
                id.with("header_hover"),
                expandable && response.hovered(),
                0.12,
            );
            if hover > 0.0 {
                let hovered = colors.card.lerp_to_gamma(colors.text, 0.05);
                let pressed = colors.card.lerp_to_gamma(colors.text, 0.09);
                let target = if response.is_pointer_button_down_on() {
                    pressed
                } else {
                    hovered
                };
                ui.painter().set(
                    background,
                    egui::epaint::RectShape::new(
                        header_rect,
                        radius,
                        colors.card.lerp_to_gamma(target, hover),
                        Stroke::NONE,
                        egui::StrokeKind::Inside,
                    ),
                );
            }
            if expandable {
                chevron(
                    ui.painter(),
                    egui::pos2(header_rect.right() - 21.0, header_rect.center().y),
                    12.0,
                    openness,
                    if response.hovered() {
                        colors.text
                    } else {
                        colors.secondary
                    },
                );
            }
            response.widget_info(|| {
                egui::WidgetInfo::selected(egui::WidgetType::CollapsingHeader, true, open, label)
            });
            focus_ring(ui, &response, header_rect, radius);
            let header = if expandable {
                response.on_hover_cursor(egui::CursorIcon::PointingHand)
            } else {
                response
            };
            let toggled = expandable && header.clicked();
            if expandable {
                state.set_open(open);
                state.show_body_unindented(ui, |ui| {
                    let (line, _) = ui.allocate_exact_size(
                        egui::vec2(ui.available_width(), 1.0),
                        egui::Sense::hover(),
                    );
                    ui.painter().hline(
                        egui::Rangef::new(line.left() + pad_x, line.right() - pad_x),
                        line.top(),
                        Stroke::new(1.0, colors.separator),
                    );
                    egui::Frame::new()
                        .inner_margin(egui::Margin {
                            left: 14,
                            right: 14,
                            top: 12,
                            bottom: 14,
                        })
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing = item_spacing;
                            ui.set_width(ui.available_width());
                            body(ui);
                        });
                });
            }
            Disclosure { header, toggled }
        })
        .inner
}

#[derive(Clone, Copy)]
pub enum Notice {
    Info,
    Warning,
    Error,
}

fn notice_tone(colors: &Palette, kind: Notice) -> (Color32, Color32) {
    match kind {
        Notice::Info => (colors.accent_soft, colors.blue),
        Notice::Warning => (colors.warning_soft, colors.warning),
        Notice::Error => (colors.error_soft, colors.error),
    }
}

/// Etiqueta compacta para estados e ações, menor que um aviso.
pub fn tag(ui: &mut egui::Ui, text: &str, kind: Notice) -> Response {
    tag_impl(ui, text, kind, false, 0.0)
}

/// Etiqueta com borda sutil para se destacar dentro de avisos com fundo colorido.
pub fn outlined_tag(ui: &mut egui::Ui, text: &str, kind: Notice) -> Response {
    tag_impl(ui, text, kind, true, 0.0)
}

/// Etiqueta de largura mínima fixa para alinhar colunas de tabelas e histórico.
pub fn aligned_tag(ui: &mut egui::Ui, text: &str, kind: Notice, min_width: f32) -> Response {
    tag_impl(ui, text, kind, false, min_width)
}

fn tag_impl(
    ui: &mut egui::Ui,
    text: &str,
    kind: Notice,
    outlined: bool,
    min_width: f32,
) -> Response {
    let colors = palette(ui.ctx());
    let (fill, accent) = notice_tone(&colors, kind);
    let font = bold_font(10.0);
    let galley = ui.painter().layout_no_wrap(text.into(), font, accent);
    let size = egui::vec2((galley.size().x + 16.0).max(24.0).max(min_width), 20.0);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::hover());
    let bg = if outlined {
        fill.lerp_to_gamma(accent, 0.1)
    } else {
        fill
    };
    ui.painter().rect_filled(rect, 10, bg);
    if outlined {
        ui.painter().rect_stroke(
            rect,
            10,
            Stroke::new(1.0, accent.gamma_multiply(0.45)),
            egui::StrokeKind::Inside,
        );
    }
    ui.painter()
        .galley(rect.center() - galley.size() * 0.5, galley, accent);
    response
}

/// Ficha neutra para nomes de pacotes em listas de dependências.
pub fn neutral_chip(ui: &mut egui::Ui, text: &str, muted: bool) -> Response {
    let colors = palette(ui.ctx());
    let font = egui::FontId::proportional(if muted { 11.5 } else { 12.0 });
    let text_color = if muted { colors.secondary } else { colors.text };
    let galley = ui.painter().layout_no_wrap(text.into(), font, text_color);
    let pad_x = if muted { 16.0 } else { 20.0 };
    let height = if muted { 22.0 } else { 24.0 };
    let (rect, response) = ui.allocate_exact_size(
        egui::vec2(galley.size().x + pad_x, height),
        egui::Sense::hover(),
    );
    let fill = if muted { colors.card } else { colors.control };
    let stroke = if muted {
        colors.separator.gamma_multiply(0.75)
    } else {
        colors.separator
    };
    ui.painter().rect_filled(rect, 6, fill);
    ui.painter()
        .rect_stroke(rect, 6, Stroke::new(1.0, stroke), egui::StrokeKind::Inside);
    ui.painter()
        .galley(rect.center() - galley.size() * 0.5, galley, text_color);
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
        .stroke(Stroke::new(1.0, accent.gamma_multiply(0.22)))
        .corner_radius(10)
        .inner_margin(egui::Margin::symmetric(14, 11))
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

/// Estado vazio centralizado no espaço restante.
pub fn empty_state(ui: &mut egui::Ui, icon: NavIcon, title: &str, message: &str) {
    let colors = palette(ui.ctx());
    let area = ui.available_rect_before_wrap();
    let height = 64.0 + 16.0 + 24.0 + 6.0 + 40.0;
    let top = area.top() + ((area.height() - height) * 0.42).max(24.0);
    let width = area.width().min(380.0);
    let column = Rect::from_min_size(
        egui::pos2(area.center().x - width * 0.5, top),
        egui::vec2(width, height),
    );
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(column)
            .layout(egui::Layout::top_down(egui::Align::Center)),
    );
    let (rect, _) = child.allocate_exact_size(Vec2::splat(64.0), egui::Sense::hover());
    child
        .painter()
        .circle_filled(rect.center(), 32.0, colors.card);
    draw_symbol(
        child.painter(),
        Rect::from_center_size(rect.center(), Vec2::splat(28.0)),
        icon,
        colors.secondary,
    );
    child.add_space(6.0);
    child.label(heading(title, 17.0));
    child.add(
        egui::Label::new(RichText::new(message).size(13.0).color(colors.secondary))
            .halign(egui::Align::Center)
            .wrap(),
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
        NavIcon::ExternalLink,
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
#[allow(dead_code)]
#[derive(Clone, Copy)]
pub enum NavIcon {
    Discover,
    Installed,
    Updates,
    Categories,
    Search,
    Back,
    Filters,
    Check,
    Appearance,
    Maintenance,
    Queue,
    ExternalLink,
    News,
    Trash,
    Package,
    Archive,
    Document,
    Clock,
    Copy,
    Close,
    Plus,
    Minus,
    ArrowUp,
    Chevron,
}

pub fn line_icon(ui: &mut egui::Ui, kind: NavIcon, size: f32) -> Response {
    let is_back = matches!(kind, NavIcon::Back);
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
    draw_symbol(
        ui.painter(),
        rect.shrink(if is_back { 4.0 } else { 0.0 }),
        kind,
        ui.visuals().text_color(),
    );
    if clickable {
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        response
    }
}

fn draw_symbol(p: &egui::Painter, rect: Rect, kind: NavIcon, color: Color32) {
    let at = |x: f32, y: f32| rect.min + egui::vec2(x * rect.width(), y * rect.height());
    let stroke = Stroke::new((rect.width() / 17.0).clamp(1.1, 2.0), color);
    let line = |points: &[(f32, f32)]| {
        p.add(egui::Shape::line(
            points.iter().map(|&(x, y)| at(x, y)).collect(),
            stroke,
        ))
    };
    match kind {
        NavIcon::Discover => {
            let points = (0..11)
                .map(|i| {
                    let angle =
                        -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::PI / 5.0;
                    let r = if i % 2 == 0 { 0.44 } else { 0.19 };
                    at(0.5 + r * angle.cos(), 0.5 + r * angle.sin())
                })
                .collect();
            p.add(egui::Shape::line(points, stroke));
        }
        NavIcon::Categories => {
            for x in [0.12, 0.57] {
                for y in [0.12, 0.57] {
                    p.rect_stroke(
                        Rect::from_min_max(at(x, y), at(x + 0.31, y + 0.31)),
                        1,
                        stroke,
                        egui::StrokeKind::Inside,
                    );
                }
            }
        }
        NavIcon::Updates => {
            // Seta circular com abertura no topo e ponta tangente ao arco.
            let (start, end) = (-0.4 * std::f32::consts::PI, 1.22 * std::f32::consts::PI);
            let radius = 0.36;
            let arc: Vec<_> = (0..=24)
                .map(|step| {
                    let angle = start + (end - start) * step as f32 / 24.0;
                    at(0.5 + radius * angle.cos(), 0.5 + radius * angle.sin())
                })
                .collect();
            p.add(egui::Shape::line(arc, stroke));
            let tip = egui::vec2(end.cos(), end.sin()) * radius + egui::vec2(0.5, 0.5);
            let forward = egui::vec2(-end.sin(), end.cos());
            let normal = egui::vec2(-forward.y, forward.x);
            let back = |side: f32| tip - forward * 0.2 + normal * side * 0.17;
            let (a, b) = (back(1.0), back(-1.0));
            line(&[(a.x, a.y), (tip.x, tip.y), (b.x, b.y)]);
        }
        NavIcon::Appearance => {
            // Círculo de contraste: metade esquerda preenchida.
            let center = at(0.5, 0.5);
            let radius = rect.width() * 0.4;
            p.circle_stroke(center, radius, stroke);
            let half: Vec<_> = (0..=16)
                .map(|step| {
                    let angle =
                        std::f32::consts::FRAC_PI_2 + step as f32 / 16.0 * std::f32::consts::PI;
                    center + radius * egui::vec2(angle.cos(), angle.sin())
                })
                .collect();
            p.add(egui::Shape::convex_polygon(half, color, Stroke::NONE));
        }
        NavIcon::Check => {
            line(&[(0.18, 0.52), (0.41, 0.74), (0.84, 0.28)]);
        }
        NavIcon::Installed => {
            line(&[(0.5, 0.1), (0.5, 0.64)]);
            line(&[(0.28, 0.44), (0.5, 0.66), (0.72, 0.44)]);
            line(&[(0.13, 0.48), (0.13, 0.87), (0.87, 0.87), (0.87, 0.48)]);
        }
        NavIcon::Search => {
            p.circle_stroke(at(0.41, 0.41), rect.width() * 0.28, stroke);
            line(&[(0.63, 0.63), (0.91, 0.91)]);
        }
        NavIcon::Filters => {
            for (y, knob) in [(0.22, 0.65), (0.5, 0.35), (0.78, 0.6)] {
                line(&[(0.1, y), (0.9, y)]);
                p.circle_filled(at(knob, y), rect.width() * 0.07, color);
            }
        }
        NavIcon::Back => {
            line(&[(0.66, 0.15), (0.3, 0.5), (0.66, 0.85)]);
        }
        NavIcon::Maintenance => {
            // Escudo com marca de verificação.
            line(&[
                (0.5, 0.12),
                (0.82, 0.26),
                (0.82, 0.5),
                (0.5, 0.88),
                (0.18, 0.5),
                (0.18, 0.26),
                (0.5, 0.12),
            ]);
            line(&[(0.35, 0.5), (0.46, 0.62), (0.66, 0.4)]);
        }
        NavIcon::Queue => {
            // Lista com sinal de mais, para a fila de ações.
            for (y, end) in [(0.28, 0.88), (0.52, 0.88), (0.76, 0.58)] {
                line(&[(0.12, y), (end, y)]);
            }
            line(&[(0.76, 0.64), (0.76, 0.88)]);
            line(&[(0.64, 0.76), (0.88, 0.76)]);
        }
        NavIcon::ExternalLink => {
            // Caixa aberta no canto com a seta saindo.
            line(&[
                (0.6, 0.16),
                (0.16, 0.16),
                (0.16, 0.84),
                (0.84, 0.84),
                (0.84, 0.4),
            ]);
            line(&[(0.46, 0.54), (0.86, 0.14)]);
            line(&[(0.6, 0.12), (0.88, 0.12), (0.88, 0.4)]);
        }
        NavIcon::News => {
            // Jornal com manchete e duas linhas de texto.
            p.rect_stroke(
                Rect::from_min_max(at(0.12, 0.2), at(0.88, 0.8)),
                1,
                stroke,
                egui::StrokeKind::Inside,
            );
            p.rect_filled(Rect::from_min_max(at(0.24, 0.32), at(0.76, 0.42)), 1, color);
            line(&[(0.24, 0.56), (0.76, 0.56)]);
            line(&[(0.24, 0.68), (0.6, 0.68)]);
        }
        NavIcon::Trash => {
            // Lixeira com tampa e duas nervuras.
            line(&[(0.12, 0.26), (0.88, 0.26)]);
            line(&[(0.4, 0.26), (0.4, 0.15), (0.6, 0.15), (0.6, 0.26)]);
            line(&[(0.22, 0.26), (0.3, 0.88), (0.7, 0.88), (0.78, 0.26)]);
            line(&[(0.42, 0.42), (0.45, 0.74)]);
            line(&[(0.58, 0.42), (0.55, 0.74)]);
        }
        NavIcon::Package => {
            // Caixa isométrica: silhueta hexagonal e as três arestas internas.
            line(&[
                (0.5, 0.08),
                (0.9, 0.31),
                (0.9, 0.69),
                (0.5, 0.92),
                (0.1, 0.69),
                (0.1, 0.31),
                (0.5, 0.08),
            ]);
            line(&[(0.5, 0.5), (0.5, 0.08)]);
            line(&[(0.5, 0.5), (0.9, 0.69)]);
            line(&[(0.5, 0.5), (0.1, 0.69)]);
        }
        NavIcon::Archive => {
            // Caixa de armazenamento: tampa em cima, corpo e puxador no meio.
            p.rect_stroke(
                Rect::from_min_max(at(0.1, 0.2), at(0.9, 0.38)),
                2,
                stroke,
                egui::StrokeKind::Inside,
            );
            p.rect_stroke(
                Rect::from_min_max(at(0.17, 0.38), at(0.83, 0.85)),
                1,
                stroke,
                egui::StrokeKind::Inside,
            );
            line(&[(0.38, 0.56), (0.62, 0.56)]);
        }
        NavIcon::Document => {
            // Página com o canto dobrado e duas linhas de texto.
            line(&[
                (0.22, 0.1),
                (0.62, 0.1),
                (0.78, 0.28),
                (0.78, 0.9),
                (0.22, 0.9),
                (0.22, 0.1),
            ]);
            line(&[(0.62, 0.1), (0.62, 0.28), (0.78, 0.28)]);
            line(&[(0.33, 0.5), (0.67, 0.5)]);
            line(&[(0.33, 0.66), (0.56, 0.66)]);
        }
        NavIcon::Clock => {
            // Relógio com os ponteiros em 12 e em 3.
            p.circle_stroke(at(0.5, 0.5), rect.width() * 0.4, stroke);
            line(&[(0.5, 0.5), (0.5, 0.24)]);
            line(&[(0.5, 0.5), (0.74, 0.5)]);
        }
        NavIcon::Copy => {
            // Duas folhas sobrepostas, a de trás deslocada para cima e à esquerda.
            line(&[(0.62, 0.12), (0.12, 0.12), (0.12, 0.62)]);
            p.rect_stroke(
                Rect::from_min_max(at(0.3, 0.3), at(0.88, 0.88)),
                2,
                stroke,
                egui::StrokeKind::Inside,
            );
        }
        NavIcon::Close => {
            line(&[(0.28, 0.28), (0.72, 0.72)]);
            line(&[(0.72, 0.28), (0.28, 0.72)]);
        }
        NavIcon::Plus => {
            line(&[(0.5, 0.24), (0.5, 0.76)]);
            line(&[(0.24, 0.5), (0.76, 0.5)]);
        }
        NavIcon::Minus => {
            line(&[(0.24, 0.5), (0.76, 0.5)]);
        }
        NavIcon::ArrowUp => {
            line(&[(0.5, 0.84), (0.5, 0.18)]);
            line(&[(0.26, 0.42), (0.5, 0.18), (0.74, 0.42)]);
        }
        NavIcon::Chevron => {
            line(&[(0.38, 0.2), (0.66, 0.5), (0.38, 0.8)]);
        }
    }
}

/// Chevron de 16 px que gira de 0 (apontando à direita) a 1 (para baixo).
#[allow(dead_code)] // Usado pelos cartões de Manutenção e Notícias.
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
            (NavIcon::Check, 1),
            (NavIcon::Appearance, 2),
            (NavIcon::Maintenance, 2),
            (NavIcon::Queue, 5),
            (NavIcon::ExternalLink, 3),
            (NavIcon::News, 4),
            (NavIcon::Trash, 5),
            (NavIcon::Package, 4),
            (NavIcon::Archive, 3),
            (NavIcon::Document, 4),
            (NavIcon::Clock, 3),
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
    fn card_frame_keeps_the_shared_card_geometry() {
        let ctx = egui::Context::default();
        install(&ctx);
        for preference in [egui::ThemePreference::Light, egui::ThemePreference::Dark] {
            set_theme(&ctx, preference, false).unwrap();
            let frame = card_frame(&ctx);
            assert_eq!(frame.fill, palette(&ctx).card);
            assert_eq!(frame.corner_radius, egui::CornerRadius::same(12));
            assert_eq!(frame.inner_margin, egui::Margin::symmetric(16, 14));
        }
    }

    #[test]
    fn tag_sets_state_without_offering_click() {
        let ctx = egui::Context::default();
        install(&ctx);
        for kind in [Notice::Info, Notice::Warning, Notice::Error] {
            let mut initial = ctx.run_ui(egui::RawInput::default(), |ui| {
                let response = tag(ui, "NOVO", kind);
                assert_eq!(response.rect.height(), 20.0);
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
    fn pill_toggle_matches_pill_height_and_respects_enabled_state() {
        let ctx = egui::Context::default();
        install(&ctx);
        let mut rect = Rect::NOTHING;
        let mut initial = ctx.run_ui(egui::RawInput::default(), |ui| {
            rect = pill_toggle(ui, "Na fila", true, true, 0.0).rect;
        });
        initial.textures_delta.clear();
        assert_eq!(rect.height(), 28.0);
        assert!(click_first(&ctx, |ui| pill_toggle(
            ui, "Na fila", true, false, 0.0
        )));
        assert!(!click_first(&ctx, |ui| pill_toggle(
            ui, "Na fila", false, false, 0.0
        )));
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
    fn aligned_and_outlined_tags_and_neutral_chips_keep_non_click_geometry() {
        let ctx = egui::Context::default();
        install(&ctx);
        let mut initial = ctx.run_ui(egui::RawInput::default(), |ui| {
            let aligned = aligned_tag(ui, "pacnew", Notice::Warning, 68.0);
            assert!(aligned.rect.width() >= 68.0);
            assert_eq!(aligned.rect.height(), 20.0);
            assert!(!aligned.sense.senses_click());
            let outlined = outlined_tag(ui, "Órfão", Notice::Warning);
            assert_eq!(outlined.rect.height(), 20.0);
            assert!(!outlined.sense.senses_click());
            let chip_req = neutral_chip(ui, "darktable", false);
            assert_eq!(chip_req.rect.height(), 24.0);
            assert!(!chip_req.sense.senses_click());
            let chip_dep = neutral_chip(ui, "glibc", true);
            assert_eq!(chip_dep.rect.height(), 22.0);
            assert!(!chip_dep.sense.senses_click());
        });
        initial.textures_delta.clear();
    }

    /// Resultado de um frame do cartão de divulgação nos testes.
    struct CardRun {
        height: f32,
        header: Rect,
        toggled: bool,
        bodies: usize,
    }

    fn run_card(
        ctx: &egui::Context,
        id: egui::Id,
        open: bool,
        expandable: bool,
        time: f64,
        events: Vec<egui::Event>,
    ) -> CardRun {
        let mut run = CardRun {
            height: 0.0,
            header: Rect::NOTHING,
            toggled: false,
            bodies: 0,
        };
        let mut output = ctx.run_ui(
            egui::RawInput {
                time: Some(time),
                screen_rect: Some(Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(640.0, 640.0),
                )),
                events,
                ..Default::default()
            },
            |ui| {
                let mut card = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_size(
                    egui::pos2(20.0, 20.0),
                    egui::vec2(560.0, 560.0),
                )));
                let mut bodies = 0;
                let disclosure = disclosure_card(
                    &mut card,
                    id,
                    "Pacotes órfãos",
                    open,
                    expandable,
                    |ui| {
                        icon_tile(ui, NavIcon::Package, Tint::Orange, 32.0);
                        ui.vertical(|ui| {
                            ui.add(
                                egui::Label::new(heading("Pacotes órfãos", 14.0)).selectable(false),
                            );
                            ui.add(
                                egui::Label::new(
                                    RichText::new("Dependências sem dono")
                                        .size(12.5)
                                        .color(palette(ui.ctx()).secondary),
                                )
                                .selectable(false),
                            );
                        });
                    },
                    |ui| {
                        bodies += 1;
                        ui.label("três pacotes órfãos");
                    },
                );
                run.header = disclosure.header.rect;
                run.toggled = disclosure.toggled;
                run.height = card.min_rect().height();
                run.bodies = bodies;
            },
        );
        output.textures_delta.clear();
        run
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
    fn disclosure_card_grows_when_it_opens_and_shrinks_when_it_closes() {
        let ctx = egui::Context::default();
        install(&ctx);
        let id = egui::Id::new("disclosure_height");
        let mut time = 0.0;
        let collapsed = run_card(&ctx, id, false, true, time, vec![]);
        assert!(collapsed.header.height() >= 60.0);
        assert_eq!(collapsed.bodies, 0);
        for _ in 0..6 {
            time += 0.05;
            run_card(&ctx, id, true, true, time, vec![]);
        }
        let expanded = run_card(&ctx, id, true, true, time + 0.4, vec![]);
        assert!(
            collapsed.height < expanded.height,
            "{} < {}",
            collapsed.height,
            expanded.height
        );
        assert!(expanded.bodies >= 1);
        time += 0.45;
        run_card(&ctx, id, false, true, time, vec![]);
        let reclosed = run_card(&ctx, id, false, true, time + 0.6, vec![]);
        assert!((reclosed.height - collapsed.height).abs() < 0.5);
    }

    #[test]
    fn disclosure_header_click_reports_the_toggle() {
        let ctx = egui::Context::default();
        install(&ctx);
        let id = egui::Id::new("disclosure_click");
        let first = run_card(&ctx, id, false, true, 0.0, vec![]);
        let pos = first.header.center();
        let mut time = 0.0;
        let mut toggles = Vec::new();
        for events in click_events(pos) {
            time += 0.02;
            toggles.push(run_card(&ctx, id, false, true, time, events).toggled);
        }
        assert_eq!(toggles, vec![false, false, true]);
    }

    #[test]
    fn fixed_disclosure_never_toggles_and_skips_the_body() {
        let ctx = egui::Context::default();
        install(&ctx);
        let id = egui::Id::new("disclosure_fixed");
        let first = run_card(&ctx, id, false, false, 0.0, vec![]);
        let pos = first.header.center();
        let mut time = 0.0;
        for events in click_events(pos) {
            time += 0.02;
            let run = run_card(&ctx, id, false, false, time, events);
            assert!(!run.toggled);
            assert_eq!(run.bodies, 0);
            assert_eq!(run.height, first.height);
        }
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
        assert_eq!(rect.height(), 28.0);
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
