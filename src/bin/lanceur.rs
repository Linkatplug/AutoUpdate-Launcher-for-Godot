#![windows_subsystem = "windows"]
//! The launcher players receive: install, update, repair, play. Everything about the game
//! comes from the end of its own file.
use eframe::egui::{self, pos2, vec2, Align2, Color32, Pos2, Rect, Sense, Stroke, StrokeKind, Ui};
use moteur::{fabrique::Contenu, installation::*, visuel::*, *};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::{atomic::Ordering::Relaxed, mpsc, Arc};
use std::time::{Duration, Instant};

#[derive(Serialize, Deserialize, Default, Clone)]
#[serde(default)]
struct Config {
    dossier: Option<PathBuf>,
    code: String,
    francais: Option<bool>,
    /// Versions that already ran normally on this PC.
    eprouvees: Vec<String>,
}

enum Msg {
    Recherche(Box<Res<Trouvee>>),
    Fini(Travail, Res<String>),
    Lanceur(Res<PathBuf>),
    Dossier(Option<PathBuf>),
    JeuFini(Option<i32>, Duration),
}

#[derive(Clone, Copy, PartialEq)]
enum Travail {
    Installer,
    Reparer,
    Deplacer,
    Lanceur,
}

#[derive(PartialEq)]
enum Vue {
    Accueil,
    Code,
    Outils,
}

fn apres_maj() -> bool {
    std::env::args().any(|a| a == "--apres-maj")
}

fn boite(titre: &str, t: &str) {
    rfd::MessageDialog::new().set_title(titre).set_description(t).show();
}

fn main() {
    let exe = std::env::current_exe().unwrap_or_default();
    let Some(c) = Contenu::lire(&exe) else {
        return boite(PRODUIT, &dit!("Ce launcher est vide. Crée le tien avec le kit.", "This launcher is empty. Make yours with the kit."));
    };
    let essai = reglage_essai("AUL_DOSSIER").map(PathBuf::from);
    let base = essai.clone().unwrap_or_else(|| dirs::data_local_dir().unwrap_or_else(|| ".".into()).join(format!("{}-{}", simplifier(&c.fiche.nom), &c.fiche.jeu[..6.min(c.fiche.jeu.len())])));
    let base = if essai.is_none() { base_existante(&c.fiche.jeu).unwrap_or(base) } else { base };
    let _ = std::fs::create_dir_all(&base);
    let config: Config = std::fs::read(base.join("launcher.json")).ok().and_then(|o| serde_json::from_slice(&o).ok()).unwrap_or_default();
    choisir_langue(config.francais.unwrap_or(c.fiche.francais));
    // the debug build puts its shortcuts in its own folder, never on the real desktop
    let bureau = if essai.is_some() { reglage_essai("AUL_BUREAU").map(PathBuf::from) } else { dirs::desktop_dir() };
    let menu = if essai.is_some() { None } else { dirs::data_dir().map(|d| d.join(r"Microsoft\Windows\Start Menu\Programs")) };
    if (essai.is_none() || bureau.is_some()) && exe.parent() != Some(&base) {
        match s_installer(&exe, &base, &c, bureau.as_deref(), menu.as_deref()) {
            Ok(p) => {
                let _ = std::process::Command::new(p).spawn();
                return;
            }
            Err(e) => boite(&c.fiche.nom, &dit!("Installation impossible dans {} : {e}\nLe launcher s'ouvre quand même d'ici.", "Cannot install in {}: {e}\nThe launcher opens from here anyway.", base.display())),
        }
    }
    let Some(_verrou) = verrou(&base) else {
        return boite(&c.fiche.nom, &dit!("Le launcher est déjà ouvert.", "The launcher is already open."));
    };
    let _ = std::fs::remove_file(exe.with_extension("ancien"));
    if exe.parent() == Some(&base) {
        let icone = c.icone.clone();
        // beside the window: a slow Explorer must not delay the opening
        std::thread::spawn(move || raccourcis(&exe, &icone, [bureau.as_deref(), menu.as_deref()], false));
    }
    let o = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_title(&c.fiche.nom).with_inner_size(LANCEUR).with_resizable(false).with_maximize_button(false).with_icon(icone_fenetre(&c.icone)),
        centered: true,
        ..Default::default()
    };
    #[cfg(debug_assertions)]
    let o = robot::placer(o);
    let nom = c.fiche.nom.clone();
    if let Err(e) = eframe::run_native(&nom, o, Box::new(|cc| Ok(Box::new(App::new(cc, base, c, config))))) {
        boite(&nom, &dit!("L'affichage n'a pas pu démarrer : {e}\nMets à jour le pilote de ta carte graphique.", "The display could not start: {e}\nUpdate your graphics driver."));
    }
}

/// The game may have been renamed since: its folder is recognised by its identifier.
fn base_existante(jeu: &str) -> Option<PathBuf> {
    let fin = format!("-{}", jeu.get(..6)?);
    std::fs::read_dir(dirs::data_local_dir()?).ok()?.flatten().map(|e| e.path()).find(|p| p.file_name().is_some_and(|n| n.to_string_lossy().ends_with(&fin)) && p.join("verrou").exists())
}

