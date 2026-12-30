//! Drawing shared by the kit and the launcher: fonts, colours, and the launcher window itself,
//! so that the kit's live preview is exactly what players get.
use crate::*;
use eframe::egui::{self, pos2, vec2, Align2, Color32, FontFamily, FontId, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Ui, Vec2};

pub const ENTIER: Rect = Rect { min: Pos2::ZERO, max: pos2(1.0, 1.0) };
/// Launcher window
pub const LANCEUR: Vec2 = vec2(960.0, 640.0);
const IMAGE: f32 = 524.0;
const CLAIR: Color32 = Color32::from_rgb(0xf6, 0xf1, 0xe4);

pub fn polices(ctx: &egui::Context) {
    let mut f = egui::FontDefinitions::default();
    let secours = f.families[&FontFamily::Proportional].clone();
    let bricolage: &'static [u8] = include_bytes!("../polices/BricolageGrotesque.ttf");
    let atkinson: &'static [u8] = include_bytes!("../polices/AtkinsonHyperlegibleNext.ttf");
    for (nom, o, poids) in [("titre", bricolage, 800.0), ("demi", bricolage, 600.0), ("texte", atkinson, 400.0), ("fort", atkinson, 700.0)] {
        let mut d = egui::FontData::from_static(o);
        d.tweak.coords = egui::epaint::text::VariationCoords::new([(b"wght", poids), (b"opsz", 40.0)]);
        f.font_data.insert(nom.into(), std::sync::Arc::new(d));
        let mut l = secours.clone();
        l.insert(0, nom.into());
        f.families.insert(FontFamily::Name(nom.into()), l);
    }
    ctx.set_fonts(f);
}

pub fn police(taille: f32, nom: &str) -> FontId {
    FontId::new(taille, FontFamily::Name(nom.into()))
}

pub fn texture(ctx: &egui::Context, nom: &str, o: &[u8]) -> Option<egui::TextureHandle> {
    let i = image::load_from_memory(o).ok()?.to_rgba8();
    Some(ctx.load_texture(nom, egui::ColorImage::from_rgba_unmultiplied([i.width() as usize, i.height() as usize], &i), egui::TextureOptions { mipmap_mode: Some(egui::TextureFilter::Linear), ..egui::TextureOptions::LINEAR }))
}

pub fn icone_fenetre(o: &[u8]) -> egui::IconData {
    let i = image::load_from_memory(o).map(|i| fabrique::carree(&i, 64)).unwrap_or_else(|_| image::RgbaImage::new(64, 64));
    egui::IconData { width: 64, height: 64, rgba: i.into_raw() }
}

/// Part of a picture that covers a shape of this ratio, without stretching.
pub fn couvrir(t: Vec2, r: Vec2) -> Rect {
    let (a, b) = (t.x / t.y, r.x / r.y);
    let s = if a > b { vec2(b / a, 1.0) } else { vec2(1.0, a / b) };
    Rect::from_center_size(pos2(0.5, 0.5), s)
}

pub fn luminance(c: [u8; 3]) -> f32 {
    let l = |v: u8| (v as f32 / 255.0).powf(2.2);
    0.2126 * l(c[0]) + 0.7152 * l(c[1]) + 0.0722 * l(c[2])
}

/// Dark or light text, whichever reads best on this colour.
pub fn encre_sur(c: [u8; 3]) -> Color32 {
    let l = luminance(c);
    if (l + 0.05) / 0.06 > 1.05 / (l + 0.05) { Color32::from_rgb(c[0] / 7, c[1] / 7, c[2] / 7) } else { Color32::WHITE }
}

/// Average colour of a picture, darkened: the launcher's lower band.
pub fn bande(fond: &[u8]) -> [u8; 3] {
    let Ok(i) = image::load_from_memory(fond) else { return [20, 22, 32] };
    let p = i.thumbnail_exact(1, 1).to_rgb8().get_pixel(0, 0).0;
    let k = 26.0 / p.iter().copied().max().unwrap_or(1).max(1) as f32;
    p.map(|v| (v as f32 * k.min(0.5)) as u8 + 7)
}

