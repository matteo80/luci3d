//! Aspetto dell'interfaccia: palette, caratteri, spaziature e piccoli elementi comuni
//! (intestazioni di sezione, riquadri). "Classico" è l'aspetto originale, invariato.

use egui::{Color32, FontData, FontDefinitions, FontFamily, FontId, RichText, Stroke, TextStyle};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::Arc;

pub use egui_phosphor::regular as icon;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Theme {
    Classic,
    Studio,
    Stage,
    Ocean,
    Club,
}

impl Theme {
    pub fn from_name(s: &str) -> Option<Self> {
        match s.trim().to_lowercase().as_str() {
            "classico" | "classic" => Some(Self::Classic),
            "studio" => Some(Self::Studio),
            "palco" | "stage" => Some(Self::Stage),
            "oceano" | "ocean" => Some(Self::Ocean),
            "club" => Some(Self::Club),
            _ => None,
        }
    }
    pub const ALL: [Theme; 5] = [Theme::Studio, Theme::Stage, Theme::Ocean, Theme::Club, Theme::Classic];
    pub fn name(self) -> &'static str {
        match self {
            Theme::Classic => "classico",
            Theme::Studio => "studio",
            Theme::Stage => "palco",
            Theme::Ocean => "oceano",
            Theme::Club => "club",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Theme::Studio => "Studio (grafite e blu)",
            Theme::Stage => "Palco (nero e ambra)",
            Theme::Ocean => "Oceano (blu notte e turchese)",
            Theme::Club => "Club (viola e magenta)",
            Theme::Classic => "Classico (come le prime versioni)",
        }
    }
    pub fn modern(self) -> bool {
        self != Self::Classic
    }
}

/// Colori usati anche dai pannelli disegnati a mano (timeline, trasporto)
pub struct Palette {
    pub panel: Color32,
    pub card: Color32,
    pub sunken: Color32,
    pub line: Color32,
    pub text: Color32,
    pub dim: Color32,
    pub accent: Color32,
    pub ok: Color32,
    pub warn: Color32,
    pub playhead: Color32,
    pub tl_bg: Color32,
    pub tl_ruler: Color32,
    pub tl_lane: Color32,
    pub tl_bar: Color32,
    pub tl_beat: Color32,
    pub tl_sub: Color32,
    pub tl_ruler_text: Color32,
    pub wave: Color32,
    pub section: Color32,
}

const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

const CLASSIC: Palette = Palette {
    panel: rgb(27, 27, 27),
    card: rgb(27, 27, 27),
    sunken: rgb(10, 10, 10),
    line: rgb(70, 70, 70),
    text: rgb(210, 210, 210),
    dim: rgb(140, 140, 140),
    accent: rgb(90, 170, 255),
    ok: rgb(110, 220, 130),
    warn: rgb(240, 180, 80),
    playhead: rgb(255, 80, 60),
    tl_bg: rgb(24, 24, 24),
    tl_ruler: rgb(40, 40, 40),
    tl_lane: rgb(30, 30, 30),
    tl_bar: rgb(80, 80, 80),
    tl_beat: rgb(48, 48, 48),
    tl_sub: rgb(36, 36, 36),
    tl_ruler_text: rgb(210, 210, 210),
    wave: rgb(90, 160, 220),
    section: rgb(240, 200, 90),
};

const STUDIO: Palette = Palette {
    panel: rgb(30, 32, 37),
    card: rgb(38, 41, 47),
    sunken: rgb(21, 23, 26),
    line: rgb(52, 56, 64),
    text: rgb(228, 230, 235),
    dim: rgb(139, 145, 156),
    accent: rgb(76, 155, 255),
    ok: rgb(88, 214, 141),
    warn: rgb(245, 182, 66),
    playhead: rgb(255, 92, 92),
    tl_bg: rgb(23, 25, 29),
    tl_ruler: rgb(34, 37, 42),
    tl_lane: rgb(27, 29, 34),
    tl_bar: rgb(70, 76, 86),
    tl_beat: rgb(42, 45, 52),
    tl_sub: rgb(33, 36, 41),
    tl_ruler_text: rgb(180, 186, 196),
    wave: rgb(76, 155, 255),
    section: rgb(245, 182, 66),
};