/// Copies the launcher to the user's folder and makes the shortcuts. No administrator rights.
fn s_installer(exe: &Path, base: &Path, c: &Contenu, bureau: Option<&Path>, menu: Option<&Path>) -> Res<PathBuf> {
    let but = base.join(&c.fiche.programme);
    // an old copy opened again must not replace a newer launcher
    let recent = Contenu::lire(&but).filter(|i| i.fiche.jeu == c.fiche.jeu && i.fiche.numero > c.fiche.numero);
    if but.exists() && recent.is_none() && sha256_fichier(&but).ok() != sha256_fichier(exe).ok() {
        let _ = std::fs::remove_file(but.with_extension("ancien"));
        std::fs::rename(&but, but.with_extension("ancien")).map_err(|e| e.to_string())?;
    }
    if !but.exists() {
        std::fs::copy(exe, &but).map_err(|e| e.to_string())?;
    }
    raccourcis(&but, &recent.as_ref().unwrap_or(c).icone, [bureau, menu], true);
    Ok(but)
}

/// Shortcuts of the player, with the current icon. Windows keeps showing the old picture when only the program
/// behind a shortcut changes, so each icon gets its own file, and Windows is told about it.
/// Outside the installation, a shortcut the player deleted stays deleted, and an icon they picked stays theirs.
fn raccourcis(but: &Path, icone: &[u8], dossiers: [Option<&Path>; 2], creer: bool) {
    let ico = but.with_file_name(format!("icon-{}.ico", &sha256(icone)[..12]));
    if !ico.exists() && !fabrique::fichier_ico(icone).is_some_and(|o| ecrire_dun_coup(&ico, &o).is_ok()) {
        return;
    }
    for d in dossiers.into_iter().flatten() {
        let lnk = d.join(but.with_extension("lnk").file_name().unwrap());
        if !creer && !std::fs::read(&lnk).is_ok_and(|o| icone_a_changer(&o, &ico)) {
            continue;
        }
        if let Ok(mut l) = mslnk::ShellLink::new(but) {
            l.set_icon_location(Some(ico.to_string_lossy().into()));
            let _ = l.create_lnk(&lnk); // the launcher works without a shortcut too
            prevenir_windows(&lnk);
        }
    }
}

/// A shortcut without its own icon, or with one of our older icons.
fn icone_a_changer(lnk: &[u8], ico: &Path) -> bool {
    let contient = |t: &str| {
        let t: Vec<u8> = t.encode_utf16().flat_map(u16::to_le_bytes).collect();
        lnk.windows(t.len()).any(|f| f == t)
    };
    let a_une_icone = lnk.get(20).is_some_and(|o| o & 0x40 != 0); // HasIconLocation
    !contient(&ico.file_name().unwrap().to_string_lossy()) && (!a_une_icone || contient("\\icon-"))
}

fn prevenir_windows(p: &Path) {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::Shell::{SHChangeNotify, SHCNE_UPDATEITEM, SHCNF_FLUSHNOWAIT, SHCNF_PATHW};
    let large: Vec<u16> = p.as_os_str().encode_wide().chain([0]).collect();
    unsafe { SHChangeNotify(SHCNE_UPDATEITEM as i32, SHCNF_PATHW | SHCNF_FLUSHNOWAIT, large.as_ptr() as *const _, std::ptr::null()) };
}