/// A few usable button colours taken from the picture.
pub fn couleurs(fond: &[u8]) -> Vec<[u8; 3]> {
    let Ok(i) = image::load_from_memory(fond) else { return vec![] };
    let i = i.thumbnail(120, 120).to_rgb8();
    let mut cases: std::collections::BTreeMap<[u8; 3], (f32, [f32; 3])> = Default::default();
    for p in i.pixels() {
        let (h, b) = (*p.0.iter().max().unwrap() as f32, *p.0.iter().min().unwrap() as f32);
        // bright, colourful pixels count more than the wide dull areas
        let poids = (h / 255.0).powi(2) * (0.08 + (h - b) / 255.0);
        let e = cases.entry(p.0.map(|v| v / 40)).or_default();
        e.0 += poids;
        (0..3).for_each(|k| e.1[k] += p.0[k] as f32 * poids);
    }
    let mut l: Vec<_> = cases.values().filter(|c| c.0 > 0.0).map(|c| {
        let m = [0, 1, 2].map(|k| (c.1[k] / c.0) as u8);
        let (h, b) = (*m.iter().max().unwrap() as f32 / 255.0, *m.iter().min().unwrap() as f32 / 255.0);
        (c.0.powf(0.3) * h * h * (0.1 + h - b), m) // a small bright lamp beats a wide dull sky
    }).collect();
    l.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut s: Vec<[u8; 3]> = vec![];
    for (_, c) in l {
        let loin = |a: &[u8; 3]| (0..3).map(|k| (a[k] as i32 - c[k] as i32).pow(2)).sum::<i32>() > 55 * 55;
        if *c.iter().max().unwrap() > 110 && s.iter().all(loin) {
            s.push(c);
        }
        if s.len() == 5 {
            break;
        }
    }
    for c in [[0xff, 0xb9, 0x38], [0xff, 0x5a, 0x36], [0x7f, 0xd6, 0xa4], [0x7d, 0xb7, 0xff], [0xe5, 0x9b, 0xff]] {
        if s.len() < 5 && !s.contains(&c) {
            s.push(c);
        }
    }
    s
}

/// Background when the game has no picture: a calm scene in the button colour with the icon.
pub fn fond_par_defaut(couleur: [u8; 3], icone: &[u8]) -> Vec<u8> {
    let (l, h) = (1280u32, 720u32);
    let mut i = image::RgbImage::from_fn(l, h, |x, y| {
        let (u, v) = (x as f32 / l as f32 - 0.68, y as f32 / h as f32 - 0.44);
        let halo = (1.0 - (u * u * 2.6 + v * v * 1.6).sqrt()).max(0.0).powi(2);
        let n = ((x * 7 + y * 13) % 5) as f32 * 0.4;
        image::Rgb(couleur.map(|c| (12.0 + c as f32 * (0.07 + 0.5 * halo) + n) as u8))
    });
    if let Ok(o) = image::load_from_memory(icone) {
        let o = fabrique::carree(&o, 300);
        for (x, y, p) in o.enumerate_pixels() {
            let q = i.get_pixel_mut((l as f32 * 0.68) as u32 - 150 + x, (h as f32 * 0.44) as u32 - 150 + y);
            let a = p.0[3] as f32 / 255.0;
            q.0 = [0, 1, 2].map(|k| (p.0[k] as f32 * a + q.0[k] as f32 * (1.0 - a)) as u8);
        }
    }
    let mut s = std::io::Cursor::new(vec![]);
    let _ = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut s, 90).encode_image(&i);
    s.into_inner()
}

pub fn assombrir(p: &egui::Painter, r: Rect, reperes: &[(f32, Color32)]) {
    let mut m = egui::Mesh::default();
    for (x, c) in reperes {
        m.colored_vertex(pos2(r.min.x + x * r.width(), r.min.y), *c);
        m.colored_vertex(pos2(r.min.x + x * r.width(), r.max.y), *c);
    }
    for i in 0..reperes.len() as u32 - 1 {
        m.add_triangle(i * 2, i * 2 + 1, i * 2 + 2);
        m.add_triangle(i * 2 + 1, i * 2 + 2, i * 2 + 3);
    }
    p.add(m);
}

pub fn image_ronde(p: &egui::Painter, t: &egui::TextureHandle, r: Rect, rayon: impl Into<egui::CornerRadius>, uv: Rect) {
    p.add(egui::epaint::RectShape::filled(r, rayon, Color32::WHITE).with_texture(t.id(), uv));
}

/// What the launcher shows, whoever draws it.
pub struct Affiche<'a> {
    pub nom: &'a str,
    pub titre_visible: bool,
    pub couleur: [u8; 3],
    pub bande: [u8; 3],
    pub surtitre: String,
    pub notes: String,
    pub ligne: String,
    pub detail: String,
    pub alerte: bool,
    pub bouton: String,
    pub actif: bool,
    pub survol: bool,
    pub progression: Option<f32>,
}

pub fn couleur(c: [u8; 3]) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

/// Places of the launcher's button, in window points.
pub fn place_bouton() -> Rect {
    Rect::from_min_size(pos2(632.0, 544.0), vec2(286.0, 62.0))
}