const STAGE: Palette = Palette {
    panel: rgb(20, 20, 21),
    card: rgb(29, 29, 31),
    sunken: rgb(11, 11, 12),
    line: rgb(45, 45, 48),
    text: rgb(236, 236, 236),
    dim: rgb(143, 143, 146),
    accent: rgb(255, 176, 32),
    ok: rgb(120, 220, 120),
    warn: rgb(255, 176, 32),
    playhead: rgb(255, 70, 70),
    tl_bg: rgb(14, 14, 15),
    tl_ruler: rgb(26, 26, 28),
    tl_lane: rgb(19, 19, 20),
    tl_bar: rgb(72, 72, 76),
    tl_beat: rgb(38, 38, 40),
    tl_sub: rgb(28, 28, 30),
    tl_ruler_text: rgb(190, 190, 194),
    wave: rgb(230, 160, 40),
    section: rgb(120, 200, 255),
};

const OCEAN: Palette = Palette {
    panel: rgb(16, 24, 36),
    card: rgb(22, 33, 48),
    sunken: rgb(10, 16, 25),
    line: rgb(36, 52, 72),
    text: rgb(225, 234, 242),
    dim: rgb(128, 148, 170),
    accent: rgb(38, 198, 190),
    ok: rgb(90, 220, 150),
    warn: rgb(245, 185, 70),
    playhead: rgb(255, 96, 96),
    tl_bg: rgb(11, 18, 28),
    tl_ruler: rgb(21, 31, 45),
    tl_lane: rgb(15, 23, 34),
    tl_bar: rgb(58, 80, 104),
    tl_beat: rgb(30, 43, 60),
    tl_sub: rgb(22, 32, 46),
    tl_ruler_text: rgb(170, 190, 210),
    wave: rgb(38, 198, 190),
    section: rgb(245, 185, 70),
};

const CLUB: Palette = Palette {
    panel: rgb(25, 19, 34),
    card: rgb(34, 26, 46),
    sunken: rgb(16, 12, 23),
    line: rgb(56, 43, 74),
    text: rgb(236, 230, 244),
    dim: rgb(150, 136, 170),
    accent: rgb(230, 70, 190),
    ok: rgb(110, 225, 160),
    warn: rgb(250, 190, 80),
    playhead: rgb(255, 220, 80),
    tl_bg: rgb(17, 13, 24),
    tl_ruler: rgb(31, 24, 42),
    tl_lane: rgb(22, 17, 31),
    tl_bar: rgb(78, 60, 100),
    tl_beat: rgb(42, 32, 56),
    tl_sub: rgb(31, 24, 42),
    tl_ruler_text: rgb(200, 186, 220),
    wave: rgb(160, 110, 255),
    section: rgb(255, 210, 90),
};

static THEME: AtomicU8 = AtomicU8::new(1);

/// Tema in uso
pub fn theme() -> Theme {
    match THEME.load(Ordering::Relaxed) {
        0 => Theme::Classic,
        2 => Theme::Stage,
        3 => Theme::Ocean,
        4 => Theme::Club,
        _ => Theme::Studio,
    }
}

/// Cambia tema (poi serve `apply`)
pub fn set(t: Theme) {
    let v = match t {
        Theme::Classic => 0,
        Theme::Studio => 1,
        Theme::Stage => 2,
        Theme::Ocean => 3,
        Theme::Club => 4,
    };
    THEME.store(v, Ordering::Relaxed);
}