/// One launcher at a time. Right after its own update, the old one needs a moment to close.
fn verrou(base: &Path) -> Option<std::fs::File> {
    use std::os::windows::fs::OpenOptionsExt;
    for _ in 0..if apres_maj() { 50 } else { 1 } {
        if let Ok(f) = std::fs::OpenOptions::new().write(true).create(true).truncate(true).share_mode(0).open(base.join("verrou")) {
            return Some(f);
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    None
}

struct App {
    base: PathBuf,
    fiche: fabrique::Fiche,
    fond: egui::TextureHandle,
    bande: [u8; 3],
    config: Config,
    depot: Arc<Depot>,
    etat: Etat,
    active: Option<Manifeste>,
    distante: Option<Trouvee>,
    hors_ligne: Option<String>,
    cherche: bool,
    travail: Option<Travail>,
    suivi: Arc<Suivi>,
    debit: (Instant, u64, f64),
    message: Option<(String, bool)>,
    vue: Vue,
    saisie: String,
    jeu: bool,
    tx: mpsc::Sender<Msg>,
    rx: mpsc::Receiver<Msg>,
    ctx: egui::Context,
    #[cfg(debug_assertions)]
    robot: Option<robot::Robot>,
}

const CLAIR: Color32 = Color32::from_rgb(0xf6, 0xf1, 0xe4);

impl App {
    fn new(cc: &eframe::CreationContext<'_>, base: PathBuf, c: Contenu, config: Config) -> Self {
        polices(&cc.egui_ctx);
        let fond = texture(&cc.egui_ctx, "fond", &c.fond).or_else(|| texture(&cc.egui_ctx, "fond", &fond_par_defaut(c.fiche.couleur, &c.icone))).expect("background");
        let (tx, rx) = mpsc::channel();
        let mut s = Self {
            depot: Arc::new(ouvrir(&base, &config, &c.fiche)), bande: bande(&c.fond), base, fiche: c.fiche, fond, config, etat: Etat::default(), active: None, distante: None, hors_ligne: None, cherche: false,
            travail: None, suivi: Default::default(), debit: (Instant::now(), 0, 0.0), message: None, vue: Vue::Accueil, saisie: String::new(), jeu: false, tx, rx, ctx: cc.egui_ctx.clone(),
            #[cfg(debug_assertions)]
            robot: robot::Robot::lire(),
        };
        s.relire();
        s.chercher();
        s
    }

    fn relire(&mut self) {
        self.etat = self.depot.etat();
        self.active = self.depot.active();
    }

    fn garder(&self) {
        let _ = ecrire_dun_coup(&self.base.join("launcher.json"), &serde_json::to_vec_pretty(&self.config).unwrap());
    }

    fn fil(&self, f: impl FnOnce() -> Msg + Send + 'static) {
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let _ = tx.send(f());
            ctx.request_repaint();
        });
    }

    fn chercher(&mut self) {
        self.cherche = true;
        let d = self.depot.clone();
        self.fil(move || Msg::Recherche(Box::new(d.chercher())));
    }

    fn lancer(&mut self, t: Travail, f: impl FnOnce(&Depot, &Suivi) -> Res<String> + Send + 'static) {
        self.suivi = Default::default();
        self.debit = (Instant::now(), 0, 0.0);
        self.travail = Some(t);
        self.message = None;
        let (d, s) = (self.depot.clone(), self.suivi.clone());
        self.fil(move || Msg::Fini(t, f(&d, &s)));
    }

    fn installer(&mut self) {
        let Some((m, o)) = self.distante.clone() else { return };
        if !self.depot.invitation_correcte(&m) {
            self.vue = Vue::Code;
            return;
        }
        self.lancer(Travail::Installer, move |d, suivi| d.installer(&m, &o, vec![], suivi).map(|_| dit!("La version {} est prête.", "Version {} is ready.", m.version)));
    }

    fn mise_a_jour(&self) -> Option<&Manifeste> {
        let (m, _) = self.distante.as_ref()?;
        self.active.as_ref().is_none_or(|a| m.numero > a.numero && m.numero != self.etat.refusee).then_some(m)
    }

    fn jouer(&mut self) {
        let Some(p) = self.depot.programme() else {
            self.message = Some((dit!("Un fichier du jeu manque. Lance la réparation dans Outils.", "A game file is missing. Run the repair in Tools."), true));
            return;
        };
        match std::process::Command::new(&p).current_dir(p.parent().unwrap()).spawn() {
            Ok(mut c) => {
                self.jeu = true;
                self.message = None;
                self.ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                let t = Instant::now();
                self.fil(move || Msg::JeuFini(c.wait().ok().and_then(|s| s.code()), t.elapsed()));
            }
            Err(e) => self.echec_demarrage(&e.to_string()),
        }
    }

    /// A version that never ran and stops at once: go back to the previous one.
    fn echec_demarrage(&mut self, e: &str) {
        let nouvelle = self.etat.active.as_ref().is_some_and(|a| !self.config.eprouvees.contains(a));
        self.message = Some(match (nouvelle, self.depot.revenir()) {
            (true, Ok(v)) => (dit!("La mise à jour ne démarre pas ({e}). Tu es revenu à la version {v}.", "The update does not start ({e}). You are back on version {v}."), true),
            _ => (dit!("Le jeu s'est arrêté tout de suite ({e}). Essaie la réparation dans Outils.", "The game stopped at once ({e}). Try the repair in Tools."), true),
        });
        self.relire();
    }

    fn recevoir(&mut self) {
        while let Ok(m) = self.rx.try_recv() {
            match m {
                Msg::Recherche(r) => {
                    self.cherche = false;
                    match *r {
                        Ok(t) => {
                            self.hors_ligne = None;
                            let l = t.0.lanceur.as_ref().map_or(0, |l| l.numero);
                            let code = self.depot.invitation_correcte(&t.0);
                            self.distante = Some(t);
                            if !code {
                                self.vue = Vue::Code;
                                if !self.config.code.is_empty() {
                                    self.message = Some((dit!("Le code a changé. Demande le nouveau à ton ami.", "The code has changed. Ask your friend for the new one."), true));
                                }
                            } else if l > self.fiche.numero && !apres_maj() && self.travail.is_none() {
                                self.changer_de_launcher();
                            }
                        }
                        Err(e) => self.hors_ligne = Some(e),
                    }
                }
                Msg::Fini(t, r) => {
                    self.travail = None;
                    let bon = r.is_ok();
                    self.message = match r {
                        Ok(m) => Some((m, false)),
                        Err(e) if e == ARRET => Some((dit!("En pause. La suite reprendra où elle en était.", "Paused. It will resume where it left off."), false)),
                        Err(e) => Some((e, true)),
                    };
                    if t == Travail::Deplacer && bon {
                        self.garder();
                    } else if t == Travail::Deplacer {
                        self.config = std::fs::read(self.base.join("launcher.json")).ok().and_then(|o| serde_json::from_slice(&o).ok()).unwrap_or_default();
                    }
                    self.depot = Arc::new(ouvrir(&self.base, &self.config, &self.fiche));
                    self.relire();
                }
                Msg::Lanceur(r) => {
                    self.travail = None;
                    // a launcher that cannot replace itself does not prevent playing
                    if let Err(e) = r.and_then(|p| remplacer(&p, &self.fiche)) {
                        self.message = Some((dit!("Le launcher n'a pas pu se mettre à jour ({e}). Tu peux jouer quand même.", "The launcher could not update itself ({e}). You can still play."), true));
                    } else {
                        self.ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                }
                Msg::Dossier(Some(p)) => self.deplacer(p),
                Msg::Dossier(None) => {}
                Msg::JeuFini(code, duree) => {
                    self.jeu = false;
                    self.ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                    if code != Some(0) && duree < Duration::from_secs(20) {
                        self.echec_demarrage(&format!("code {}", code.unwrap_or(-1)));
                    } else if let Some(a) = self.etat.active.clone().filter(|a| !self.config.eprouvees.contains(a)) {
                        self.config.eprouvees.push(a);
                        self.garder();
                    }
                    self.chercher();
                }
            }
        }
    }

    fn changer_de_launcher(&mut self) {
        let Some((m, _)) = self.distante.clone() else { return };
        self.suivi = Default::default();
        self.travail = Some(Travail::Lanceur);
        let (d, s) = (self.depot.clone(), self.suivi.clone());
        self.fil(move || Msg::Lanceur(d.nouveau_launcher(&m, &s)));
    }

    fn deplacer(&mut self, p: PathBuf) {
        let but = match dossier_du_jeu(&p, &self.base) {
            Ok(b) => b,
            Err(e) => return self.message = Some((e, true)),
        };
        self.message = None;
        if but == self.depot.racine {
            return;
        }
        self.config.dossier = Some(but);
        if self.active.is_none() {
            // a download started elsewhere is of no use any more
            if let Some((m, _)) = &self.distante {
                let _ = std::fs::remove_dir_all(self.depot.racine.join("temp").join(m.dossier()));
            }
            self.garder();
            self.depot = Arc::new(ouvrir(&self.base, &self.config, &self.fiche));
            return self.relire();
        }
        let ailleurs = ouvrir(&self.base, &self.config, &self.fiche);
        self.lancer(Travail::Deplacer, move |d, s| d.deplacer(&ailleurs, s).map(|_| dit!("Le jeu est dans son nouveau dossier.", "The game is in its new folder.")));
    }

    fn diagnostic(&self) -> String {
        let aucun = || dit!("aucune", "none");
        dit!("{}, launcher {}\nVersion installée : {}\nVersion en ligne : {}\nGitHub : {}\nDossier : {}\nPlace libre : {} Mo\nDernier message : {}",
            "{}, launcher {}\nInstalled version: {}\nOnline version: {}\nGitHub: {}\nFolder: {}\nFree space: {} MB\nLast message: {}",
            self.fiche.nom, self.fiche.numero, self.active.as_ref().map_or(aucun(), |m| version_datee(&m.version, m.date)), self.distante.as_ref().map_or(aucun(), |m| version_datee(&m.0.version, m.0.date)),
            self.hors_ligne.as_deref().unwrap_or("OK"), sans_nom(&self.depot.racine), place_libre(&self.base).unwrap_or(0) >> 20, self.message.as_ref().map_or(aucun(), |m| m.0.clone()))
    }

    // ------------------------------------------------------------ screens
    fn accueil(&mut self, ui: &mut Ui) {
        let maj = self.mise_a_jour().cloned();
        let ici = self.active.clone();
        let montre = maj.as_ref().or(ici.as_ref());
        let mut a = Affiche {
            nom: &self.fiche.nom, titre_visible: self.fiche.titre_visible, couleur: self.fiche.couleur, bande: self.bande,
            surtitre: montre.map_or(String::new(), |m| if maj.is_some() && ici.is_some() { dit!("Nouveautés {}", "What's new in {}", m.version) } else { dit!("Version {}", "Version {}", m.version) }),
            notes: montre.map_or(String::new(), |m| if m.notes.is_empty() && maj.is_some() && ici.is_some() { dit!("Une nouvelle version est prête.", "A new version is ready.") } else { m.notes.clone() }),
            ligne: String::new(), detail: String::new(), alerte: false, bouton: String::new(), actif: true, survol: false, progression: None,
        };
        if let Some(t) = self.travail {
            a.ligne = match t {
                Travail::Installer if ici.is_some() => dit!("Mise à jour {}", "Updating to {}", maj.as_ref().map_or("", |m| &m.version)),
                Travail::Installer => dit!("Installation", "Installing"),
                Travail::Reparer => dit!("Vérification des fichiers", "Checking the files"),
                Travail::Deplacer => dit!("Changement de dossier", "Moving the game"),
                Travail::Lanceur => dit!("Le launcher se met à jour", "The launcher is updating"),
            };
            (a.progression, a.detail) = progression(&self.suivi, &mut self.debit);
        } else if let Some((m, e)) = &self.message {
            (a.ligne, a.alerte) = (if *e { dit!("Petit problème", "Small problem") } else { m.clone() }, *e);
            if *e {
                a.detail = majuscule(m);
            }
        } else if let Some(e) = &self.hors_ligne {
            if ici.is_some() {
                a.ligne = dit!("Pas de liaison avec GitHub", "No connection to GitHub");
                a.detail = dit!("Tu peux jouer avec la version installée.", "You can play the installed version.");
            } else {
                (a.ligne, a.detail, a.alerte) = (dit!("Le jeu ne peut pas être téléchargé", "The game cannot be downloaded"), majuscule(e), true);
            }
        } else if let Some(m) = &maj {
            a.ligne = if ici.is_some() { version_dispo(&m.version, m.date) } else { dit!("Prêt à installer", "Ready to install") };
            a.detail = if let Some(i) = &ici { dit!("Tu as la {}", "You have {}", version_datee(&i.version, i.date)) } else { dit!("Version {}, {} à télécharger", "Version {}, {} to download", version_datee(&m.version, m.date), mo(m.poids())) };
        } else if let Some(i) = &ici {
            a.ligne = format!("Version {}", version_datee(&i.version, i.date));
            a.detail = if self.cherche { dit!("Recherche d'une mise à jour", "Looking for an update") } else { dit!("À jour", "Up to date") };
        } else {
            a.ligne = dit!("Recherche du jeu", "Looking for the game");
        }
        let (b, action) = match (&ici, &maj) {
            _ if self.jeu => (dit!("EN JEU", "PLAYING"), 0),
            _ if self.travail == Some(Travail::Installer) => (dit!("PAUSE", "PAUSE"), 1),
            _ if self.travail.is_some() => (dit!("PATIENTE", "PLEASE WAIT"), 0),
            (None, Some(_)) => (dit!("INSTALLER", "INSTALL"), 2),
            (None, None) if self.hors_ligne.is_some() => (dit!("RÉESSAYER", "TRY AGAIN"), 4),
            (None, None) => (dit!("INSTALLER", "INSTALL"), 0),
            (Some(_), Some(_)) => (dit!("METTRE À JOUR", "UPDATE"), 2),
            _ => (dit!("JOUER", "PLAY"), 3),
        };
        (a.bouton, a.actif) = (b, action > 0);
        let i = ui.interact(place_bouton(), ui.scope_id().with("jouer"), if a.actif { Sense::click() } else { Sense::hover() });
        i.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, a.actif, &a.bouton));
        a.survol = i.hovered();
        peindre(ui.painter(), Rect::from_min_size(Pos2::ZERO, LANCEUR), &self.fond, &a);
        if i.has_focus() {
            ui.painter().rect_stroke(place_bouton().expand(4.0), 14, Stroke::new(2.0, CLAIR), StrokeKind::Inside);
        }
        if a.survol && a.actif {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if i.clicked() {
            match action {
                1 => self.suivi.arret.store(true, Relaxed),
                2 => self.installer(),
                3 => self.jouer(),
                4 => {
                    self.hors_ligne = None;
                    self.chercher();
                }
                _ => {}
            }
        }
        if lien(ui, pos2(48.0, 624.0), Align2::LEFT_CENTER, &dit!("Outils", "Tools"), 15.0, CLAIR) {
            self.vue = Vue::Outils;
        }
        if self.travail.is_none() && !self.jeu {
            let x = 48.0 + if anglais() { 62.0 } else { 70.0 };
            if ici.is_some() && maj.is_some() && lien(ui, pos2(x, 624.0), Align2::LEFT_CENTER, &dit!("Jouer sans mettre à jour", "Play without updating"), 15.0, CLAIR) {
                self.jouer();
            }
            if ici.is_some() && self.hors_ligne.is_some() && lien(ui, pos2(x, 624.0), Align2::LEFT_CENTER, &dit!("Réessayer", "Try again"), 15.0, CLAIR) {
                self.hors_ligne = None;
                self.chercher();
            }
        }
    }

    fn panneau(&self, ui: &Ui, titre: &str) {
        let r = Rect::from_min_size(Pos2::ZERO, LANCEUR);
        let p = ui.painter();
        p.image(self.fond.id(), r, couvrir(self.fond.resolution_vec2(), LANCEUR), Color32::WHITE);
        let b = couleur(self.bande);
        assombrir(p, r, &[(0.0, b.gamma_multiply(0.97)), (0.55, b.gamma_multiply(0.9)), (1.0, b.gamma_multiply(0.35))]);
        p.text(pos2(46.0, 78.0), Align2::LEFT_CENTER, titre, police(46.0, "titre"), CLAIR);
        p.text(pos2(918.0, 616.0), Align2::RIGHT_CENTER, SIGNATURE_LANCEUR, police(13.0, "texte"), CLAIR.gamma_multiply(0.72));
    }

    fn teintes(&self) -> Teintes {
        Teintes { fond: couleur(self.fiche.couleur), encre: encre_sur(self.fiche.couleur), trait_: CLAIR, eteint: (CLAIR.gamma_multiply(0.12), CLAIR.gamma_multiply(0.55)) }
    }

    fn code(&mut self, ui: &mut Ui) {
        self.panneau(ui, &dit!("Ton code d'invitation", "Your invitation code"));
        let t = self.teintes();
        let (texte, c) = match &self.message {
            Some((m, true)) => (m.clone(), Color32::from_rgb(0xff, 0xa5, 0x92)),
            _ => (dit!("{} est réservé aux invités. Copie le message de ton ami en entier, puis clique sur COLLER : le code se place tout seul.", "{} is for invited players. Copy your friend's whole message, then click PASTE: the code finds its place.", self.fiche.nom), CLAIR),
        };
        let g = ui.painter().layout(texte, police(20.0, "texte"), c, 520.0);
        ui.painter().galley(pos2(48.0, 128.0), g, c);
        let champ = Rect::from_min_size(pos2(48.0, 236.0), vec2(380.0, 58.0));
        ui.painter().rect_filled(champ, 10, CLAIR);
        let encre = Color32::from_rgb(20, 22, 32);
        let r = ui.put(champ.shrink2(vec2(18.0, 6.0)), egui::TextEdit::singleline(&mut self.saisie).hint_text(egui::RichText::new("AAAAA-AAAAA-AAAAA-AAAAA").font(police(21.0, "texte")).color(Color32::from_gray(120)))
            .font(police(21.0, "fort")).text_color(encre).frame(egui::Frame::NONE).align(Align2::LEFT_CENTER).char_limit(30));
        if r.has_focus() {
            ui.painter().rect_stroke(champ.expand(4.0), 14, Stroke::new(3.0, couleur(self.fiche.couleur)), StrokeKind::Inside);
        }
        if bouton(ui, Rect::from_min_size(pos2(442.0, 236.0), vec2(126.0, 58.0)), &dit!("COLLER", "PASTE"), 20.0, Genre::Contour, true, &t) {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::RequestPaste);
        }
        let entree = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if bouton(ui, Rect::from_min_size(pos2(48.0, 318.0), vec2(230.0, 58.0)), &dit!("VALIDER", "CONFIRM"), 22.0, Genre::Plein, !self.saisie.trim().is_empty(), &t) || entree {
            match Cle::depuis(&self.saisie, &self.fiche.jeu).and_then(|c| match &self.distante {
                Some((m, _)) if c.temoin() != m.temoin => Err(dit!("Ce code n'est pas le bon. Copie de nouveau le message de ton ami.", "This is not the right code. Copy your friend's message again.")),
                _ => Ok(()),
            }) {
                Ok(()) => {
                    self.config.code = self.saisie.trim().to_uppercase();
                    self.garder();
                    self.depot = Arc::new(ouvrir(&self.base, &self.config, &self.fiche));
                    self.message = None;
                    self.vue = Vue::Accueil;
                    self.chercher();
                }
                Err(e) => self.message = Some((e, true)),
            }
        }
        if self.active.is_some() && lien(ui, pos2(48.0, 616.0), Align2::LEFT_CENTER, &dit!("Plus tard, jouer avec la version installée", "Later, play the installed version"), 15.0, CLAIR) {
            self.message = None;
            self.vue = Vue::Accueil;
        }
    }

    fn outils(&mut self, ui: &mut Ui) {
        self.panneau(ui, &dit!("Outils", "Tools"));
        let t = self.teintes();
        let libre = self.travail.is_none() && !self.jeu;
        let ici = self.active.is_some();
        let b = |ui: &mut Ui, i: usize, nom: &str, d: &str, actif: bool| {
            let y = 134.0 + i as f32 * 66.0;
            let g = ui.painter().layout(d.to_string(), police(17.0, "texte"), CLAIR, 420.0);
            ui.painter().galley(pos2(306.0, y + 25.0 - g.size().y / 2.0), g, CLAIR);
            bouton(ui, Rect::from_min_size(pos2(48.0, y), vec2(236.0, 50.0)), nom, 18.0, Genre::Contour, actif, &t)
        };
        if b(ui, 0, &dit!("Réparer", "Repair"), &dit!("Vérifie les fichiers et remplace ceux qui sont abîmés.", "Checks the files and replaces damaged ones."), ici && libre) {
            self.vue = Vue::Accueil;
            self.lancer(Travail::Reparer, |d, s| d.reparer(s).map(|n| if n == 0 { dit!("Tous les fichiers sont bons.", "All files are fine.") } else { dit!("Réparation terminée : {n} fichier(s).", "Repair finished: {n} file(s).") }));
        }
        let avant = self.etat.precedente.as_ref().and_then(|p| p.get(7..).map(str::to_string));
        if b(ui, 1, &dit!("Version précédente", "Previous version"), &avant.as_ref().map_or(dit!("Pas d'autre version sur ce PC.", "No other version on this PC."), |v| dit!("Remet la {v}, déjà sur ce PC.", "Puts back {v}, already on this PC.")), avant.is_some() && libre) {
            self.message = Some(match self.depot.revenir() {
                Ok(v) => (dit!("Version {v} remise en place.", "Version {v} is back."), false),
                Err(e) => (e, true),
            });
            self.relire();
            self.vue = Vue::Accueil;
        }
        let ou = if ici { dit!("Montre les fichiers du jeu sur ce PC.", "Shows the game files on this PC.") } else { dit!("Le jeu n'est pas encore installé.", "The game is not installed yet.") };
        if b(ui, 2, &dit!("Ouvrir le dossier", "Open folder"), &ou, ici) {
            // the folder of the version in use, where the game program is
            if let Some(d) = self.depot.programme().as_deref().and_then(Path::parent) {
                ouvrir_dossier(d);
            } else {
                self.message = Some((dit!("Un fichier du jeu manque. Lance la réparation dans Outils.", "A game file is missing. Run the repair in Tools."), true));
                self.vue = Vue::Accueil;
            }
        }
        if b(ui, 3, &dit!("Changer de dossier", "Change folder"), &sans_nom(&self.depot.racine), libre) {
            self.fil(|| Msg::Dossier(rfd::FileDialog::new().set_title(dit!("Où mettre le jeu ?", "Where should the game go?")).pick_folder()));
            self.vue = Vue::Accueil;
        }
        if b(ui, 4, &dit!("Copier le diagnostic", "Copy diagnostics"), &dit!("Rien n'est envoyé. Colle le rapport où tu veux.", "Nothing is sent. Paste the report wherever you like."), true) {
            ui.ctx().copy_text(self.diagnostic());
            self.message = Some((dit!("Diagnostic copié.", "Diagnostics copied."), false));
            self.vue = Vue::Accueil;
        }
        // each language is named in its own words
        if b(ui, 5, if anglais() { "Français" } else { "English" }, if anglais() { "Passer le launcher en français." } else { "Switch the launcher to English." }, true) {
            choisir_langue(anglais());
            self.config.francais = Some(!anglais());
            self.garder();
        }
        if bouton(ui, Rect::from_min_size(pos2(48.0, 548.0), vec2(140.0, 52.0)), &dit!("Retour", "Back"), 18.0, Genre::Plein, true, &t) || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.vue = Vue::Accueil;
        }
    }
}