/// Draws the launcher in `r`, at any size.
pub fn peindre(p: &egui::Painter, r: Rect, fond: &egui::TextureHandle, a: &Affiche) {
    let k = r.width() / LANCEUR.x;
    let q = |x: f32, y: f32| r.min + vec2(x, y) * k;
    let rayon = if k < 0.9 { 12 } else { 0 };
    let bas = couleur(a.bande);
    p.rect_filled(r, rayon, bas);
    let i = Rect::from_min_max(r.min, q(LANCEUR.x, IMAGE));
    let haut = egui::CornerRadius { nw: rayon, ne: rayon, sw: 0, se: 0 };
    image_ronde(p, fond, i, haut, couvrir(fond.resolution_vec2(), i.size()));
    let ombre = |f: f32| bas.gamma_multiply(f);
    if a.titre_visible || !a.notes.is_empty() {
        let dedans = Rect::from_min_max(i.min + vec2(0.0, if k < 0.9 { 12.0 } else { 0.0 }), i.max);
        assombrir(p, if k < 0.9 { dedans } else { i }, &[(0.0, ombre(0.80)), (0.36, ombre(0.55)), (0.68, Color32::TRANSPARENT)]);
        if k < 0.9 {
            // first rows: they follow the rounded corner
            let bande = Rect::from_min_max(i.min + vec2(12.0, 0.0), pos2(i.max.x, dedans.min.y));
            assombrir(p, bande, &[(0.0, ombre(0.80)), (0.36, ombre(0.55)), (0.68, Color32::TRANSPARENT)]);
            let c = i.min + vec2(12.0, 12.0);
            let mut coin = vec![c];
            coin.extend((0..=8).map(|n| c + 12.0 * Vec2::angled(std::f32::consts::PI * (1.0 + n as f32 / 16.0))));
            p.add(Shape::convex_polygon(coin, ombre(0.80), Stroke::NONE));
        }
    }
    let mut y = 52.0;
    if a.titre_visible {
        let mut t = 84.0;
        let mut g = p.layout_no_wrap(a.nom.into(), police(t * k, "titre"), CLAIR);
        if g.size().x > 620.0 * k {
            t = (t * 620.0 * k / g.size().x).max(44.0);
            g = p.layout(a.nom.into(), police(t * k, "titre"), CLAIR, 640.0 * k);
        }
        y += g.size().y / k + 14.0;
        p.galley(q(44.0, 34.0), g, CLAIR);
    }
    if !a.notes.is_empty() {
        let vive = if luminance(a.couleur) > 0.18 { couleur(a.couleur) } else { CLAIR };
        p.text(q(48.0, y), Align2::LEFT_TOP, &a.surtitre, police(17.0 * k, "fort"), vive);
        let g = p.layout(a.notes.clone(), police(20.0 * k, "texte"), CLAIR, 370.0 * k);
        p.with_clip_rect(Rect::from_min_max(q(0.0, 0.0), q(LANCEUR.x, IMAGE - 16.0))).galley(q(48.0, y + 28.0), g, CLAIR);
    }
    let rose = Color32::from_rgb(0xff, 0xa5, 0x92);
    let g = p.layout(a.ligne.clone(), police(19.0 * k, "fort"), if a.alerte { rose } else { CLAIR }, 560.0 * k);
    p.with_clip_rect(Rect::from_min_max(q(44.0, 536.0), q(610.0, 580.0))).galley(q(48.0, if a.detail.is_empty() { 560.0 } else { 543.0 }), g, CLAIR);
    let g = p.layout(a.detail.clone(), police(15.5 * k, "texte"), CLAIR.gamma_multiply(0.86), 566.0 * k);
    p.with_clip_rect(Rect::from_min_max(q(44.0, 566.0), q(618.0, 610.0))).galley(q(48.0, 570.0), g, CLAIR);
    if let Some(f) = a.progression {
        let piste = Rect::from_min_max(q(48.0, 599.0), q(604.0, 606.0));
        p.rect_filled(piste, 3.5 * k, CLAIR.gamma_multiply(0.2));
        p.rect_filled(Rect::from_min_size(piste.min, vec2((piste.width() * f.clamp(0.0, 1.0)).max(7.0 * k), piste.height())), 3.5 * k, couleur(a.couleur));
    }
    let b = place_bouton();
    let b = Rect::from_min_max(q(b.min.x, b.min.y), q(b.max.x, b.max.y));
    let c = if a.actif { couleur(a.couleur) } else { CLAIR.gamma_multiply(0.16) };
    p.rect_filled(b, 10.0 * k, if a.survol && a.actif { c.lerp_to_gamma(Color32::WHITE, 0.22) } else { c });
    let encre = if a.actif { encre_sur(a.couleur) } else { CLAIR.gamma_multiply(0.7) };
    ajuste(p, b.center(), &a.bouton, 28.0 * k, "titre", b.width() - 30.0 * k, encre);
    p.text(q(918.0, 624.0), Align2::RIGHT_CENTER, SIGNATURE_LANCEUR, police(13.0 * k, "texte"), CLAIR.gamma_multiply(0.72));
}

