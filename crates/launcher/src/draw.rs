//! Small, flat controls and the two inks of Rubrix.
use egui::*;
use std::sync::Arc;
pub const INK: Color32 = Color32::from_rgb(27, 25, 24);
pub const BAR: Color32 = Color32::from_rgb(34, 31, 29);
pub const PAPER: Color32 = Color32::from_rgb(246, 241, 231);
pub const QUIET: Color32 = Color32::from_rgb(187, 179, 168);
pub const LINE: Color32 = Color32::from_rgb(68, 62, 58);
pub const RED: Color32 = Color32::from_rgb(226, 69, 43);
pub const HOT: Color32 = Color32::from_rgb(255, 118, 87);
pub const ROSE: Color32 = Color32::from_rgb(255, 173, 164);
pub const FAINT: Color32 = Color32::from_rgb(149, 140, 130);
pub fn font(size: f32, bold: bool) -> FontId {
    FontId::new(size, if bold { FontFamily::Name("strong".into()) } else { FontFamily::Proportional })
}
pub fn context() -> Context {
    let ctx = Context::default();
    let mut fonts = FontDefinitions::empty();
    for (name, weight) in [("book", 450.), ("strong", 730.)] {
        let mut tweak = FontTweak::default();
        tweak.coords.push(b"wght", weight);
        fonts.font_data.insert(
            name.into(),
            Arc::new(FontData::from_static(include_bytes!("../art/HankenGrotesk.ttf")).tweak(tweak)),
        );
        fonts.families.insert(FontFamily::Name(name.into()), vec![name.into()]);
    }
    for family in [FontFamily::Proportional, FontFamily::Monospace] {
        fonts.families.insert(family, vec!["book".into()]);
    }
    ctx.set_fonts(fonts);
    panels::letters::install(&ctx);
    ctx.set_theme(Theme::Dark);
    ctx.all_styles_mut(|s| {
        s.override_text_style = Some(TextStyle::Body);
        s.text_styles.insert(TextStyle::Body, font(16., false));
        s.visuals.override_text_color = Some(PAPER);
        s.visuals.selection.bg_fill = Color32::from_rgb(119, 56, 41);
        s.visuals.selection.stroke = Stroke::new(1.5, HOT);
        s.visuals.extreme_bg_color = Color32::from_rgb(19, 17, 16);
        s.visuals.widgets.inactive.bg_stroke = Stroke::new(1., LINE);
        s.visuals.widgets.hovered.bg_stroke = Stroke::new(1., QUIET);
        s.visuals.widgets.active.bg_stroke = Stroke::new(1., HOT);
    });
    ctx
}
pub fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::from_min_size(pos2(x, y), vec2(w, h))
}
pub fn text(ui: &Ui, x: f32, y: f32, s: &str, size: f32, bold: bool, color: Color32) -> Rect {
    ui.painter().text(pos2(x, y), Align2::LEFT_TOP, s, font(size, bold), color)
}
pub fn line(ui: &Ui, x: f32, y: f32, w: f32) {
    ui.painter().hline(x..=x + w, y, Stroke::new(1., LINE));
}
pub fn label(ui: &Ui, place: Rect, s: &str, size: f32, bold: bool, color: Color32) {
    let mut job = text::LayoutJob::simple(s.to_owned(), font(size, bold), color, place.width());
    job.wrap.max_rows = 1;
    let galley = ui.painter().layout_job(job);
    ui.painter().galley(pos2(place.left(), place.center().y - galley.size().y * 0.5), galley, color);
}
pub fn prose(ui: &Ui, place: Rect, s: &str, color: Color32) {
    let mut job = text::LayoutJob::simple(s.to_owned(), font(16., false), color, place.width());
    job.wrap.max_rows = (place.height() / 20.).floor().max(1.) as usize;
    ui.painter().galley(place.min, ui.painter().layout_job(job), color);
}
pub fn field(ui: &mut Ui, area: Rect, s: &mut String, hint: &str) -> Response {
    let edit = TextEdit::singleline(s)
        .hint_text(RichText::new(hint).color(FAINT))
        .margin(Margin::symmetric(12, 9))
        .font(font(16., false))
        .char_limit(2048)
        .desired_width(area.width());
    ui.put(area, edit)
}
fn poly(ui: &Ui, pts: &[Pos2], c: Color32) {
    ui.painter().add(Shape::convex_polygon(pts.to_vec(), c, Stroke::NONE));
}
pub fn mark(ui: &Ui, x: f32, y: f32, h: f32) {
    let at = |a: f32, b: f32| pos2(x + (a - 62.) * h / 208., y + (b - 16.) * h / 208.);
    ui.painter().rect_filled(Rect::from_two_pos(at(62., 16.), at(178., 132.)), 0., RED);
    // One mesh, so smoothing cannot leave dark seams between triangles.
    let mut mesh = egui::Mesh::default();
    for (a, b) in [(63., 144.), (177., 144.), (159., 178.), (144., 168.), (114., 224.), (104., 188.), (90., 201.)] {
        mesh.colored_vertex(at(a, b), PAPER);
    }
    mesh.indices.extend([0, 1, 3, 1, 2, 3, 0, 3, 5, 0, 5, 6, 3, 4, 5]);
    ui.painter().add(Shape::mesh(mesh));
}
pub fn icon(ui: &Ui, kind: &str, c: Pos2, color: Color32) {
    let p = ui.painter();
    let s = Stroke::new(1.65, color);
    let at = |x: f32, y: f32| c + vec2(x, y);
    let path = |pts: &[(f32, f32)]| {
        p.add(Shape::line(pts.iter().map(|&(x, y)| at(x, y)).collect(), s));
    };
    match kind {
        "add" => {
            path(&[(-7., 0.), (7., 0.)]);
            path(&[(0., -7.), (0., 7.)]);
        }
        "play" => poly(ui, &[at(-5., -7.), at(7., 0.), at(-5., 7.)], color),
        "network" => {
            for (x, y) in [(0., -6.), (-7., 6.), (7., 6.)] {
                p.circle_stroke(at(x, y), 2.6, s);
            }
            path(&[(0., -3.), (0., 0.), (-7., 0.), (-7., 3.)]);
            path(&[(0., 0.), (7., 0.), (7., 3.)]);
        }
        "library" => {
            for x in [-7., -2.] {
                path(&[(x, -7.), (x, 7.)]);
            }
            path(&[(3., -6.), (7., 7.)]);
        }
        "settings" => {
            for (y, x) in [(-5., 3.), (4., -3.)] {
                path(&[(-8., y), (x - 3., y)]);
                path(&[(x + 3., y), (8., y)]);
                p.circle_stroke(at(x, y), 2.6, s);
            }
        }
        "down" => {
            path(&[(0., -8.), (0., 4.)]);
            path(&[(-5., -1.), (0., 4.), (5., -1.)]);
            path(&[(-7., 8.), (7., 8.)]);
        }
        "folder" => path(&[(-9., 6.), (-9., -7.), (-3., -7.), (0., -4.), (9., -4.), (9., 6.), (-9., 6.)]),
        "link" => {
            path(&[(-1., -5.), (2., -8.), (6., -8.), (8., -6.), (8., -2.), (5., 1.)]);
            path(&[(1., 5.), (-2., 8.), (-6., 8.), (-8., 6.), (-8., 2.), (-5., -1.)]);
            path(&[(-4., 4.), (4., -4.)]);
        }
        "back" => path(&[(3., -6.), (-3., 0.), (3., 6.)]),
        "check" => path(&[(-7., 0.), (-2., 5.), (7., -6.)]),
        "arrow" => path(&[(-3., -6.), (3., 0.), (-3., 6.)]),
        _ => {}
    }
}
#[derive(Clone, Copy, PartialEq)]
pub enum Style {
    Primary,
    Outline,
    Bare,
    Tab(bool),
}
impl crate::App {
    pub(crate) fn button(&mut self, ui: &mut Ui, area: Rect, name: &str, glyph: &str, style: Style) -> bool {
        let r = ui.interact(area, ui.scope_id().with(name), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
        self.hits.insert(name.to_owned(), area);
        let hover = r.hovered() || r.has_focus();
        let pressed = r.is_pointer_button_down_on();
        let active = matches!(style, Style::Tab(true));
        let color = if style == Style::Primary {
            Color32::WHITE
        } else if hover || active || style == Style::Outline {
            PAPER
        } else {
            QUIET
        };
        if style == Style::Primary {
            ui.painter().rect_filled(
                area,
                6.,
                if pressed {
                    Color32::from_rgb(178, 55, 33)
                } else if hover {
                    Color32::from_rgb(239, 82, 52)
                } else {
                    RED
                },
            );
        } else if style == Style::Outline {
            if hover {
                ui.painter().rect_filled(area, 6., Color32::from_rgb(55, 49, 45));
            }
            ui.painter().rect_stroke(
                area,
                6.,
                Stroke::new(1., if hover { QUIET } else { Color32::from_rgb(92, 83, 77) }),
                StrokeKind::Inside,
            );
        }
        let size = if area.height() >= 45. { 17. } else { 15. };
        let galley = ui.painter().layout_no_wrap(name.into(), font(size, style != Style::Bare), color);
        let offset = if glyph.is_empty() { 0. } else { 28. };
        let x = area.center().x - (galley.size().x + offset) * 0.5;
        let y = area.center().y + if pressed { 1. } else { 0. };
        icon(ui, glyph, pos2(x + 9., y), if active { HOT } else { color });
        ui.painter().galley(pos2(x + offset, y - galley.size().y * 0.5), galley, color);
        if active {
            ui.painter().rect_filled(rect(x, area.bottom() - 3., area.width() - 2. * (x - area.left()), 3.), 0., RED);
        }
        if r.has_focus() {
            ui.painter().rect_stroke(area.expand(2.), 5., Stroke::new(1., PAPER), StrokeKind::Outside);
        }
        r.clicked()
    }
}
/// An empty slot in the library. One loose red cube above a cut paper landscape.
pub fn island(ui: &Ui, area: Rect) {
    let scale = (area.width() / 530.).min(area.height() / 400.);
    let at = |x: f32, y: f32| area.center() + vec2(x - 265., y - 200.) * scale;
    let rgb = |v: u32| Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8);
    let cube = |x: f32, y: f32, w: f32, h: f32, colors: [u32; 3]| {
        let a = at(x - w, y);
        let b = at(x, y + w * 0.5);
        let c = at(x + w, y);
        let d = at(x, y - w * 0.5);
        let step = vec2(0., h * scale);
        poly(ui, &[a, b, b + step, a + step], rgb(colors[1]));
        poly(ui, &[b, c, c + step, b + step], rgb(colors[2]));
        poly(ui, &[a, b, c, d], rgb(colors[0]));
    };
    for i in -3..=3 {
        for sign in [-1., 1.] {
            let x = i as f32 * 68.;
            ui.painter().line_segment(
                [at(265. + x - 120., 285. + sign * 60.), at(265. + x + 120., 285. - sign * 60.)],
                Stroke::new(1., rgb(0x393430)),
            );
        }
    }
    let sand = [0xf2e5cb, 0xb7a58d, 0x897765];
    let clay = [0x8e7967, 0x665549, 0x493e37];
    let rock = [0x534b44, 0x3c3530, 0x302a27];
    cube(265., 243., 170., 40., rock);
    for (x, y, h, c) in [
        (265., 151., 38., clay),
        (181., 174., 61., sand),
        (349., 191., 44., clay),
        (97., 220., 57., clay),
        (265., 245., 32., sand),
        (433., 199., 78., sand),
        (181., 277., 42., clay),
        (349., 262., 57., sand),
        (265., 324., 37., clay),
    ] {
        cube(x, y, 41., h, c);
    }
    for (x, y, w) in [(105., 145., 17.), (394., 88., 11.), (457., 146., 7.), (148., 100., 5.)] {
        cube(x, y, w, w, sand);
    }
    for x in [222., 308.] {
        for y in (135..220).step_by(10) {
            ui.painter().line_segment([at(x, y as f32), at(x, y as f32 + 4.)], Stroke::new(1., FAINT));
        }
    }
    cube(265., 75., 57., 60., [0xff7651, 0xe2452b, 0xa9311d]);
}