impl eframe::App for App {
    fn raw_input_hook(&mut self, _: &egui::Context, i: &mut egui::RawInput) {
        #[cfg(debug_assertions)]
        if let Some(r) = &mut self.robot {
            r.vider(i);
        }
        // the code pastes even when the field is not selected, and even from the whole message
        if self.vue == Vue::Code {
            i.events.retain(|e| {
                let egui::Event::Paste(t) = e else { return true };
                self.saisie = code_dans(t).unwrap_or_else(|| t.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(30).collect());
                self.message = None;
                false
            });
        }
    }

    /// Also called while minimised: that is where we learn the game has ended.
    fn logic(&mut self, _ctx: &egui::Context, _: &mut eframe::Frame) {
        self.recevoir();
        #[cfg(debug_assertions)]
        {
            let occupe = self.travail.is_some() || self.cherche || self.jeu;
            if let Some(mut r) = self.robot.take() {
                if let Some(o) = r.suivre(_ctx, occupe, || self.diagnostic()) {
                    if let Some(d) = o.strip_prefix("folder=") {
                        self.deplacer(d.into());
                    }
                }
                self.robot = Some(r);
            }
        }
    }

    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        match self.vue {
            Vue::Accueil => self.accueil(ui),
            Vue::Code => self.code(ui),
            Vue::Outils => self.outils(ui),
        }
        if self.travail.is_some() || self.cherche {
            ui.ctx().request_repaint_after(Duration::from_millis(80));
        }
    }
}