pub fn pal() -> &'static Palette {
    match theme() {
        Theme::Classic => &CLASSIC,
        Theme::Studio => &STUDIO,
        Theme::Stage => &STAGE,
        Theme::Ocean => &OCEAN,
        Theme::Club => &CLUB,
    }
}

pub fn semibold() -> FontFamily {
    FontFamily::Name("semibold".into())
}

pub fn icons() -> FontFamily {
    FontFamily::Name("icons".into())
}

/// Un'icona da sola
pub fn ico(ic: &str, size: f32, color: Color32) -> RichText {
    RichText::new(ic).family(icons()).size(size).color(color)
}

pub fn apply(ctx: &egui::Context) {
    let t = theme();
    let p = pal();

    // Caratteri. Le famiglie "semibold" e "icons" esistono sempre, così cambiare tema non lascia
    // mai il programma senza un carattere che il codice usa. Inter (OFL) solo nei temi moderni.
    let mut fonts = FontDefinitions::default();
    if t.modern() {
        fonts.font_data.insert("inter".into(), Arc::new(FontData::from_static(include_bytes!("../../assets/fonts/Inter-Regular.ttf"))));
        fonts.font_data.insert("inter-sb".into(), Arc::new(FontData::from_static(include_bytes!("../../assets/fonts/Inter-SemiBold.ttf"))));
        fonts.families.get_mut(&FontFamily::Proportional).unwrap().insert(0, "inter".into());
        let mut sb = vec!["inter-sb".to_string()];
        sb.extend(fonts.families[&FontFamily::Proportional].iter().skip(1).cloned());
        fonts.families.insert(semibold(), sb);
    } else {
        let prop = fonts.families[&FontFamily::Proportional].clone();
        fonts.families.insert(semibold(), prop);
    }
    // Icone Phosphor: dopo il testo (il carattere delle icone ha anche lettere vuote) e in una
    // famiglia tutta loro per le icone da sole (Inter ha glifi propri in alcuni codici privati)
    fonts.font_data.insert("phosphor".into(), Arc::new(egui_phosphor::Variant::Regular.font_data()));
    for fam in [FontFamily::Proportional, semibold()] {
        if let Some(f) = fonts.families.get_mut(&fam) {
            f.insert(1, "phosphor".into());
        }
    }
    fonts.families.insert(icons(), vec!["phosphor".into()]);
    ctx.set_fonts(fonts);

    if !t.modern() {
        ctx.set_style(egui::Style::default());
        return;
    }

    ctx.style_mut(|s| {
        s.text_styles = [
            (TextStyle::Small, FontId::proportional(11.5)),
            (TextStyle::Body, FontId::proportional(13.5)),
            (TextStyle::Button, FontId::proportional(13.5)),
            (TextStyle::Heading, FontId::new(15.5, semibold())),
            (TextStyle::Monospace, FontId::monospace(13.0)),
        ]
        .into();
        let sp = &mut s.spacing;
        sp.item_spacing = egui::vec2(8.0, 6.0);
        sp.button_padding = egui::vec2(9.0, 4.0);
        sp.interact_size.y = 24.0;
        sp.menu_margin = egui::Margin::same(8);
        sp.window_margin = egui::Margin::same(12);
        sp.indent = 16.0;

        let v = &mut s.visuals;
        *v = egui::Visuals::dark();
        v.panel_fill = p.panel;
        v.window_fill = p.card;
        v.extreme_bg_color = p.sunken;
        v.faint_bg_color = p.card;
        v.code_bg_color = p.sunken;
        v.hyperlink_color = p.accent;
        v.warn_fg_color = p.warn;
        v.window_stroke = Stroke::new(1.0_f32, p.line);
        v.window_corner_radius = egui::CornerRadius::same(10);
        v.menu_corner_radius = egui::CornerRadius::same(8);
        v.window_shadow = egui::Shadow { offset: [0, 6], blur: 18, spread: 0, color: Color32::from_black_alpha(110) };
        v.popup_shadow = egui::Shadow { offset: [0, 4], blur: 12, spread: 0, color: Color32::from_black_alpha(100) };
        v.selection.bg_fill = p.accent.linear_multiply(0.55);
        v.selection.stroke = Stroke::new(1.0_f32, p.text);
        v.slider_trailing_fill = true;
        v.handle_shape = egui::style::HandleShape::Circle;

        let r = egui::CornerRadius::same(6);
        let lift = |c: Color32, d: u8| Color32::from_rgb(c.r().saturating_add(d), c.g().saturating_add(d), c.b().saturating_add(d));
        let w = &mut v.widgets;
        w.noninteractive.bg_fill = p.card;
        w.noninteractive.weak_bg_fill = p.card;
        w.noninteractive.bg_stroke = Stroke::new(1.0_f32, p.line);
        w.noninteractive.fg_stroke = Stroke::new(1.0_f32, p.text);
        w.noninteractive.corner_radius = r;
        w.inactive.bg_fill = lift(p.card, 10);
        w.inactive.weak_bg_fill = lift(p.card, 10);
        w.inactive.bg_stroke = Stroke::new(1.0_f32, lift(p.line, 6));
        w.inactive.fg_stroke = Stroke::new(1.0_f32, p.text);
        w.inactive.corner_radius = r;
        w.hovered.bg_fill = lift(p.card, 22);
        w.hovered.weak_bg_fill = lift(p.card, 22);
        w.hovered.bg_stroke = Stroke::new(1.0_f32, p.accent.linear_multiply(0.7));
        w.hovered.fg_stroke = Stroke::new(1.5_f32, Color32::WHITE);
        w.hovered.corner_radius = r;
        w.active.bg_fill = p.accent.linear_multiply(0.8);
        w.active.weak_bg_fill = p.accent.linear_multiply(0.8);
        w.active.bg_stroke = Stroke::new(1.0_f32, p.accent);
        w.active.fg_stroke = Stroke::new(2.0_f32, Color32::WHITE);
        w.active.corner_radius = r;
        w.open.bg_fill = lift(p.card, 16);
        w.open.weak_bg_fill = lift(p.card, 16);
        w.open.bg_stroke = Stroke::new(1.0_f32, p.accent.linear_multiply(0.6));
        w.open.corner_radius = r;
    });
}

