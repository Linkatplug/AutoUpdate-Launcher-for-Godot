//! Test robot, absent from the final build: plays a scenario inside the window and photographs it.
//! AUL_SUITE = scenario after an update.
//! AUL_ESSAI = picture folder, AUL_SCENARIO = "wait:2;shot:name;click:x:y;triple:x:y;copy;type:abc;paste:abc;idle;do:…;end"
use eframe::egui::{self, pos2, Pos2};
use std::sync::{atomic::{AtomicBool, Ordering::Relaxed}, Arc};
use std::time::{Duration, Instant};

pub struct Robot {
    dossier: std::path::PathBuf,
    pas: std::collections::VecDeque<String>,
    jusque: Instant,
    photo: Arc<AtomicBool>,
    file: Vec<egui::Event>,
    repos: u32,
}

impl Robot {
    pub fn lire() -> Option<Self> {
        let dossier = std::env::var_os("AUL_ESSAI")?.into();
        let pas = std::env::var(if std::env::args().any(|a| a == "--apres-maj") { "AUL_SUITE" } else { "AUL_SCENARIO" }).ok()?.split(';').map(str::to_string).collect();
        Some(Self { dossier, pas, jusque: Instant::now(), photo: Default::default(), file: vec![], repos: 0 })
    }

    /// Returns a "do:" order for the application.
    pub fn suivre(&mut self, ctx: &egui::Context, occupe: bool, resume: impl FnOnce() -> String) -> Option<String> {
        ctx.request_repaint_after(Duration::from_millis(40));
        if self.photo.load(Relaxed) || Instant::now() < self.jusque || !self.file.is_empty() {
            return None;
        }
        let p = self.pas.front()?.clone();
        let m: Vec<&str> = p.split(':').collect();
        let point = || -> Pos2 { pos2(m[1].parse().unwrap(), m[2].parse().unwrap()) };
        match m[0] {
            "idle" => {
                self.repos = if occupe { 0 } else { self.repos + 1 };
                if self.repos < 4 {
                    return None;
                }
                self.repos = 0;
            }
            "wait" => self.jusque = Instant::now() + Duration::from_secs_f32(m[1].parse().unwrap()),
            "shot" => {
                self.photo.store(true, Relaxed);
                let (attente, but) = (self.photo.clone(), self.dossier.join(format!("{}.png", m[1])));
                let _ = std::fs::write(self.dossier.join(format!("{}.txt", m[1])), resume());
                ctx.request_screenshot(move |i| {
                    let o: Vec<u8> = i.pixels().iter().flat_map(|p| [p.r(), p.g(), p.b()]).collect();
                    let _ = image::save_buffer(but, &o, i.width() as u32, i.height() as u32, image::ExtendedColorType::Rgb8);
                    attente.store(false, Relaxed);
                });
            }
            "click" => {
                self.file.push(egui::Event::PointerMoved(point()));
                self.pas[0] = format!("press:{}:{}", m[1], m[2]);
                return None;
            }
            "press" | "drop" => {
                self.file.push(egui::Event::PointerButton { pos: point(), button: egui::PointerButton::Primary, pressed: m[0] == "press", modifiers: Default::default() });
                if m[0] == "press" {
                    self.pas[0] = format!("drop:{}:{}", m[1], m[2]);
                    return None;
                }
            }
            // a whole line, then Ctrl+C
            "triple" => {
                for pressed in [true, false, true, false, true, false] {
                    self.file.extend([egui::Event::PointerMoved(point()), egui::Event::PointerButton { pos: point(), button: egui::PointerButton::Primary, pressed, modifiers: Default::default() }]);
                }
            }
            "copy" => self.file.push(egui::Event::Copy),
            "type" => self.file.push(egui::Event::Text(p["type:".len()..].into())),
            "paste" => self.file.push(egui::Event::Paste(p["paste:".len()..].replace('|', "\n"))),
            "do" => {
                self.pas.pop_front();
                return Some(p["do:".len()..].into());
            }
            "end" => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            _ => {}
        }
        self.pas.pop_front();
        None
    }

    pub fn vider(&mut self, i: &mut egui::RawInput) {
        // the real mouse must not disturb the test
        i.events.retain(|e| !matches!(e, egui::Event::PointerMoved(_) | egui::Event::PointerGone | egui::Event::PointerButton { .. } | egui::Event::MouseMoved(_)));
        i.events.append(&mut self.file);
    }
}

/// What the kit copies goes to "copied.txt", never to the clipboard of the person at the PC.
pub struct PressePapiers;

impl egui::Plugin for PressePapiers {
    fn debug_name(&self) -> &'static str {
        "test clipboard"
    }

    fn output_hook(&mut self, _: &egui::Context, o: &mut egui::FullOutput) {
        o.platform_output.commands.retain(|c| {
            let egui::OutputCommand::CopyText(t) = c else { return true };
            let f = std::path::PathBuf::from(std::env::var_os("AUL_ESSAI").unwrap()).join("copied.txt");
            let _ = std::fs::write(&f, format!("{}[{t}]\n", std::fs::read_to_string(&f).unwrap_or_default()));
            false
        });
    }
}

/// Tests: window placed elsewhere, without taking the focus.
pub fn placer(o: eframe::NativeOptions) -> eframe::NativeOptions {
    match std::env::var("AUL_POSITION").ok().and_then(|p| p.split_once(',').map(|(x, y)| (x.parse(), y.parse()))) {
        Some((Ok(x), Ok(y))) => eframe::NativeOptions { centered: false, viewport: o.viewport.clone().with_position([x, y]).with_active(false), ..o },
        _ => o,
    }
}