// ---------------------------------------------------------------- helpers
fn ouvrir(base: &Path, c: &Config, f: &fabrique::Fiche) -> Depot {
    Depot { racine: c.dossier.clone().unwrap_or(base.join("jeu")), adresse: f.adresse.clone(), cle_publique: dehexa(&f.cle_publique).unwrap_or_default(), cle: Cle::depuis(&c.code, &f.jeu).ok(), jeu: f.jeu.clone(), programme: f.programme.clone(), depuis: f.depuis, finales: Default::default() }
}

fn mo(o: u64) -> String {
    let t = if o < 20_000_000 { format!("{:.1}", o as f64 / 1e6) } else { format!("{}", o / 1_000_000) };
    if anglais() { t + " MB" } else { t.replace('.', ",") + " Mo" }
}

fn progression(s: &Suivi, debit: &mut (Instant, u64, f64)) -> (Option<f32>, String) {
    let (p, f, t) = (s.phase.load(Relaxed), s.fait.load(Relaxed), s.total.load(Relaxed).max(1));
    let dt = debit.0.elapsed().as_secs_f64();
    if f < debit.1 || p != 2 {
        *debit = (Instant::now(), f, 0.0);
    } else if dt > 0.7 {
        let v = (f - debit.1) as f64 / dt;
        *debit = (Instant::now(), f, if debit.2 == 0.0 { v } else { debit.2 * 0.6 + v * 0.4 });
    }
    let detail = match p {
        2 if debit.2 > 1000.0 => {
            let s = (t.saturating_sub(f) as f64 / debit.2) as u64;
            let duree = if s < 60 { format!("{} s", s.max(1)) } else { format!("{} min", s.div_ceil(60)) };
            dit!("{} sur {}, encore {duree} environ", "{} of {}, about {duree} left", mo(f), mo(t))
        }
        2 => dit!("Téléchargement", "Downloading"),
        3 => dit!("Dernier contrôle des fichiers", "Final check of the files"),
        _ => dit!("Vérification de ce qui est déjà sur ce PC", "Checking what is already on this PC"),
    };
    (Some(f as f32 / t as f32), detail)
}