/// Centred text, made smaller when it is too wide.
pub fn ajuste(p: &egui::Painter, c: Pos2, t: &str, taille: f32, f: &str, max: f32, couleur: Color32) {
    let l = p.layout_no_wrap(t.into(), police(taille, f), couleur).size().x;
    p.text(c, Align2::CENTER_CENTER, t, police(taille * (max / l).min(1.0), f), couleur);
}

/// Underlined-on-hover text button.
pub fn lien(ui: &mut Ui, ou: Pos2, a: Align2, t: &str, taille: f32, c: Color32) -> bool {
    let g = ui.painter().layout_no_wrap(t.into(), police(taille, "fort"), c);
    let r = a.anchor_size(ou, g.size());
    let i = ui.interact(r.expand2(vec2(6.0, 5.0)), ui.scope_id().with(("lien", t, ou.x as i32, ou.y as i32)), Sense::click());
    i.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Link, true, t));
    ui.painter().galley(r.min, g, c);
    if i.hovered() || i.has_focus() {
        ui.painter().hline(r.x_range(), r.max.y, Stroke::new(1.5, c));
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    i.clicked()
}

#[derive(Clone, Copy, PartialEq)]
pub enum Genre {
    Plein,
    Contour,
}

pub struct Teintes {
    pub fond: Color32,
    pub encre: Color32,
    pub trait_: Color32,
    pub eteint: (Color32, Color32),
}

pub fn bouton(ui: &mut Ui, r: Rect, t: &str, taille: f32, genre: Genre, actif: bool, c: &Teintes) -> bool {
    let i = ui.interact(r, ui.scope_id().with(("bouton", r.min.x as i32, r.min.y as i32)), if actif { Sense::click() } else { Sense::hover() });
    i.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, actif, t));
    let p = ui.painter();
    let rayon = if r.height() > 60.0 { 14 } else { 10 };
    let mut encre = c.encre;
    if !actif {
        p.rect_filled(r, rayon, c.eteint.0);
        encre = c.eteint.1;
    } else if genre == Genre::Plein {
        p.rect_filled(r, rayon, if i.is_pointer_button_down_on() { c.fond.lerp_to_gamma(Color32::BLACK, 0.12) } else if i.hovered() { c.fond.lerp_to_gamma(Color32::WHITE, 0.2) } else { c.fond });
    } else {
        encre = c.trait_;
        p.rect(r, rayon, if i.hovered() { c.trait_.gamma_multiply(0.09) } else { Color32::TRANSPARENT }, Stroke::new(2.0, c.trait_), StrokeKind::Inside);
    }
    if i.has_focus() {
        p.rect_stroke(r.expand(4.0), rayon + 4, Stroke::new(2.0, c.trait_), StrokeKind::Inside);
    }
    ajuste(p, r.center(), t, taille, if r.height() > 60.0 { "titre" } else { "demi" }, r.width() - 20.0, encre);
    if actif && i.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    i.clicked()
}

/// Check mark
pub fn coche(p: &egui::Painter, c: Pos2, t: f32, couleur: Color32) {
    p.add(Shape::line(vec![c + vec2(-0.42, 0.02) * t, c + vec2(-0.12, 0.32) * t, c + vec2(0.45, -0.32) * t], Stroke::new(t * 0.19, couleur)));
}

pub fn ouvrir_adresse(a: &str) {
    let l = |t: &str| t.encode_utf16().chain([0]).collect::<Vec<u16>>();
    unsafe {
        windows_sys::Win32::UI::Shell::ShellExecuteW(std::ptr::null_mut(), l("open").as_ptr(), l(a).as_ptr(), std::ptr::null(), std::ptr::null(), windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL);
    }
}

/// Opens a folder in the file explorer.
pub fn ouvrir_dossier(p: &std::path::Path) {
    // the final "\\" keeps Windows from taking the name for that of a program
    let a = format!("{}\\", p.display());
    #[cfg(debug_assertions)]
    if let Some(d) = std::env::var_os("AUL_ESSAI") {
        // tests: nothing opens on the screen of the person at the PC
        let _ = std::fs::write(std::path::PathBuf::from(d).join("opened.txt"), a);
        return;
    }
    ouvrir_adresse(&a);
}

/// Opens the folder with the file selected.
pub fn montrer_fichier(p: &std::path::Path) {
    use std::os::windows::process::CommandExt;
    let _ = std::process::Command::new("explorer.exe").raw_arg(format!("/select,\"{}\"", p.display())).spawn();
}