/// Intestazione di un pannello o di una sezione
pub fn section(ui: &mut egui::Ui, ic: &str, title: &str) {
    if !theme().modern() {
        ui.heading(title);
        return;
    }
    let p = pal();
    ui.add_space(2.0);
    ui.horizontal(|ui| {
        ui.label(ico(ic, 16.0, p.accent));
        ui.label(RichText::new(title.to_uppercase()).family(semibold()).size(12.5).color(p.text).extra_letter_spacing(0.8));
    });
    ui.add_space(2.0);
}

/// Riquadro che raggruppa i controlli di una sezione (nel tema classico: nessun riquadro)
pub fn card<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    if !theme().modern() {
        return add(ui);
    }
    let p = pal();
    egui::Frame::new()
        .fill(p.card)
        .stroke(Stroke::new(1.0_f32, p.line))
        .corner_radius(8)
        .inner_margin(egui::Margin::symmetric(12, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner
}

/// Testo con icona davanti (nel tema classico solo il testo)
pub fn with_icon(ic: &str, text: &str) -> String {
    if theme().modern() {
        format!("{ic}  {text}")
    } else {
        text.to_string()
    }
}

/// Separazione tra sezioni: linea nel tema classico, spazio tra i riquadri negli altri
pub fn gap(ui: &mut egui::Ui) {
    if theme().modern() {
        ui.add_space(6.0);
    } else {
        ui.separator();
    }
}

/// Spazio tra due riquadri (nel tema classico nulla)
pub fn space(ui: &mut egui::Ui) {
    if theme().modern() {
        ui.add_space(6.0);
    }
}