fn majuscule(t: &str) -> String {
    let mut c = t.chars();
    let t = c.next().map_or(String::new(), |a| a.to_uppercase().collect::<String>() + c.as_str());
    if t.ends_with(['.', '!', '?']) { t } else { t + "." }
}

/// Folder that will hold the game. Refuses at once a place protected by Windows.
fn dossier_du_jeu(p: &Path, base: &Path) -> Res<PathBuf> {
    let nom = base.file_name().unwrap_or_default();
    let but = if p == base || p.join(nom) == base { base.join("jeu") } else if p.file_name() == Some(nom) { p.to_path_buf() } else { p.join(nom) };
    let neuf = !but.exists();
    let t = but.join("essai-ecriture.tmp");
    let r = std::fs::create_dir_all(&but).and_then(|_| std::fs::write(&t, b"x"));
    let _ = std::fs::remove_file(&t);
    if neuf {
        let _ = std::fs::remove_dir(&but); // only when empty
    }
    r.map(|_| but).map_err(|_| dit!("Windows interdit d'écrire dans ce dossier. Choisis-en un autre.", "Windows does not allow writing in this folder. Pick another one."))
}

/// The user's folder often holds a real name: keep it out of the diagnostics.
fn sans_nom(p: &Path) -> String {
    match dirs::home_dir().and_then(|h| p.strip_prefix(h).ok().map(|r| r.to_path_buf())) {
        Some(r) => format!("~\\{}", r.display()),
        None => p.display().to_string(),
    }
}

/// Windows allows renaming a running program: the old one steps aside, the new one starts.
fn remplacer(nouveau: &Path, f: &fabrique::Fiche) -> Res<()> {
    // the file is signed; make sure it really is this game's launcher
    if Contenu::lire(nouveau).is_none_or(|c| c.fiche.jeu != f.jeu) {
        return Err(dit!("fichier inattendu", "unexpected file"));
    }
    let ici = std::env::current_exe().map_err(|e| e.to_string())?;
    let ancien = ici.with_extension("ancien");
    let _ = std::fs::remove_file(&ancien);
    std::fs::rename(&ici, &ancien).map_err(|e| e.to_string())?;
    if let Err(e) = std::fs::copy(nouveau, &ici).and_then(|_| std::process::Command::new(&ici).arg("--apres-maj").spawn()) {
        let _ = std::fs::remove_file(&ici);
        let _ = std::fs::rename(&ancien, &ici);
        return Err(e.to_string());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn installs_and_keeps_the_newest() {
        let d = std::env::temp_dir().join(format!("aul-install-{}", std::process::id()));
        let (base, bureau) = (d.join("base"), d.join("desktop"));
        std::fs::create_dir_all(&base).unwrap();
        std::fs::create_dir_all(&bureau).unwrap();
        let vide = std::fs::read(std::env::current_exe().unwrap()).unwrap();
        let icone = fabrique::preparer_icone(include_bytes!("../../marque/jeu.png")).unwrap();
        let faire = |numero| {
            let c = Contenu { fiche: fabrique::Fiche { jeu: "a1b2c3d4e5f60718".into(), nom: "Lantern".into(), programme: "Lantern.exe".into(), numero, ..Default::default() }, fond: vec![], icone: icone.clone() };
            let p = d.join(format!("download {numero}.exe"));
            std::fs::write(&p, fabrique::fabriquer(&vide, &c, &d).unwrap()).unwrap();
            (p, c)
        };
        let ((p1, c1), (p2, c2)) = (faire(1), faire(2));
        let but = s_installer(&p1, &base, &c1, Some(&bureau), None).unwrap();
        assert!(but == base.join("Lantern.exe") && bureau.join("Lantern.lnk").exists());
        s_installer(&p2, &base, &c2, None, None).unwrap();
        assert_eq!(Contenu::lire(&but).unwrap().fiche.numero, 2);
        s_installer(&p1, &base, &c1, None, None).unwrap();
        assert_eq!(Contenu::lire(&but).unwrap().fiche.numero, 2, "an old download never replaces a newer launcher");
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn a_new_icon_reaches_the_shortcut() {
        let d = std::env::temp_dir().join(format!("aul-icon-{}", std::process::id()));
        let (but, bureau) = (d.join("Été.exe"), d.join("desktop"));
        std::fs::create_dir_all(&bureau).unwrap();
        std::fs::write(&but, b"x").unwrap();
        let lnk = bureau.join("Été.lnk");
        let [un, deux] = [&include_bytes!("../../marque/jeu.png")[..], include_bytes!("../../marque/logo.png")].map(|o| fabrique::preparer_icone(o).unwrap());
        let passer = |i: &[u8]| raccourcis(&but, i, [Some(&bureau), None], false);
        let lire = || std::fs::read(&lnk).unwrap();
        passer(&un);
        assert!(!lnk.exists(), "a deleted shortcut does not come back");
        // shortcut made by the launchers up to 1.0.6
        mslnk::ShellLink::new(&but).unwrap().create_lnk(&lnk).unwrap();
        let vieux = lire();
        passer(&un);
        let premier = lire();
        assert!(vieux != premier);
        passer(&deux);
        let second = lire();
        assert!(second != premier && second.len() == premier.len());
        let quand = std::fs::metadata(&lnk).unwrap().modified().unwrap();
        passer(&deux);
        assert_eq!(std::fs::metadata(&lnk).unwrap().modified().unwrap(), quand, "nothing to do, nothing written");
        let mut l = mslnk::ShellLink::new(&but).unwrap();
        l.set_icon_location(Some(r"C:\Pictures\mine.ico".into()));
        l.create_lnk(&lnk).unwrap();
        let choisi = lire();
        passer(&un);
        assert!(lire() == choisi, "an icon picked by the player stays");
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn finds_the_code_in_a_message() {
        assert_eq!(code_dans("Paste this code: 8SGD2-XCYA7-DDJMW-GRWTG.\nAfter").as_deref(), Some("8SGD2-XCYA7-DDJMW-GRWTG"));
        assert_eq!(code_dans("https://github.com/a/b-c-d-e"), None);
        assert_eq!(code_dans(&nouveau_code()).unwrap().len(), 23);
    }
}
