#![windows_subsystem = "windows"]
//! AutoUpdate Launcher for Godot: takes the game's author by the hand from the Godot folder
//! to a launcher that keeps the players up to date.
use eframe::egui::{self, pos2, vec2, Align2, Color32, FontId, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Ui};
use moteur::{exporter::*, fabrique::*, github::*, installation::*, projet::*, publication::*, visuel::*, *};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::{atomic::Ordering::Relaxed, mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

const MAT: Color32 = Color32::from_rgb(0x0d, 0x5e, 0x52);
const MAT_SOMBRE: Color32 = Color32::from_rgb(0x0a, 0x4d, 0x43);
const QUADRILLAGE: Color32 = Color32::from_rgb(0x1c, 0x78, 0x68);
const PAPIER: Color32 = Color32::from_rgb(0xfb, 0xfc, 0xf9);
const ENCRE: Color32 = Color32::from_rgb(0x10, 0x24, 0x1f);
const DOUX: Color32 = Color32::from_rgb(0x4d, 0x64, 0x5d);
const FILET: Color32 = Color32::from_rgb(0xd3, 0xdd, 0xd7);
const ORANGE: Color32 = Color32::from_rgb(0xff, 0x5a, 0x36);
const IVOIRE: Color32 = Color32::from_rgb(0xee, 0xf2, 0xea);
const OK: Color32 = Color32::from_rgb(0x0b, 0x7a, 0x55);
const ROUGE: Color32 = Color32::from_rgb(0xa3, 0x2a, 0x12);
const BORD: Color32 = Color32::from_rgb(0x90, 0xa5, 0x9d);
const CARTE: Color32 = Color32::from_rgb(0xb4, 0xc4, 0xbd);
const VERSION: &str = env!("CARGO_PKG_VERSION");
const LOGO: &[u8] = include_bytes!("../../marque/logo.png");
/// Drawn simpler: the title bar and the smallest Windows icons.
const LOGO_PETIT: &[u8] = include_bytes!("../../marque/logo-petit.png");
const JEU: &[u8] = include_bytes!("../../marque/jeu.png");
const ICONES: &[u8] = include_bytes!("../../marque/icones.png");

/// Right-hand sheet
const X: f32 = 556.0;
const L: f32 = 588.0;
const PIED: f32 = 670.0;

fn plein() -> Teintes {
    Teintes { fond: ORANGE, encre: Color32::from_rgb(0x2b, 0x0a, 0x02), trait_: ENCRE, eteint: (Color32::from_rgb(0xdf, 0xe6, 0xe1), Color32::from_rgb(0x5c, 0x6f, 0x68)) }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Vue {
    Accueil,
    Jeu,
    Look,
    Qui,
    Ou,
    Cle,
    Envoi,
    EnLigne,
    Tableau,
    Reglages,
    Inviter,
    Supprimer,
}

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct Preferences {
    francais: bool,
    jeu: String,
}

/// Is the PC ready to export this game?
#[derive(Clone, Default)]
struct Outils {
    godot: Option<PathBuf>,
    version: String,
    modeles: bool,
    erreur: Option<String>,
}

enum Msg {
    Dossier(PathBuf),
    Analyse(Res<(Images, PathBuf, Analyse)>),
    /// Date and content of a project folder
    Details(PathBuf, Details),
    /// Pictures of the game being opened
    Images(String, Images),
    Outils(Outils),
    Icone(Res<Vec<u8>>),
    Fond(Res<Vec<u8>>),
    Depot(Res<String>),
    /// Can everyone see the game's own repository?
    DepotJeu(String, Res<Option<String>>),
    Cle(Res<()>),
    Publie(Box<Res<Projet>>),
    Sauvegarde(Res<()>),
    Restaure(Box<Res<Projet>>),
}

/// Pictures of a game on the home page.
struct Vitrine {
    jeu: String,
    fond: egui::TextureHandle,
    icone: egui::TextureHandle,
    bande: [u8; 3],
}

/// Update of the kit itself.
#[derive(Default)]
enum Maj {
    #[default]
    Rien,
    Dispo(maj::Nouveau),
    Charge(Arc<Suivi>),
    Recu(maj::Nouveau, Res<Vec<u8>>),
}

fn vide() -> Res<Vec<u8>> {
    if let Some(p) = reglage_essai("AUL_LANCEUR") {
        return std::fs::read(p).map_err(|e| e.to_string());
    }
    std::env::current_exe().ok().and_then(|e| fabrique::lire_suite(&e)).and_then(|mut l| (l.len() == 1).then(|| l.remove(0)))
        .ok_or(dit!("Le modèle de launcher manque dans ce programme. Retélécharge le kit.", "The launcher template is missing from this program. Download the kit again."))
}

fn main() {
    let base = base();
    let _ = std::fs::create_dir_all(&base);
    let pref: Preferences = std::fs::read(base.join("kit.json")).ok().and_then(|o| serde_json::from_slice(&o).ok()).unwrap_or_default();
    choisir_langue(pref.francais);
    // two kits open would publish on top of each other
    use std::os::windows::fs::OpenOptionsExt;
    let prendre = || std::fs::OpenOptions::new().write(true).create(true).truncate(true).share_mode(0).open(base.join("verrou"));
    let mut verrou = prendre();
    // after an update, the old kit is still closing
    for _ in 0..if std::env::args().any(|a| a == maj::APRES) { 100 } else { 0 } {
        if verrou.is_ok() {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
        verrou = prendre();
    }
    if verrou.is_err() {
        rfd::MessageDialog::new().set_title(PRODUIT).set_description(dit!("Le kit est déjà ouvert.", "The kit is already open.")).show();
        return;
    }
    maj::ranger();
    let o = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_title(format!("{PRODUIT} {VERSION}")).with_inner_size([1200.0, 750.0]).with_resizable(false).with_decorations(false).with_icon(icone_fenetre(LOGO)),
        centered: true,
        ..Default::default()
    };
    #[cfg(debug_assertions)]
    let o = robot::placer(o);
    if let Err(e) = eframe::run_native(PRODUIT, o, Box::new(|cc| Ok(Box::new(Kit::new(cc, base, pref))))) {
        rfd::MessageDialog::new().set_title(PRODUIT).set_description(dit!("L'affichage n'a pas pu démarrer : {e}", "The display could not start: {e}")).show();
    }
}

struct Kit {
    base: PathBuf,
    pref: Preferences,
    projets: Vec<Projet>,
    p: Projet,
    /// Game that was open before "Add a game"
    avant: String,
    vitrines: Vec<Vitrine>,
    /// Game shown on the left of the home page: the last one pointed at
    montre: String,
    defile: f32,
    /// Where the invitation and "Keep this game" go back to
    origine: Vue,
    vue: Vue,
    analyse: Option<Analyse>,
    details: Option<Details>,
    outils: Outils,
    cherche: bool,
    occupe: bool,
    erreur: Option<String>,
    info: Option<String>,
    aide: bool,
    couleurs: Vec<[u8; 3]>,
    bande: [u8; 3],
    fond: egui::TextureHandle,
    icone: egui::TextureHandle,
    logo: egui::TextureHandle,
    dessins: egui::TextureHandle,
    depot: String,
    /// The game's own repository, and whether players could download from it
    depot_jeu: Option<(String, Option<bool>)>,
    /// Versions go to the game's repository (true) or to a separate one (false)
    avec_jeu: Option<bool>,
    cle_bonne: bool,
    version: String,
    notes: String,
    envoi: Option<Arc<Suivi>>,
    essai_auto: (Instant, Option<(u64, u64)>),
    /// Godot has no export path yet
    attend_export: bool,
    sur: Option<&'static str>,
    /// Older version waiting for a second click
    remettre: Option<u64>,
    /// What was just copied
    copie: Option<(&'static str, Instant)>,
    /// The invitation only works after the next version
    en_attente: bool,
    /// Apart from the messages: it does not belong to a game
    maj: Arc<Mutex<Maj>>,
    tx: mpsc::Sender<Msg>,
    rx: mpsc::Receiver<Msg>,
    ctx: egui::Context,
    #[cfg(debug_assertions)]
    robot: Option<robot::Robot>,
}

impl Kit {
    fn new(cc: &eframe::CreationContext<'_>, base: PathBuf, pref: Preferences) -> Self {
        let ctx = cc.egui_ctx.clone();
        polices(&ctx);
        ctx.all_styles_mut(|s| {
            s.visuals = egui::Visuals::light();
            s.visuals.selection.bg_fill = Color32::from_rgb(0xff, 0xd2, 0xc6);
            s.visuals.selection.stroke.color = ENCRE;
            s.visuals.text_cursor.stroke = Stroke::new(2.0, ORANGE);
        });
        let (tx, rx) = mpsc::channel();
        let t = |n: &str, o: &[u8]| texture(&ctx, n, o).expect("picture");
        let projets = Projet::tous(&base);
        let mut s = Self {
            fond: t("fond", JEU), icone: t("icone", JEU), logo: t("logo", LOGO_PETIT), dessins: t("icones", ICONES), base, projets, p: Projet::nouveau(), avant: String::new(), vitrines: vec![], montre: String::new(), defile: 0.0, origine: Vue::Accueil, vue: Vue::Jeu, analyse: None, details: None, outils: Default::default(), cherche: false,
            occupe: false, erreur: None, info: None, aide: false, couleurs: vec![], bande: [20, 22, 32], depot: String::new(), depot_jeu: None, avec_jeu: None, cle_bonne: false, version: String::new(), notes: String::new(), envoi: None,
            essai_auto: (Instant::now(), None), attend_export: false, sur: None, remettre: None, copie: None, en_attente: false, maj: Default::default(), tx, rx, ctx,
            #[cfg(debug_assertions)]
            robot: robot::Robot::lire(),
            pref,
        };
        #[cfg(debug_assertions)]
        if s.robot.is_some() {
            s.ctx.add_plugin(robot::PressePapiers);
        }
        let i = s.projets.iter().position(|p| p.jeu == s.pref.jeu).unwrap_or(0);
        match s.projets.get(i).cloned() {
            // ready behind the home page: "publish when I export" keeps watching the last game
            Some(p) => {
                s.ouvrir(p);
                s.aller(Vue::Accueil);
            }
            None => s.look_change(),
        }
        let (maj, ctx) = (s.maj.clone(), s.ctx.clone());
        std::thread::spawn(move || {
            if let Some(n) = maj::chercher() {
                *maj.lock().unwrap() = Maj::Dispo(n);
                ctx.request_repaint();
            }
        });
        s
    }

    fn mettre_a_jour(&mut self, n: maj::Nouveau) {
        self.erreur = None;
        let suivi: Arc<Suivi> = Default::default();
        *self.maj.lock().unwrap() = Maj::Charge(suivi.clone());
        let (maj, ctx) = (self.maj.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let r = maj::telecharger(&n, &suivi);
            *maj.lock().unwrap() = Maj::Recu(n, r);
            ctx.request_repaint();
        });
    }

    /// The new kit has arrived: takes its place, but never during a publication.
    fn finir_maj(&mut self) {
        if self.envoi.is_some() || self.occupe {
            return;
        }
        let mut m = self.maj.lock().unwrap();
        let (n, r) = match std::mem::take(&mut *m) {
            Maj::Recu(n, r) => (n, r),
            autre => return *m = autre,
        };
        let r = r.and_then(|o| {
            let ici = std::env::current_exe().map_err(|e| e.to_string())?;
            let neuf = maj::remplacer(&ici, &o, &n.version)?;
            maj::relancer(&ici, &neuf)
        });
        match r {
            Ok(()) => self.ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            Err(e) => {
                *m = Maj::Dispo(n);
                self.erreur = Some(e);
            }
        }
    }

    fn fil(&mut self, f: impl FnOnce() -> Option<Msg> + Send + 'static) {
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            if let Some(m) = f() {
                let _ = tx.send(m);
                ctx.request_repaint();
            }
        });
    }

    fn garder(&mut self) {
        if let Err(e) = self.p.garder(&self.base) {
            self.erreur = Some(e);
        }
        self.pref.jeu = self.p.jeu.clone();
        self.garder_pref();
        self.projets = Projet::tous(&self.base);
    }

    fn garder_pref(&self) {
        let _ = ecrire_dun_coup(&self.base.join("kit.json"), &serde_json::to_vec(&self.pref).unwrap());
    }

    fn aller(&mut self, v: Vue) {
        if v == Vue::Accueil {
            self.preparer_vitrines();
        }
        (self.vue, self.erreur, self.info, self.aide, self.sur, self.remettre) = (v, None, None, false, None, None);
        if matches!(v, Vue::Reglages | Vue::Inviter) {
            self.en_attente = self.p.invitation_en_attente(&self.base);
        }
        if v == Vue::Ou {
            let d = depot_git(&self.p.dossier);
            if d.as_ref() != self.depot_jeu.as_ref().map(|j| &j.0) {
                self.avec_jeu = None;
            }
            if self.p.depot == self.depot && !self.depot.is_empty() {
                self.avec_jeu = Some(d.as_ref().is_some_and(|d| d.eq_ignore_ascii_case(&self.depot)));
            }
            self.depot_jeu = d.clone().map(|d| (d, None));
            if let Some(d) = d {
                self.fil(move || {
                    let r = GitHub::visible(&d);
                    Some(Msg::DepotJeu(d, r))
                });
            }
        }
    }

    /// Late answers belong to the game being left: they must not land in the next one.
    fn tourner_la_page(&mut self) {
        if self.envoi.is_none() {
            (self.tx, self.rx) = mpsc::channel();
            (self.occupe, self.cherche) = (false, false);
        }
    }

    /// Where the author left the game.
    fn etape(&self) -> Vue {
        etape(&self.p).0
    }

    fn preparer_vitrines(&mut self) {
        self.vitrines = self.projets.iter().filter_map(|p| {
            let icone = if p.icone.is_empty() { JEU } else { &p.icone };
            let defaut;
            let fond = if p.fond.is_empty() {
                defaut = fond_par_defaut(p.couleur, icone);
                &defaut
            } else {
                &p.fond
            };
            Some(Vitrine { jeu: p.jeu.clone(), fond: texture(&self.ctx, &format!("fond {}", p.jeu), fond)?, icone: texture(&self.ctx, &format!("icone {}", p.jeu), icone)?, bande: bande(&p.fond) })
        }).collect();
        self.montre = if self.projets.iter().any(|p| p.jeu == self.p.jeu) { self.p.jeu.clone() } else { self.projets.first().map_or(String::new(), |p| p.jeu.clone()) };
    }

    /// Opens a game from the home page; what was typed in the current one stays.
    fn choisir_jeu(&mut self, p: Projet) {
        if p.jeu == self.p.jeu {
            self.aller(self.etape());
        } else {
            self.garder();
            self.ouvrir(p);
        }
    }

    /// Resumes a game where its author left it.
    fn ouvrir(&mut self, p: Projet) {
        self.tourner_la_page();
        self.depot = p.depot.clone();
        self.cle_bonne = !p.jeton.is_empty();
        self.p = p;
        self.pref.jeu = self.p.jeu.clone();
        self.garder_pref();
        self.notes.clear();
        self.outils = Default::default();
        self.analyse = analyser(&self.p.dossier).ok();
        self.version = self.proposer();
        self.look_change();
        self.chercher_outils();
        self.chercher_details();
        self.aller(self.etape());
        let (jeu, d, vues) = (self.p.jeu.clone(), self.p.dossier.clone(), self.p.images_vues.clone());
        self.fil(move || Some(Msg::Images(jeu, images(&d, vues))));
    }

    fn nouveau_jeu(&mut self) {
        self.tourner_la_page();
        self.avant = std::mem::replace(&mut self.p, Projet::nouveau()).jeu;
        (self.analyse, self.outils, self.cle_bonne) = (None, Default::default(), false);
        self.depot.clear();
        self.notes.clear();
        self.look_change();
        self.aller(Vue::Jeu);
    }

    /// Leaves the first step; a game already started stays in the list.
    fn quitter(&mut self) {
        if self.projets.iter().any(|p| p.jeu == self.p.jeu) {
            self.garder();
            return self.aller(if self.p.pret { Vue::Reglages } else { Vue::Accueil });
        }
        if let Some(p) = self.projets.iter().find(|p| p.jeu == self.avant).or(self.projets.first()).cloned() {
            self.ouvrir(p);
        }
        self.aller(Vue::Accueil);
    }

    fn supprimer(&mut self) {
        if let Err(e) = self.p.oublier(&self.base) {
            return self.erreur = Some(e);
        }
        let fini = dit!("{} est supprimé du kit.", "{} is deleted from the kit.", self.p.nom.trim());
        self.projets = Projet::tous(&self.base);
        match self.projets.first().cloned() {
            Some(p) => {
                self.ouvrir(p);
                self.aller(Vue::Accueil);
            }
            None => self.nouveau_jeu(),
        }
        self.info = Some(fini);
    }

    /// The version written in Godot when it is new, otherwise the one after the last.
    fn proposer(&self) -> String {
        let v = self.analyse.as_ref().map_or("", |a| a.version.as_str());
        if version_sure(v) && !self.p.envois.iter().any(|e| e.version == v) {
            return v.into();
        }
        let nombres = |v: &str| v.split('.').map(|x| x.parse::<u64>().unwrap_or(0)).collect::<Vec<_>>();
        self.p.envois.iter().max_by_key(|e| nombres(&e.version)).map_or("0.1.0".into(), |e| version_suivante(&e.version))
    }

    fn look_change(&mut self) {
        let icone = if self.p.icone.is_empty() { JEU } else { &self.p.icone };
        if let Some(t) = texture(&self.ctx, "icone", icone) {
            self.icone = t;
        }
        self.couleurs = couleurs(&self.p.fond);
        self.fond_change();
    }

    fn fond_change(&mut self) {
        let icone = if self.p.icone.is_empty() { JEU } else { &self.p.icone };
        let defaut;
        let o = if self.p.fond.is_empty() {
            defaut = fond_par_defaut(self.p.couleur, icone);
            &defaut
        } else {
            &self.p.fond
        };
        self.bande = bande(&self.p.fond);
        if let Some(t) = texture(&self.ctx, "fond", o) {
            self.fond = t;
        }
    }

    fn lire_dossier(&mut self, p: PathBuf) {
        self.erreur = None;
        let vues = if self.p.numero == 0 { Default::default() } else { self.p.images_vues.clone() };
        self.fil(move || Some(Msg::Analyse(trouver_projet(&p).and_then(|d| analyser(&d).map(|a| (images(&d, vues), d, a))))));
    }

    /// Uses the pictures found in the game's `launcher` folder.
    fn prendre(&mut self, i: Images) {
        let l = match (&i.icone, &i.fond) {
            (Some(_), Some(_)) => dit!("Icône et image trouvées dans le dossier « launcher » de ton jeu.", "Icon and picture found in your game's “launcher” folder."),
            (Some(_), None) => dit!("Icône trouvée dans le dossier « launcher » de ton jeu.", "Icon found in your game's “launcher” folder."),
            (None, Some(_)) => dit!("Image trouvée dans le dossier « launcher » de ton jeu.", "Picture found in your game's “launcher” folder."),
            _ => String::new(),
        };
        self.erreur = i.erreur.or(self.erreur.take());
        self.p.images_vues = i.vues;
        if l.is_empty() {
            return;
        }
        let nouveau = i.fond.is_some() && self.p.numero == 0;
        self.p.icone = i.icone.unwrap_or(std::mem::take(&mut self.p.icone));
        self.p.fond = i.fond.unwrap_or(std::mem::take(&mut self.p.fond));
        self.look_change();
        if let Some(c) = self.couleurs.first().filter(|_| nouveau) {
            self.p.couleur = *c;
        }
        let l = if self.vue == Vue::Accueil { format!("{} : {l}", self.p.nom.trim()) } else { l };
        self.info = Some(if self.p.pret { l + &dit!(" Le nouveau look partira avec la prochaine publication.", " The new look goes out with your next version.") } else { l });
    }

    fn chercher_details(&mut self) {
        self.details = None;
        let d = self.p.dossier.clone();
        self.fil(move || Some(Msg::Details(d.clone(), details_et_voisins(&d))));
    }

    fn chercher_outils(&mut self) {
        self.cherche = true;
        let connus = self.projets.iter().map(|p| p.godot.clone()).collect();
        let (g, voulue) = (self.p.godot.clone(), self.analyse.as_ref().map_or(String::new(), |a| a.godot.clone()));
        self.fil(move || {
            let godot = if g.is_file() { Some(g) } else { trouver_godot(&voulue, connus) };
            let mut o = Outils { godot: godot.clone(), ..Default::default() };
            if let Some(g) = godot {
                match version_godot(&g) {
                    Ok(v) if !voulue.is_empty() && !v.starts_with(&format!("{voulue}.")) => o.erreur = Some(dit!("Ton jeu utilise Godot {voulue}, et j'ai trouvé la {v}.", "Your game uses Godot {voulue}, and I found {v}.")),
                    Ok(v) => (o.modeles, o.version) = (modeles_presents(&g, &v), v),
                    Err(e) => o.erreur = Some(e),
                }
            }
            Some(Msg::Outils(o))
        });
    }

    fn pret_a_exporter(&self) -> bool {
        self.outils.modeles && self.outils.erreur.is_none() && self.analyse.as_ref().is_some_and(|a| a.modele.is_some())
    }

    fn publier(&mut self, source: Source, version: String, notes: String) {
        if self.envoi.is_some() {
            return;
        }
        (self.erreur, self.info) = (None, None);
        let vide = match vide() {
            Ok(v) => v,
            Err(e) => return self.erreur = Some(e),
        };
        let suivi: Arc<Suivi> = Default::default();
        self.envoi = Some(suivi.clone());
        let (p, base) = (self.p.clone(), self.base.clone());
        self.fil(move || Some(Msg::Publie(Box::new(publication::publier(p, version.trim(), &notes, source, &vide, &base, &suivi)))));
    }

    fn verifier_cle(&mut self) {
        (self.occupe, self.erreur, self.cle_bonne) = (true, None, false);
        let (d, j, a) = (self.p.depot.clone(), self.p.jeton.clone(), self.p.accueil());
        self.fil(move || Some(Msg::Cle(GitHub::new(&d, &j).verifier(&a))));
    }

    fn recevoir(&mut self) {
        while let Ok(m) = self.rx.try_recv() {
            match m {
                Msg::Dossier(p) => self.lire_dossier(p),
                Msg::Analyse(Ok((i, d, a))) => {
                    if self.p.numero == 0 && d != self.p.dossier && !self.p.images_vues[1].is_empty() {
                        self.p.fond.clear(); // it belonged to the other folder
                    }
                    self.p.dossier = d;
                    self.info = None;
                    if self.vue == Vue::Jeu && self.p.numero == 0 {
                        self.p.nom = a.nom.chars().take(40).collect();
                        self.p.nommer();
                        self.p.icone = preparer_icone(a.icone.as_deref().unwrap_or(JEU)).unwrap_or_default();
                    }
                    self.analyse = Some(a);
                    self.version = self.proposer();
                    self.look_change();
                    self.prendre(i);
                    self.garder();
                    self.chercher_outils();
                    self.chercher_details();
                }
                Msg::Details(d, x) => {
                    if d == self.p.dossier {
                        self.details = Some(x);
                    }
                }
                Msg::Images(jeu, i) => {
                    if jeu == self.p.jeu && self.envoi.is_none() && (i.vues != self.p.images_vues || i.erreur.is_some()) {
                        self.prendre(i);
                        self.garder();
                    }
                }
                Msg::Analyse(Err(e)) => self.erreur = Some(e),
                Msg::Outils(o) => {
                    self.cherche = false;
                    if let Some(g) = o.godot.clone().filter(|_| o.erreur.is_none()) {
                        self.p.godot = g;
                        self.garder();
                    }
                    self.outils = o;
                }
                Msg::Icone(Ok(o)) => {
                    self.p.icone = o;
                    self.look_change();
                }
                Msg::Fond(Ok(o)) => {
                    self.p.fond = o;
                    self.look_change();
                    if let Some(c) = self.couleurs.first() {
                        self.p.couleur = *c;
                    }
                }
                Msg::Icone(Err(e)) | Msg::Fond(Err(e)) => self.erreur = Some(e),
                Msg::Depot(r) => {
                    self.occupe = false;
                    // two games in one repository: the players of the first would get lost
                    let r = r.and_then(|d| match self.projets.iter().find(|p| p.jeu != self.p.jeu && p.numero > 0 && p.depot.eq_ignore_ascii_case(&d)) {
                        Some(p) => Err(dit!("Ce dépôt sert déjà à {}. Il en faut un par jeu.", "{} already uses this repository. Each game needs its own.", p.nom.trim())),
                        None => Ok(d),
                    });
                    match r {
                        _ if self.vue != Vue::Ou => {} // the author went back meanwhile
                        Ok(d) => {
                            if d != self.p.depot {
                                (self.p.jeton, self.cle_bonne) = (String::new(), false);
                            }
                            (self.depot, self.p.depot) = (d.clone(), d);
                            self.garder();
                            self.aller(Vue::Cle);
                        }
                        Err(e) => self.erreur = Some(e),
                    }
                }
                Msg::DepotJeu(d, r) => {
                    // without an answer, both choices stay open: "Continue" checks again
                    if let (Ok(v), Some(j)) = (r, self.depot_jeu.as_mut().filter(|j| j.0 == d)) {
                        j.1 = Some(v.is_some());
                        if v.is_none() {
                            self.avec_jeu = Some(false);
                        }
                    }
                }
                Msg::Cle(r) => {
                    self.occupe = false;
                    match r {
                        Ok(()) => {
                            self.cle_bonne = true;
                            self.garder();
                        }
                        Err(e) => self.erreur = Some(e),
                    }
                }
                Msg::Publie(r) => {
                    let arrete = self.envoi.take().is_some_and(|s| s.arret.load(Relaxed));
                    let avant = self.p.numero;
                    // the disk knows what really went online, even when the last check failed
                    let p = match &*r {
                        Ok(p) => Some(p.clone()),
                        Err(_) => Projet::ouvrir(&self.base, &self.p.jeu).ok(),
                    };
                    if let Some(p) = p {
                        self.p = p;
                    }
                    self.projets = Projet::tous(&self.base);
                    let premiere = avant == 0 && self.p.numero > 0;
                    if self.p.numero > avant {
                        self.info = Some(dit!("La {} est en ligne.", "Version {} is online.", self.p.envois[0].version));
                        self.notes.clear();
                        self.version = self.proposer();
                    }
                    match *r {
                        Err(e) if e == ARRET || arrete => self.info = Some(dit!("Envoi arrêté. Rien n'a changé pour les joueurs.", "Upload stopped. Nothing changed for the players.")),
                        Err(e) if e == identique() => self.info = Some(e),
                        Err(e) => self.erreur = Some(e),
                        Ok(_) => {}
                    }
                    if premiere {
                        self.vue = Vue::EnLigne;
                    }
                }
                Msg::Sauvegarde(Ok(())) => {
                    self.p.sauvegarde = true;
                    self.garder();
                    self.info = Some(dit!("Copie enregistrée. Garde-la pour toi.", "Backup saved. Keep it to yourself."));
                }
                Msg::Sauvegarde(Err(e)) => self.erreur = Some(e),
                Msg::Restaure(r) => match *r {
                    Ok(p) => {
                        self.p = p;
                        self.garder();
                        self.ouvrir(self.p.clone());
                        if self.p.jeton.is_empty() && !self.p.depot.is_empty() {
                            self.aller(Vue::Cle);
                        }
                    }
                    Err(e) => self.erreur = Some(e),
                },
            }
        }
    }

    /// "Publish when I export": waits until Godot has finished writing.
    fn surveiller(&mut self) {
        if !self.p.auto || !self.p.pret || self.envoi.is_some() || self.essai_auto.0.elapsed() < Duration::from_secs(2) {
            return;
        }
        // read every time: Godot writes the path there when the user exports
        let Some(s) = modele(&self.p.dossier).and_then(|m| m.sortie) else {
            self.attend_export = true;
            return self.essai_auto.0 = Instant::now();
        };
        self.attend_export = false;
        let e = empreinte_export(&s);
        let stable = e.is_some() && e == self.essai_auto.1;
        self.essai_auto = (Instant::now(), e);
        if let Some(e) = e.filter(|e| stable && e.0 > self.p.export_vu.0) {
            self.p.export_vu = e; // a refused export is not tried again and again
            self.garder();
            self.version = if version_sure(self.version.trim()) { self.version.trim().into() } else { self.proposer() };
            self.publier(Source::Export(s), self.version.clone(), self.notes.clone());
        }
    }
}

// ---------------------------------------------------------------- drawing helpers
/// Paragraph with **bold** parts; returns the next y.
fn para(ui: &Ui, x: f32, y: f32, l: f32, t: &str, taille: f32, c: Color32) -> f32 {
    let g = ui.painter().layout_job(gras(t, taille, c, l));
    let h = g.size().y;
    ui.painter().galley(pos2(x, y), g, c);
    y + h
}

fn gras(t: &str, taille: f32, c: Color32, l: f32) -> egui::text::LayoutJob {
    let mut j = egui::text::LayoutJob::default();
    j.wrap.max_width = l;
    for (i, m) in t.split("**").enumerate() {
        j.append(m, 0.0, egui::TextFormat { font_id: police(taille, if i % 2 == 1 { "fort" } else { "texte" }), color: c, line_height: Some(taille * 1.42), ..Default::default() });
    }
    j
}

fn bloc(ui: &Ui, x: f32, y: f32, l: f32, t: &str, f: FontId, c: Color32) -> f32 {
    let g = ui.painter().layout(t.into(), f, c, l);
    let h = g.size().y;
    ui.painter().galley(pos2(x, y), g, c);
    y + h
}

/// Text that the mouse can select, for those who prefer Ctrl+C.
fn choisissable(ui: &mut Ui, r: Rect, j: egui::text::LayoutJob) {
    ui.scope_builder(egui::UiBuilder::new().max_rect(r).layout(egui::Layout::top_down(egui::Align::Min)), |ui| ui.add(egui::Label::new(j).selectable(true).wrap()));
}

/// The code, read only: one click selects all of it, never half.
fn code_choisissable(ui: &mut Ui, r: Rect, mut code: &str, f: FontId) {
    let e = ui.put(r, egui::TextEdit::singleline(&mut code).id_salt(("code", r.min.y as i32)).font(f).text_color(ENCRE).frame(egui::Frame::NONE).desired_width(r.width()).align(Align2::LEFT_CENTER));
    if e.clicked() || e.double_clicked() || e.triple_clicked() {
        if let Some(mut s) = egui::TextEdit::load_state(ui.ctx(), e.id) {
            let tout = egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(code.chars().count()));
            s.cursor.set_char_range(Some(tout));
            s.store(ui.ctx(), e.id);
        }
    }
}

fn etiquette_champ(ui: &Ui, x: f32, y: f32, t: &str) -> f32 {
    ui.painter().text(pos2(x, y), Align2::LEFT_TOP, t, police(17.0, "fort"), ENCRE);
    y + 29.0
}

/// Dark help bubble; its tip points up at `pointe`.
fn bulle(ui: &Ui, y: f32, t: &str, pointe: f32) -> f32 {
    let g = ui.painter().layout_job(gras(t, 15.5, Color32::from_rgb(0xea, 0xf2, 0xee), L - 36.0));
    let r = Rect::from_min_size(pos2(X, y), vec2(L, g.size().y + 26.0));
    let p = ui.painter();
    p.rect_filled(r, 12, ENCRE);
    p.add(Shape::convex_polygon(vec![pos2(pointe - 10.0, y + 1.0), pos2(pointe, y - 10.0), pos2(pointe + 10.0, y + 1.0)], ENCRE, Stroke::NONE));
    p.galley(r.min + vec2(18.0, 13.0), g, IVOIRE);
    r.max.y
}

fn avis(ui: &Ui, x: f32, y: f32, l: f32, t: &str, mauvais: bool) -> f32 {
    let c = if mauvais { ROUGE } else { OK };
    let g = ui.painter().layout_job(gras(t, 16.0, c, l - 30.0));
    let h = g.size().y;
    if mauvais {
        ui.painter().circle_filled(pos2(x + 10.0, y + 12.0), 10.0, c);
        ui.painter().text(pos2(x + 10.0, y + 12.0), Align2::CENTER_CENTER, "!", police(15.0, "fort"), Color32::WHITE);
    } else {
        coche(ui.painter(), pos2(x + 10.0, y + 11.0), 16.0, c);
    }
    ui.painter().galley(pos2(x + 30.0, y), g, c);
    y + h.max(24.0)
}

/// Round "?" that opens a bubble.
fn question(ui: &mut Ui, c: Pos2, r: f32, ouvert: &mut bool) {
    let i = ui.interact(Rect::from_center_size(c, vec2(r, r) * 2.6), ui.scope_id().with(("aide", c.x as i32, c.y as i32)), Sense::click());
    i.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, dit!("Aide", "Help")));
    let p = ui.painter();
    p.circle_filled(c, r, if i.hovered() || *ouvert { ORANGE } else { MAT });
    p.text(c, Align2::CENTER_CENTER, "?", police(r * 1.3, "fort"), if i.hovered() || *ouvert { ENCRE } else { Color32::WHITE });
    if i.has_focus() {
        p.circle_stroke(c, r + 4.0, Stroke::new(2.0, ENCRE));
    }
    if i.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if i.clicked() {
        *ouvert = !*ouvert;
    }
}

struct Champ<'a> {
    r: Rect,
    indice: &'a str,
    max: usize,
    secret: bool,
    lignes: bool,
}

fn champ(ui: &mut Ui, v: &mut String, c: Champ) -> egui::Response {
    ui.painter().rect(c.r, 10, Color32::WHITE, Stroke::new(2.0, BORD), StrokeKind::Inside);
    let dedans = c.r.shrink2(vec2(14.0, if c.lignes { 10.0 } else { 4.0 }));
    let e = if c.lignes { egui::TextEdit::multiline(v) } else { egui::TextEdit::singleline(v) };
    let r = ui.put(dedans, e.id_salt(("champ", c.r.min.x as i32, c.r.min.y as i32)).hint_text(egui::RichText::new(c.indice).font(police(17.0, "texte")).color(Color32::from_rgb(0x66, 0x7a, 0x73))).font(police(18.0, "texte")).text_color(ENCRE).frame(egui::Frame::NONE)
        .password(c.secret).char_limit(c.max).desired_width(dedans.width()).min_size(dedans.size()).align(if c.lignes { Align2::LEFT_TOP } else { Align2::LEFT_CENTER }));
    if r.has_focus() {
        ui.painter().rect_stroke(c.r, 10, Stroke::new(2.0, ORANGE), StrokeKind::Inside);
        ui.painter().rect_stroke(c.r.expand(4.0), 14, Stroke::new(4.0, ORANGE.gamma_multiply(0.22)), StrokeKind::Inside);
    }
    r
}

fn boite(x: f32, y: f32, l: f32, h: f32) -> Rect {
    Rect::from_min_size(pos2(x, y), vec2(l, h))
}

/// Two big choices side by side: title, sentence, detail, possible. Returns the one clicked.
fn cartes(ui: &mut Ui, y: f32, choisie: Option<usize>, l: [(String, String, String, bool); 2]) -> Option<usize> {
    let large = (L - 16.0) / 2.0;
    let mut clic = None;
    for (i, (t, d, g, possible)) in l.iter().enumerate() {
        let r = boite(X + i as f32 * (large + 16.0), y, large, 132.0);
        let ici = choisie == Some(i);
        let e = ui.interact(r, ui.scope_id().with(("carte", i)), if *possible { Sense::click() } else { Sense::hover() });
        e.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, *possible, ici, t));
        ui.painter().rect(r, 14, if *possible { Color32::WHITE } else { PAPIER }, Stroke::new(2.0, if ici { ORANGE } else if *possible { CARTE } else { FILET }), StrokeKind::Inside);
        if ici || e.has_focus() {
            ui.painter().rect_stroke(r.expand(4.0), 18, Stroke::new(4.0, ORANGE.gamma_multiply(0.25)), StrokeKind::Inside);
        }
        let encre = if *possible { ENCRE } else { DOUX };
        let q = bloc(ui, r.min.x + 20.0, y + 15.0, large - 36.0, t, police(22.0, "titre"), encre);
        para(ui, r.min.x + 20.0, q + 2.0, large - 34.0, d, 16.0, DOUX);
        ui.painter().text(pos2(r.min.x + 20.0, r.max.y - 22.0), Align2::LEFT_CENTER, g, police(15.0, "fort"), encre);
        if e.hovered() && *possible {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if e.clicked() {
            clic = Some(i);
        }
    }
    clic
}

fn il_y_a(t: u64) -> String {
    let s = maintenant().saturating_sub(t);
    match s {
        0..=89 => dit!("à l'instant", "just now"),
        90..=3599 => dit!("il y a {} min", "{} min ago", s / 60),
        3600..=86_399 => dit!("il y a {} h", "{} h ago", s / 3600),
        86_400..=172_799 => dit!("hier", "yesterday"),
        _ => dit!("il y a {} jours", "{} days ago", s / 86_400),
    }
}

/// Long path: the end tells the copies apart, so the middle goes.
fn chemin_court(p: &std::path::Path, n: usize) -> String {
    let t: Vec<char> = p.display().to_string().replace('/', "\\").chars().collect();
    if t.len() <= n { t.into_iter().collect() } else { t[..10].iter().chain(&['…']).chain(&t[t.len() - (n - 11)..]).collect() }
}

fn couper(t: &str, n: usize) -> String {
    let t = t.lines().next().unwrap_or("");
    if t.chars().count() <= n { t.into() } else { t.chars().take(n - 1).collect::<String>().trim_end().to_string() + "…" }
}

fn apercu_de(ui: &Ui, jeu: &Projet, fond: &egui::TextureHandle, bande: [u8; 3], notes: &str, version: &str, maj: bool) {
    let r = boite(34.0, 96.0, 432.0, 288.0);
    ui.painter().rect_filled(r.translate(vec2(0.0, 12.0)).shrink2(vec2(6.0, 0.0)), 12, MAT_SOMBRE);
    peindre(ui.painter(), r, fond, &Affiche {
        nom: jeu.nom.trim(), titre_visible: jeu.titre_visible, couleur: jeu.couleur, bande,
        surtitre: if maj { dit!("Nouveautés {version}", "What's new in {version}") } else { format!("Version {version}") },
        notes: notes.into(), ligne: if maj { version_dispo(version, maintenant()) } else { dit!("Prêt à installer", "Ready to install") },
        detail: String::new(), alerte: false, bouton: if maj { dit!("METTRE À JOUR", "UPDATE") } else { dit!("INSTALLER", "INSTALL") }, actif: true, survol: false, progression: None,
    });
}

/// Folder, repository and access of a game, on the mat.
fn fiche_de(ui: &Ui, p: &Projet) {
    ui.painter().rect_filled(boite(24.0, 410.0, 452.0, 104.0), 0, MAT);
    for (i, (t, v)) in [(dit!("Dossier", "Folder"), chemin_court(&p.dossier, 44)), ("GitHub".into(), if p.depot.is_empty() { dit!("pas encore choisi", "not chosen yet") } else { couper(&p.depot, 44) }), (dit!("Joueurs", "Players"), if p.potes { dit!("seulement mes potes", "only my friends") } else { dit!("tout le monde", "everyone") })].iter().enumerate() {
        let y = 430.0 + i as f32 * 30.0;
        ui.painter().text(pos2(34.0, y), Align2::LEFT_CENTER, t, police(15.0, "texte"), Color32::from_rgb(0xb5, 0xd9, 0xcf));
        ui.painter().text(pos2(106.0, y), Align2::LEFT_CENTER, v, police(15.0, "fort"), IVOIRE);
    }
}

/// Where the author left a game, and the number of that step.
fn etape(p: &Projet) -> (Vue, usize) {
    if p.pret { (Vue::Tableau, 6) } else if p.depot.is_empty() { (Vue::Look, 2) } else if p.jeton.is_empty() { (Vue::Cle, 4) } else { (Vue::Envoi, 5) }
}

impl Kit {
    fn barre(&mut self, ui: &mut Ui) {
        let r = boite(0.0, 0.0, 1200.0, 38.0);
        let i = ui.interact(r, ui.scope_id().with("barre"), Sense::click_and_drag());
        if i.drag_started() {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }
        let p = ui.painter();
        p.rect_filled(r, 0, ENCRE);
        p.image(self.logo.id(), boite(11.0, 6.0, 26.0, 26.0), ENTIER, Color32::WHITE);
        let n = p.text(pos2(46.0, 19.0), Align2::LEFT_CENTER, PRODUIT, police(15.0, "demi"), IVOIRE);
        let n = p.text(pos2(n.max.x + 7.0, 19.0), Align2::LEFT_CENTER, VERSION, police(15.0, "fort"), Color32::from_rgb(0xff, 0xb3, 0x9f));
        p.text(pos2(n.max.x + 12.0, 19.0), Align2::LEFT_CENTER, SIGNATURE, police(14.0, "texte"), Color32::from_rgb(0x9f, 0xbc, 0xb3));
        if lien(ui, pos2(1082.0, 19.0), Align2::RIGHT_CENTER, if anglais() { "Français" } else { "English" }, 14.5, IVOIRE) {
            choisir_langue(anglais());
            self.pref.francais = !anglais();
            (self.erreur, self.info) = (None, None);
            self.garder_pref();
        }
        let libre = self.envoi.is_none() && !self.occupe;
        let (t, neuf) = match &*self.maj.lock().unwrap() {
            Maj::Rien => (String::new(), None),
            Maj::Dispo(n) => (dit!("Mettre le kit à jour ({})", "Update the kit ({})", n.version), Some(n.clone())),
            Maj::Charge(s) => (dit!("Mise à jour du kit : {} %", "Updating the kit: {}%", s.fait.load(Relaxed) * 100 / s.total.load(Relaxed).max(1)), None),
            Maj::Recu(..) => (dit!("Le kit redémarre", "The kit is restarting"), None),
        };
        if !t.is_empty() {
            let l = ui.painter().layout_no_wrap(t.clone(), police(14.5, "fort"), IVOIRE).size().x + 34.0;
            if bouton(ui, boite(1000.0 - l, 5.0, l, 28.0), &t, 14.5, Genre::Plein, libre && neuf.is_some(), &plein()) {
                self.mettre_a_jour(neuf.unwrap());
            }
            ui.ctx().request_repaint_after(Duration::from_millis(200));
        }
        for (k, x) in [(0, 1108.0), (1, 1154.0)] {
            let b = boite(x, 0.0, 46.0, 38.0);
            let i = ui.interact(b, ui.scope_id().with(("fenetre", k)), Sense::click());
            i.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, if k == 0 { dit!("Réduire", "Minimize") } else { dit!("Fermer", "Close") }));
            if i.hovered() {
                ui.painter().rect_filled(b, 0, if k == 0 { DOUX } else { Color32::from_rgb(0xc4, 0x2b, 0x1c) });
            }
            let (c, s) = (b.center(), Stroke::new(1.5, IVOIRE));
            if k == 0 {
                ui.painter().hline(c.x - 6.0..=c.x + 6.0, c.y, s);
            } else {
                ui.painter().line_segment([c - vec2(5.5, 5.5), c + vec2(5.5, 5.5)], s);
                ui.painter().line_segment([c + vec2(-5.5, 5.5), c + vec2(5.5, -5.5)], s);
            }
            if i.clicked() {
                ui.ctx().send_viewport_cmd(if k == 0 { egui::ViewportCommand::Minimized(true) } else { egui::ViewportCommand::Close });
            }
        }
    }

    fn tapis(&self, ui: &Ui, legende: &str) {
        let r = boite(0.0, 38.0, 500.0, 712.0);
        let p = ui.painter().with_clip_rect(r);
        p.rect_filled(r, 0, MAT);
        for k in 0..15 {
            p.vline(24.5 + 50.0 * k as f32, r.y_range(), Stroke::new(1.0, QUADRILLAGE));
            p.hline(r.x_range(), 68.5 + 50.0 * k as f32, Stroke::new(1.0, QUADRILLAGE));
        }
        let g = p.layout_no_wrap(legende.into(), police(16.0, "texte"), Color32::from_rgb(0xd6, 0xea, 0xe3));
        p.rect_filled(Rect::from_min_size(pos2(34.0, 62.0), g.size() + vec2(10.0, 4.0)), 0, MAT);
        p.galley(pos2(34.0, 64.0), g, IVOIRE);
    }

    fn apercu(&self, ui: &Ui, notes: &str, version: &str, maj: bool) {
        apercu_de(ui, &self.p, &self.fond, self.bande, notes, version, maj);
    }

    /// The model-kit frame: each finished step is a painted part.
    fn grappe(&self, ui: &Ui, n: usize) {
        let p = ui.painter();
        let o = pos2(34.0, 586.0);
        p.rect_stroke(Rect::from_min_size(o + vec2(4.0, 4.0), vec2(424.0, 96.0)), 16, Stroke::new(7.0, IVOIRE), StrokeKind::Middle);
        for (i, nom) in [dit!("Jeu", "Game"), dit!("Look", "Look"), dit!("GitHub", "GitHub"), dit!("Clé", "Key"), dit!("Launcher", "Launcher")].iter().enumerate() {
            let c = o + vec2(48.0 + i as f32 * 84.0, 52.0);
            p.vline(c.x, o.y + 4.0..=o.y + 22.0, Stroke::new(5.0, IVOIRE));
            p.vline(c.x, o.y + 82.0..=o.y + 100.0, Stroke::new(5.0, IVOIRE));
            let (fait, ici) = (i + 1 < n, i + 1 == n);
            let r = Rect::from_center_size(c, vec2(64.0, 64.0));
            p.rect_filled(r, 12, if fait { ORANGE } else if ici { Color32::WHITE } else { MAT_SOMBRE });
            if fait || ici {
                p.rect_stroke(r, 12, Stroke::new(4.0, ORANGE), StrokeKind::Middle);
            } else {
                let k = r.shrink(1.0);
                let coins = [k.left_top(), k.right_top(), k.right_bottom(), k.left_bottom(), k.left_top()];
                p.extend(Shape::dashed_line(&coins, Stroke::new(3.0, IVOIRE.gamma_multiply(0.85)), 6.0, 5.0));
            }
            let u = i as f32 / 5.0;
            p.image(self.dessins.id(), Rect::from_center_size(c, vec2(50.0, 50.0)), Rect::from_min_max(pos2(u, 0.0), pos2(u + 0.2, 1.0)), if fait { Color32::from_rgb(0x3a, 0x0d, 0x02) } else if ici { ENCRE } else { Color32::from_rgb(0x8f, 0xc0, 0xb3) });
            p.text(o + vec2(48.0 + i as f32 * 84.0, 124.0), Align2::CENTER_CENTER, nom, police(15.0, if ici { "fort" } else { "texte" }), if fait || ici { Color32::WHITE } else { Color32::from_rgb(0xb5, 0xd9, 0xcf) });
        }
    }

    /// Small line, big title, sentence; returns the next y.
    fn entete(&self, ui: &Ui, etape: usize, titre: &str, intro: &str) -> f32 {
        if etape > 0 && !self.p.pret {
            ui.painter().text(pos2(X, 72.0), Align2::LEFT_TOP, dit!("Étape {etape} sur 5", "Step {etape} of 5"), police(15.5, "texte"), DOUX);
        }
        let y = bloc(ui, X, 96.0, L, titre, police(41.0, "titre"), ENCRE);
        if intro.is_empty() { y } else { para(ui, X, y + 8.0, L, intro, 17.0, DOUX) }
    }

    fn retour(&mut self, ui: &mut Ui, v: Vue) {
        if lien(ui, pos2(X, PIED + 26.0), Align2::LEFT_CENTER, &dit!("Retour", "Back"), 17.0, DOUX) {
            self.garder();
            self.aller(v);
        }
    }

    fn suite(&self, ui: &mut Ui, t: &str, actif: bool) -> bool {
        bouton(ui, boite(X + L - 190.0, PIED, 190.0, 52.0), t, 19.0, Genre::Plein, actif, &plein())
    }

    fn messages(&self, ui: &Ui, y: f32) -> f32 {
        match (&self.erreur, &self.info) {
            (Some(e), _) => avis(ui, X, y, L, e, true),
            (_, Some(i)) => avis(ui, X, y, L, i, false),
            _ => y,
        }
    }

    // ------------------------------------------------------------ the five steps
    fn vue_jeu(&mut self, ui: &mut Ui) {
        self.tapis(ui, &dit!("Ton launcher se construit ici", "Your launcher is built here"));
        let analyse = self.analyse.clone();
        if analyse.is_some() {
            self.apercu(ui, "", "0.1.0", false);
        } else {
            let r = boite(34.0, 96.0, 432.0, 288.0);
            ui.painter().rect_filled(r, 0, MAT);
            let c = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()];
            ui.painter().extend(Shape::dashed_line(&c, Stroke::new(4.0, Color32::from_rgb(0x8f, 0xc0, 0xb3)), 12.0, 9.0));
            ui.painter().text(r.center() - vec2(0.0, 16.0), Align2::CENTER_CENTER, dit!("Encore vide", "Still empty"), police(27.0, "demi"), IVOIRE);
            ui.painter().text(r.center() + vec2(0.0, 16.0), Align2::CENTER_CENTER, dit!("Il se remplit à chaque étape", "It fills up at every step"), police(17.0, "texte"), IVOIRE);
        }
        self.grappe(ui, 1);
        let y = if analyse.is_some() {
            self.entete(ui, 1, &dit!("C'est bien celui-ci ?", "Is this the right one?"), &dit!("Regarde le dossier, la version et la date avant de continuer.", "Check the folder, the version and the date before you continue."))
        } else {
            self.entete(ui, 1, &dit!("Montre-moi ton jeu", "Show me your game"), &dit!("Choisis le dossier de ton projet Godot. Le kit y trouve tout seul le nom, l'icône et la version.", "Pick your Godot project folder. The kit finds the name, the icon and the version on its own."))
        } + 22.0;
        let choisir = |s: &mut Self| {
            s.fil(|| rfd::FileDialog::new().set_title(dit!("Le dossier de ton projet Godot", "Your Godot project folder")).pick_folder().map(Msg::Dossier));
        };
        let mut y = y;
        if let Some(a) = &analyse {
            let r = boite(X, y, L, 178.0);
            ui.painter().rect(r, 14, Color32::WHITE, Stroke::new(2.0, CARTE), StrokeKind::Inside);
            ui.painter().image(self.icone.id(), boite(X + 16.0, y + 14.0, 44.0, 44.0), ENTIER, Color32::WHITE);
            ui.painter().text(pos2(X + 74.0, y + 36.0), Align2::LEFT_CENTER, couper(&self.p.nom, 28), police(23.0, "demi"), ENCRE);
            if bouton(ui, boite(X + L - 128.0, y + 14.0, 112.0, 44.0), &dit!("Changer", "Change"), 16.0, Genre::Contour, true, &plein()) {
                choisir(self);
            }
            let version = if version_sure(&a.version) { dit!("{}, écrite dans Godot", "{}, set in Godot", a.version) } else { dit!("pas écrite dans Godot, le kit propose {}", "not set in Godot, the kit suggests {}", self.version) };
            let (modifie, contenu) = match &self.details {
                None => ("…".into(), "…".into()),
                Some(d) => (if d.modifie == 0 { "?".into() } else { format!("{} ({})", il_y_a(d.modifie), couper(&d.dernier, 34)) }, dit!("{} scènes, {} scripts", "{} scenes, {} scripts", d.scenes, d.scripts)),
            };
            for (i, (t, v)) in [(dit!("Dossier", "Folder"), chemin_court(&self.p.dossier, 58)), ("Version".into(), version), (dit!("Modifié", "Changed"), modifie), (dit!("Contenu", "Content"), contenu)].iter().enumerate() {
                let y = y + 80.0 + i as f32 * 25.0;
                ui.painter().text(pos2(X + 18.0, y), Align2::LEFT_CENTER, t, police(15.0, "texte"), DOUX);
                ui.painter().text(pos2(X + 88.0, y), Align2::LEFT_CENTER, v, police(15.0, "fort"), ENCRE);
            }
            y = self.controles(ui, y + 194.0, a);
            if let Some((n, quand)) = self.details.as_ref().and_then(|d| d.plus_recent.clone()) {
                y = avis(ui, X, y + 4.0, L, &dit!("Une autre copie de ce jeu est plus récente : **{}**, {}. Vérifie que tu as pris la bonne.", "Another copy of this game is newer: **{}**, {}. Make sure you picked the right one.", couper(&n, 40), il_y_a(quand)), true) - 4.0;
            }
        } else {
            let r = boite(X, y, L, 200.0);
            ui.painter().rect_filled(r, 16, Color32::WHITE);
            let k = r.shrink(1.5);
            let survol = ui.input(|i| !i.raw.hovered_files.is_empty());
            ui.painter().extend(Shape::dashed_line(&[k.left_top(), k.right_top(), k.right_bottom(), k.left_bottom(), k.left_top()], Stroke::new(3.0, if survol { ORANGE } else { BORD }), 9.0, 7.0));
            ui.painter().text(pos2(r.center().x, y + 62.0), Align2::CENTER_CENTER, dit!("Glisse le dossier ici", "Drop the folder here"), police(23.0, "demi"), ENCRE);
            if bouton(ui, boite(r.center().x - 115.0, y + 100.0, 230.0, 54.0), &dit!("Choisir le dossier", "Choose the folder"), 19.0, Genre::Plein, true, &plein()) {
                choisir(self);
            }
            y += 222.0;
            y = self.messages(ui, y).max(y);
            if self.erreur.is_some() || self.info.is_some() {
                y += 16.0;
            }
            question(ui, pos2(X + 12.0, y + 12.0), 11.0, &mut self.aide);
            if lien(ui, pos2(X + 32.0, y + 12.0), Align2::LEFT_CENTER, &dit!("Quel dossier exactement ?", "Which folder exactly?"), 17.0, ENCRE) {
                self.aide = !self.aide;
            }
            if self.aide {
                bulle(ui, y + 38.0, &dit!("Celui qui contient le fichier **project.godot**. C'est le dossier que tu ouvres dans Godot. S'il a un dossier **launcher** avec **icon.png** et **background.png**, le kit les prend tout seul.", "The one that contains the file **project.godot**. It is the folder you open in Godot. If it has a **launcher** folder with **icon.png** and **background.png**, the kit picks them up."), X + 12.0);
            }
        }
        if analyse.is_some() {
            self.messages(ui, y + 14.0);
        }
        if let Some(p) = ui.input(|i| i.raw.dropped_files.first().map(|f| f.path().to_path_buf())) {
            self.lire_dossier(p);
        }
        if self.projets.is_empty() {
            if lien(ui, pos2(X, PIED + 26.0), Align2::LEFT_CENTER, &dit!("Reprendre une copie de secours", "Restore a backup"), 17.0, DOUX) {
                self.restaurer();
            }
        } else if lien(ui, pos2(X, PIED + 26.0), Align2::LEFT_CENTER, &dit!("Retour", "Back"), 17.0, DOUX) {
            return self.quitter();
        }
        let pret = self.pret_a_exporter();
        if self.suite(ui, &dit!("Continuer", "Continue"), pret) {
            self.garder();
            self.aller(if self.p.pret { Vue::Reglages } else { Vue::Look });
        }
    }

    /// Godot, export preset, export templates: each line says how to fix it.
    fn controles(&mut self, ui: &mut Ui, mut y: f32, a: &Analyse) -> f32 {
        let o = self.outils.clone();
        let ligne = |ui: &Ui, y: f32, bon: bool, attente: bool, t: &str, d: &str, place: f32| {
            let c = pos2(X + 16.0, y + 15.0);
            if bon {
                ui.painter().circle_filled(c, 14.0, OK);
                coche(ui.painter(), c, 14.0, Color32::WHITE);
            } else {
                ui.painter().circle_stroke(c, 13.0, Stroke::new(2.5, if attente { BORD } else { ORANGE }));
                if !attente {
                    ui.painter().text(c, Align2::CENTER_CENTER, "!", police(18.0, "fort"), ROUGE);
                }
            }
            let y = bloc(ui, X + 46.0, y + 2.0, L - 46.0 - place, t, police(18.5, "demi"), ENCRE);
            if d.is_empty() { y + 18.0 } else { para(ui, X + 46.0, y + 1.0, L - 46.0 - place, d, 15.5, DOUX) + 16.0 }
        };
        let bon = o.godot.is_some() && o.erreur.is_none() && !o.version.is_empty();
        let t = if bon { format!("Godot {}", o.version.trim_end_matches(".stable")) } else if self.cherche { dit!("Je cherche Godot", "Looking for Godot") } else { dit!("Où est Godot ?", "Where is Godot?") };
        let d = if bon || self.cherche { String::new() } else { o.erreur.clone().unwrap_or(dit!("Choisis le programme que tu ouvres pour faire ton jeu.", "Pick the program you open to make your game.")) };
        let y0 = y;
        y = ligne(ui, y, bon, self.cherche, &t, &d, if bon || self.cherche { 0.0 } else { 150.0 });
        if !bon && !self.cherche && bouton(ui, boite(X + L - 130.0, y0, 130.0, 44.0), &dit!("Choisir", "Choose"), 16.0, Genre::Plein, true, &plein()) {
            self.choisir_godot();
        }
        let y0 = y;
        let bon2 = a.modele.is_some();
        y = ligne(ui, y, bon2, false, &if bon2 { dit!("Exportation Windows réglée", "Windows export is set up") } else { dit!("Exportation Windows à régler", "Windows export is not set up") },
            &if bon2 { String::new() } else { dit!("Le kit peut ajouter ce réglage à ton projet (fichier export_presets.cfg).", "The kit can add this setting to your project (file export_presets.cfg).") }, if bon2 { 0.0 } else { 150.0 });
        if !bon2 && bouton(ui, boite(X + L - 130.0, y0, 130.0, 44.0), &dit!("Ajouter", "Add it"), 16.0, Genre::Plein, true, &plein()) {
            match creer_modele(&self.p.dossier).and_then(|_| analyser(&self.p.dossier)) {
                Ok(a) => self.analyse = Some(a),
                Err(e) => self.erreur = Some(e),
            }
        }
        if bon {
            let y0 = y;
            y = ligne(ui, y, o.modeles, false, &if o.modeles { dit!("Modèles d'exportation installés", "Export templates installed") } else { dit!("Il manque les modèles d'exportation", "Export templates are missing") },
                &if o.modeles { String::new() } else { dit!("Dans Godot : **Éditeur**, **Gérer les modèles d'exportation**, puis **Télécharger et installer**.", "In Godot: **Editor**, **Manage Export Templates**, then **Download and Install**.") }, if o.modeles { 0.0 } else { 150.0 });
            if !o.modeles && bouton(ui, boite(X + L - 130.0, y0, 130.0, 44.0), &dit!("C'est fait", "Done"), 16.0, Genre::Plein, !self.cherche, &plein()) {
                self.chercher_outils();
            }
        }
        y
    }

    fn choisir_godot(&mut self) {
        let voulue = self.analyse.as_ref().map_or(String::new(), |a| a.godot.clone());
        self.fil(move || {
            let g = rfd::FileDialog::new().set_title("Godot").add_filter("Godot", &["exe"]).pick_file()?;
            let mut o = Outils { godot: Some(g.clone()), ..Default::default() };
            match version_godot(&g) {
                Ok(v) if !voulue.is_empty() && !v.starts_with(&format!("{voulue}.")) => o.erreur = Some(dit!("Ton jeu utilise Godot {voulue}, et celui-ci est la {v}.", "Your game uses Godot {voulue}, and this one is {v}.")),
                Ok(v) => (o.modeles, o.version) = (modeles_presents(&g, &v), v),
                Err(e) => o.erreur = Some(e),
            }
            Some(Msg::Outils(o))
        });
    }

    fn restaurer(&mut self) {
        self.fil(|| {
            let f = rfd::FileDialog::new().set_title(dit!("Ta copie de secours", "Your backup")).add_filter("AutoUpdate Launcher", &["aulbackup"]).pick_file()?;
            Some(Msg::Restaure(Box::new(Projet::restaurer(&f))))
        });
    }

    fn vue_look(&mut self, ui: &mut Ui) {
        self.tapis(ui, &dit!("Aperçu en direct", "Live preview"));
        self.apercu(ui, "", self.p.envois.first().map_or("0.1.0", |e| &e.version), false);
        self.grappe(ui, if self.p.pret { 6 } else { 2 });
        let mut y = self.entete(ui, 2, &dit!("Donne-lui un look", "Give it a look"), &dit!("Regarde à gauche : ce que tu changes apparaît tout de suite.", "Watch the left side: every change shows at once.")) + 20.0;
        y = etiquette_champ(ui, X, y, &dit!("Nom du jeu", "Game name"));
        if champ(ui, &mut self.p.nom, Champ { r: boite(X, y, L, 50.0), indice: "", max: 40, secret: false, lignes: false }).changed() {
            self.p.nommer();
        }
        y += 62.0;
        let c = ui.interact(boite(X, y, L, 30.0), ui.scope_id().with("titre visible"), Sense::click());
        c.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, self.p.titre_visible, dit!("Écrire le nom sur l'image", "Write the name on the picture")));
        let k = boite(X, y + 2.0, 26.0, 26.0);
        ui.painter().rect(k, 6, if self.p.titre_visible { MAT } else { Color32::WHITE }, Stroke::new(2.0, if self.p.titre_visible { MAT } else { BORD }), StrokeKind::Inside);
        if self.p.titre_visible {
            coche(ui.painter(), k.center(), 16.0, Color32::WHITE);
        }
        if c.has_focus() {
            ui.painter().rect_stroke(k.expand(3.0), 8, Stroke::new(2.0, ENCRE), StrokeKind::Inside);
        }
        ui.painter().text(pos2(X + 38.0, y + 15.0), Align2::LEFT_CENTER, dit!("Écrire le nom sur l'image", "Write the name on the picture"), police(17.0, "texte"), ENCRE);
        if c.clicked() {
            self.p.titre_visible ^= true;
        }
        y += 46.0;
        etiquette_champ(ui, X, y, &dit!("Icône", "Icon"));
        let x2 = X + 268.0;
        y = etiquette_champ(ui, x2, y, &dit!("Image de fond", "Background picture"));
        let (a, b) = (boite(X, y, 250.0, 78.0), boite(x2, y, L - 268.0, 78.0));
        for r in [a, b] {
            ui.painter().rect(r, 10, Color32::WHITE, Stroke::new(2.0, BORD), StrokeKind::Inside);
        }
        ui.painter().image(self.icone.id(), Rect::from_min_size(a.min + vec2(14.0, 13.0), vec2(52.0, 52.0)), ENTIER, Color32::WHITE);
        let v = Rect::from_min_size(b.min + vec2(14.0, 13.0), vec2(86.0, 52.0));
        image_ronde(ui.painter(), &self.fond, v, 6, couvrir(self.fond.resolution_vec2(), v.size()));
        let choisir = |titre: String| rfd::FileDialog::new().set_title(titre).add_filter("PNG, JPG, WebP", &["png", "jpg", "jpeg", "webp"]).pick_file();
        if bouton(ui, Rect::from_min_size(pos2(a.max.x - 128.0, y + 17.0), vec2(112.0, 44.0)), &dit!("Changer", "Change"), 16.0, Genre::Contour, true, &plein()) {
            self.fil(move || choisir(dit!("L'icône du jeu", "The game icon")).map(|f| Msg::Icone(std::fs::read(f).map_err(|e| e.to_string()).and_then(|o| preparer_icone(&o)))));
        }
        if bouton(ui, Rect::from_min_size(pos2(b.max.x - 128.0, y + 17.0), vec2(112.0, 44.0)), &if self.p.fond.is_empty() { dit!("Choisir", "Choose") } else { dit!("Changer", "Change") }, 16.0, if self.p.fond.is_empty() { Genre::Plein } else { Genre::Contour }, true, &plein()) {
            self.fil(move || choisir(dit!("L'image de fond", "The background picture")).map(|f| Msg::Fond(std::fs::read(f).map_err(|e| e.to_string()).and_then(|o| preparer_fond(&o)))));
        }
        y += 98.0;
        y = etiquette_champ(ui, X, y, &dit!("Couleur du bouton", "Button color"));
        for (i, c) in self.couleurs.clone().into_iter().enumerate() {
            let r = boite(X + i as f32 * 58.0, y + 4.0, 44.0, 44.0);
            let e = ui.interact(r, ui.scope_id().with(("couleur", i)), Sense::click());
            e.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, self.p.couleur == c, dit!("Couleur {}", "Color {}", i + 1)));
            ui.painter().rect_filled(r, 10, couleur(c));
            if self.p.couleur == c {
                ui.painter().rect_stroke(r.expand(6.0), 15, Stroke::new(3.0, ENCRE), StrokeKind::Inside);
            }
            if e.clicked() {
                self.p.couleur = c;
                self.fond_change();
            }
        }
        let x = X + 5.0 * 58.0 + 10.0;
        ui.painter().text(pos2(x, y + 26.0), Align2::LEFT_CENTER, dit!("ou la tienne :", "or your own:"), police(16.0, "texte"), DOUX);
        let r = boite(x + 104.0, y + 4.0, 44.0, 44.0);
        ui.scope_builder(egui::UiBuilder::new().max_rect(r), |ui| {
            ui.spacing_mut().interact_size = r.size();
            if ui.color_edit_button_srgb(&mut self.p.couleur).changed() {
                self.fond_change();
            }
        });
        self.messages(ui, y + 60.0);
        self.retour(ui, if self.p.pret { Vue::Reglages } else { Vue::Jeu });
        let bon = !self.p.nom.trim().is_empty();
        if self.suite(ui, &if self.p.pret { dit!("Garder", "Keep") } else { dit!("Continuer", "Continue") }, bon) {
            self.garder();
            let pret = self.p.pret;
            self.aller(if pret { Vue::Tableau } else { Vue::Qui });
            if pret {
                self.info = Some(dit!("Le nouveau look partira avec la prochaine publication.", "The new look goes out with your next version."));
            }
        }
    }

    fn vue_qui(&mut self, ui: &mut Ui) {
        self.tapis(ui, &dit!("Aperçu en direct", "Live preview"));
        self.apercu(ui, "", "0.1.0", false);
        self.grappe(ui, if self.p.pret { 6 } else { 3 });
        let mut y = self.entete(ui, 3, &dit!("Qui peut jouer ?", "Who can play?"), &dit!("Tu pourras changer d'avis plus tard, dans les réglages.", "You can change your mind later, in the settings.")) + 20.0;
        let l = (L - 16.0) / 2.0;
        if let Some(i) = cartes(ui, y, Some(self.p.potes as usize), [
            (dit!("Tout le monde", "Everyone"), dit!("Il suffit d'avoir ton launcher.", "Having your launcher is enough."), dit!("Aucun code", "No code"), true),
            (dit!("Seulement mes potes", "Only my friends"), dit!("Le jeu est verrouillé, il faut un code.", "The game is locked, players need a code."), dit!("Un code à leur donner", "One code to give them"), true),
        ]) {
            self.p.potes = i == 1;
        }
        y += 146.0;
        y = bulle(ui, y, &if self.p.potes {
            dit!("Le même code sert à tous tes potes et ne change pas d'une version à l'autre. Sans lui, les fichiers en ligne sont illisibles. **Un pote peut quand même le donner à quelqu'un.**", "All your friends share one code, and it stays the same from version to version. Without it, the files online cannot be read. **A friend can still pass it on.**")
        } else {
            dit!("N'importe qui peut télécharger le jeu, même sans ton message.", "Anyone can download the game, even without your message.")
        }, X + if self.p.potes { l * 1.5 + 16.0 } else { l * 0.5 }) + 20.0;
        if self.p.pret {
            self.messages(ui, y);
            self.retour(ui, Vue::Reglages);
            if self.suite(ui, &dit!("Garder", "Keep"), true) {
                self.garder();
                self.aller(Vue::Tableau);
                self.info = Some(dit!("Ce choix s'applique à la prochaine publication. Les anciennes versions ne changent pas.", "This applies to your next version. Older versions do not change."));
            }
            return;
        }
        self.messages(ui, y);
        self.retour(ui, Vue::Look);
        if self.suite(ui, &dit!("Continuer", "Continue"), true) {
            self.garder();
            self.aller(Vue::Ou);
        }
    }

    /// Where the versions go: the game's own repository, or a separate one that leaves it alone.
    fn vue_ou(&mut self, ui: &mut Ui) {
        self.tapis(ui, &dit!("Aperçu en direct", "Live preview"));
        self.apercu(ui, "", "0.1.0", false);
        self.grappe(ui, 3);
        let mut y = self.entete(ui, 3, &dit!("Où ranger tes versions ?", "Where should versions go?"), &dit!("Tes versions sont rangées sur GitHub, gratuitement. Seul le jeu exporté part en ligne, jamais ton projet Godot.", "Your versions are stored on GitHub, for free. Only the exported game goes online, never your Godot project.")) + 20.0;
        let jeu = self.depot_jeu.clone();
        if let Some((d, public)) = &jeu {
            let prive = *public == Some(false);
            let l = (L - 16.0) / 2.0;
            if let Some(i) = cartes(ui, y, self.avec_jeu.map(|a| !a as usize), [
                (dit!("Avec mon jeu", "With my game"), if prive { dit!("Impossible : ce dépôt est privé.", "Not possible: this repository is private.") } else { dit!("Dans le dépôt que tu as déjà.", "In the repository you already have.") }, couper(d, 30), !prive),
                (dit!("Dans un dépôt à part", "In a separate repository"), dit!("Celui de ton jeu reste comme il est.", "Your game's repository stays as it is."), dit!("Un dépôt à créer", "One repository to create"), true),
            ]) {
                (self.avec_jeu, self.erreur) = (Some(i == 0), None);
                if i == 1 && lire_depot(&self.depot).is_some_and(|x| x.eq_ignore_ascii_case(d)) {
                    self.depot.clear();
                }
            }
            y += 146.0;
            y = match self.avec_jeu {
                Some(true) => bulle(ui, y, &dit!("Le kit ajoute une entrée par version dans la partie **Releases** du dépôt, et une pour le launcher. **Il ne touche ni à ton code, ni à tes fichiers, ni à ta page d'accueil.** Si tu supprimes ces entrées, tes joueurs ne pourront plus se mettre à jour.", "The kit adds one entry per version in the **Releases** section of the repository, plus one for the launcher. **It does not touch your code, your files or your README.** If you delete these entries, your players can no longer update."), X + l * 0.5),
                Some(false) if prive => bulle(ui, y, &dit!("Tes joueurs ne peuvent rien télécharger depuis un dépôt privé. Avec un dépôt public rien que pour les versions, **ton code reste privé**.", "Players cannot download from a private repository. With a public one just for your versions, **your code stays private**."), X + l * 1.5 + 16.0),
                Some(false) => bulle(ui, y, &dit!("Le kit n'écrit **rien** dans le dépôt de ton jeu. Tout va dans un dépôt public séparé, rien que pour les versions.", "The kit writes **nothing** in your game's repository. Everything goes to a separate public one, just for your versions."), X + l * 1.5 + 16.0),
                None => y,
            } + 18.0;
        }
        let a_part = jeu.is_none() || self.avec_jeu == Some(false);
        let mut entree = false;
        if a_part {
            let t = dit!("Le dépôt pour tes versions", "The repository for your versions");
            etiquette_champ(ui, X, y, &t);
            let lq = ui.painter().layout_no_wrap(t, police(17.0, "fort"), ENCRE).size().x;
            question(ui, pos2(X + lq + 20.0, y + 11.0), 11.0, &mut self.aide);
            y += 30.0;
            let r = champ(ui, &mut self.depot, Champ { r: boite(X, y, L - 206.0, 52.0), indice: &dit!("Colle l'adresse du dépôt", "Paste the repository address"), max: 160, secret: false, lignes: false });
            entree = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if bouton(ui, boite(X + L - 194.0, y, 194.0, 52.0), &dit!("Créer sur GitHub", "Create on GitHub"), 17.0, Genre::Contour, true, &plein()) {
                ouvrir_adresse(&page_nouveau_depot(&(simplifier(&self.p.nom) + "-game"), self.p.nom.trim()));
                self.aide = true;
            }
            y += 64.0;
            // one thing at a time: the help takes the place of the message
            if self.aide && self.erreur.is_none() {
                bulle(ui, y, &dit!("Un dépôt, c'est un dossier sur GitHub. Clique sur **Créer sur GitHub**, laisse tout comme c'est, valide en bas de la page, puis copie l'adresse de la page ici.", "A repository is a folder on GitHub. Click **Create on GitHub**, leave everything as it is, confirm at the bottom of the page, then copy the page address here."), X + lq + 20.0);
            }
        }
        if !a_part || !self.aide || self.erreur.is_some() {
            self.messages(ui, y);
        }
        self.retour(ui, Vue::Qui);
        let d = match (&jeu, a_part) {
            (Some((d, _)), false) => self.avec_jeu.map(|_| d.clone()),
            _ => lire_depot(&self.depot),
        };
        let actif = d.is_some() && !self.occupe;
        if self.suite(ui, &if self.occupe { dit!("Je vérifie", "Checking") } else { dit!("Continuer", "Continue") }, actif) || (entree && actif) {
            (self.occupe, self.erreur) = (true, None);
            let d = d.unwrap();
            self.fil(move || Some(Msg::Depot(GitHub::depot_public(&d))));
        }
    }

    fn vue_cle(&mut self, ui: &mut Ui) {
        self.tapis(ui, &dit!("Ce que tu vas voir sur GitHub", "What you will see on GitHub"));
        self.page_github(ui);
        self.grappe(ui, if self.p.pret { 6 } else { 4 });
        let titre = dit!("Crée ta clé GitHub", "Create your GitHub key");
        let mut y = self.entete(ui, 4, &titre, "");
        let lq = ui.painter().layout_no_wrap(titre, police(41.0, "titre"), ENCRE).size().x;
        question(ui, pos2(X + lq + 30.0, 122.0), 15.0, &mut self.aide);
        y += 10.0;
        if self.aide {
            y = bulle(ui, y + 6.0, &dit!("**C'est quoi, une clé ?** Un mot de passe qui n'ouvre qu'un seul tiroir. Elle reste sur ton PC, jamais dans le launcher de tes potes.", "**What is a key?** A password that opens one drawer only. It stays on your PC, never inside your players' launcher."), X + lq + 30.0) + 18.0;
        } else {
            y = para(ui, X, y, L, &dit!("Elle permet au kit d'envoyer tes versions. Tu ne le fais qu'une fois.", "It lets the kit upload your versions. You only do this once."), 17.0, DOUX) + 22.0;
        }
        let depot = self.p.depot.split('/').next_back().unwrap_or("").to_string();
        for (i, (t, d)) in [
            (dit!("Ouvre la page de GitHub", "Open the GitHub page"), dit!("Le kit l'a déjà remplie pour toi.", "The kit has already filled it in for you.")),
            (dit!("Choisis « Only select repositories »", "Pick “Only select repositories”"), dit!("Puis **{depot}** dans la liste. Ne touche pas au reste.", "Then **{depot}** in the list. Leave the rest alone.")),
            (dit!("Clique sur « Generate token » et copie", "Click “Generate token” and copy"), dit!("GitHub ne montre la clé qu'une seule fois.", "GitHub shows the key only once.")),
        ].iter().enumerate() {
            let c = pos2(X + 22.0, y + 24.0);
            ui.painter().circle_filled(c, 22.0, ENCRE);
            ui.painter().text(c, Align2::CENTER_CENTER, (i + 1).to_string(), police(22.0, "titre"), Color32::WHITE);
            let place = if i == 0 { 180.0 } else { 0.0 };
            let q = bloc(ui, X + 60.0, y, L - 60.0 - place, t, police(19.5, "demi"), ENCRE);
            para(ui, X + 60.0, q, L - 60.0 - place, d, 16.0, DOUX);
            if i == 0 && bouton(ui, boite(X + L - 164.0, y + 1.0, 164.0, 46.0), &dit!("Ouvrir GitHub", "Open GitHub"), 17.0, if self.cle_bonne { Genre::Contour } else { Genre::Plein }, true, &plein()) {
                ouvrir_adresse(&page_nouvelle_cle(self.p.nom.trim(), &self.p.depot));
            }
            y += 66.0;
        }
        y = etiquette_champ(ui, X, y + 4.0, &dit!("Colle la clé ici", "Paste the key here"));
        let r = champ(ui, &mut self.p.jeton, Champ { r: boite(X, y, L - 134.0, 52.0), indice: "github_pat_…", max: 400, secret: true, lignes: false });
        if r.changed() {
            (self.cle_bonne, self.erreur) = (false, None);
        }
        if bouton(ui, boite(X + L - 122.0, y, 122.0, 52.0), &dit!("Coller", "Paste"), 17.0, Genre::Contour, !self.occupe, &plein()) {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::RequestPaste);
        }
        y += 62.0;
        if self.occupe {
            ui.painter().text(pos2(X, y), Align2::LEFT_TOP, dit!("J'essaie la clé…", "Trying the key…"), police(16.0, "texte"), DOUX);
        } else if self.cle_bonne {
            avis(ui, X, y, L, &dit!("Elle marche. Tu peux publier dans {depot}.", "It works. You can publish to {depot}."), false);
        } else {
            self.messages(ui, y);
        }
        self.retour(ui, if self.p.pret { Vue::Reglages } else { Vue::Ou });
        let peut = !self.p.jeton.trim().is_empty() && !self.occupe;
        if self.suite(ui, &if self.cle_bonne { dit!("Continuer", "Continue") } else { dit!("Essayer la clé", "Try the key") }, peut) {
            if self.cle_bonne {
                self.garder();
                self.aller(if self.p.pret { Vue::Tableau } else { Vue::Envoi });
            } else {
                self.p.jeton = self.p.jeton.trim().into();
                self.verifier_cle();
            }
        }
    }

    /// Drawing of GitHub's page with the two places that matter.
    fn page_github(&self, ui: &Ui) {
        let p = ui.painter();
        let (noir, gris, trait_) = (Color32::from_rgb(0x1f, 0x23, 0x28), Color32::from_rgb(0x59, 0x63, 0x6e), Stroke::new(1.0, Color32::from_rgb(0xd1, 0xd9, 0xe0)));
        let r = boite(34.0, 96.0, 432.0, 452.0);
        p.rect_filled(r.translate(vec2(0.0, 12.0)).shrink2(vec2(6.0, 0.0)), 12, MAT_SOMBRE);
        p.rect_filled(r, 12, Color32::WHITE);
        let x = r.min.x + 24.0;
        let t = |y: f32, dx: f32, t: &str, f: &str, c: Color32| {
            p.text(pos2(x + dx, r.min.y + y), Align2::LEFT_CENTER, t, police(15.0, f), c);
        };
        p.text(pos2(x, r.min.y + 32.0), Align2::LEFT_CENTER, "New fine-grained personal access token", police(18.0, "fort"), noir);
        p.hline(x..=r.max.x - 24.0, r.min.y + 54.0, trait_);
        let case = |y: f32, dx: f32, v: &str| {
            let c = Rect::from_min_max(pos2(x + dx, r.min.y + y), pos2(r.max.x - 24.0, r.min.y + y + 32.0));
            p.rect_stroke(c, 6, trait_, StrokeKind::Inside);
            p.text(c.left_center() + vec2(10.0, 0.0), Align2::LEFT_CENTER, v, police(15.0, "texte"), noir);
        };
        t(76.0, 0.0, "Token name", "fort", gris);
        case(90.0, 0.0, &couper(&dit!("Publier {}", "Publish {}", self.p.nom.trim()), 38));
        let numero = |c: Pos2, n: &str| {
            p.circle_filled(c, 18.0, ORANGE);
            p.text(c, Align2::CENTER_CENTER, n, police(20.0, "titre"), Color32::from_rgb(0x2b, 0x0a, 0x02));
        };
        let z = Rect::from_min_max(pos2(x - 10.0, r.min.y + 140.0), pos2(r.max.x - 14.0, r.min.y + 276.0));
        p.rect_stroke(z, 8, Stroke::new(4.0, ORANGE), StrokeKind::Inside);
        numero(z.right_top() + vec2(-4.0, 2.0), "2");
        t(161.0, 0.0, "Repository access", "fort", noir);
        for (y, v, ici) in [(186.0, "All repositories", false), (210.0, "Only select repositories", true)] {
            let c = pos2(x + 8.0, r.min.y + y);
            p.circle_stroke(c, 7.0, Stroke::new(1.5, if ici { Color32::from_rgb(0x09, 0x69, 0xda) } else { gris }));
            if ici {
                p.circle_filled(c, 4.0, Color32::from_rgb(0x09, 0x69, 0xda));
            }
            t(y, 24.0, v, "texte", noir);
        }
        case(228.0, 24.0, &couper(&self.p.depot, 36));
        t(300.0, 0.0, "Permissions", "fort", gris);
        case(314.0, 0.0, "Contents");
        p.text(pos2(r.max.x - 34.0, r.min.y + 330.0), Align2::RIGHT_CENTER, "Read and write", police(15.0, "texte"), noir);
        let b = Rect::from_min_size(pos2(x + 4.0, r.min.y + 380.0), vec2(142.0, 38.0));
        p.rect_filled(b, 6, Color32::from_rgb(0x1f, 0x88, 0x3d));
        p.text(b.center(), Align2::CENTER_CENTER, "Generate token", police(15.5, "fort"), Color32::WHITE);
        p.rect_stroke(b.expand(8.0), 10, Stroke::new(4.0, ORANGE), StrokeKind::Inside);
        numero(b.right_top() + vec2(12.0, -8.0), "3");
    }

    fn champ_version(&mut self, ui: &mut Ui, x: f32, y: f32) {
        champ(ui, &mut self.version, Champ { r: boite(x, y, 120.0, 50.0), indice: "0.1.0", max: 24, secret: false, lignes: false });
    }

    /// Four steps with a bar, and a way out until the last moment.
    fn avancement(&mut self, ui: &mut Ui, y: f32, compact: bool) {
        let Some(s) = self.envoi.clone() else { return };
        let (phase, f, t) = (s.phase.load(Relaxed), s.fait.load(Relaxed), s.total.load(Relaxed));
        let pas = if compact { 34.0 } else { 44.0 };
        for (i, nom) in [dit!("Export du jeu avec Godot", "Exporting the game with Godot"), dit!("Comparaison avec la version en ligne", "Comparing with the version online"), dit!("Envoi des changements", "Uploading what changed"), dit!("Vérification du launcher", "Checking the launcher")].iter().enumerate() {
            let n = i as u8 + 1;
            let c = pos2(X + 14.0, y + 14.0 + i as f32 * pas);
            if n < phase {
                ui.painter().circle_filled(c, 13.0, OK);
                coche(ui.painter(), c, 13.0, Color32::WHITE);
            } else {
                ui.painter().circle_stroke(c, 11.5, Stroke::new(3.0, if n == phase { ORANGE } else { FILET }));
                if n == phase {
                    let a = ui.input(|i| i.time) as f32 * 4.0;
                    let arc: Vec<Pos2> = (0..12).map(|k| c + 11.5 * egui::Vec2::angled(a + k as f32 * 0.2)).collect();
                    ui.painter().add(Shape::line(arc, Stroke::new(3.5, ENCRE)));
                }
            }
            ui.painter().text(pos2(X + 40.0, c.y), Align2::LEFT_CENTER, nom, police(18.0, if n == phase { "fort" } else { "texte" }), if n <= phase { ENCRE } else { DOUX });
        }
        let y = y + 4.0 * pas + 6.0;
        let piste = boite(X, y, L, 12.0);
        ui.painter().rect_filled(piste, 6, FILET);
        if t > 0 && (phase == PREPARER || phase == ENVOYER) {
            ui.painter().rect_filled(boite(X, y, (L * (f as f32 / t as f32).min(1.0)).max(12.0), 12.0), 6, ORANGE);
        }
        let mo = |o: u64| if anglais() { format!("{:.1} MB", o as f64 / 1e6) } else { format!("{:.1} Mo", o as f64 / 1e6).replace('.', ",") };
        if phase == ENVOYER {
            ui.painter().text(pos2(X, y + 32.0), Align2::LEFT_CENTER, dit!("{} sur {}", "{} of {}", mo(f), mo(t)), police(16.0, "texte"), DOUX);
        }
        if phase < CONTROLE && !s.arret.load(Relaxed) {
            if lien(ui, pos2(X + L, y + 32.0), Align2::RIGHT_CENTER, &dit!("Arrêter", "Stop"), 16.0, DOUX) {
                s.arret.store(true, Relaxed);
            }
        } else if s.arret.load(Relaxed) {
            ui.painter().text(pos2(X + L, y + 32.0), Align2::RIGHT_CENTER, dit!("J'arrête…", "Stopping…"), police(16.0, "texte"), DOUX);
        }
        ui.ctx().request_repaint_after(Duration::from_millis(40));
    }

    fn vue_envoi(&mut self, ui: &mut Ui) {
        self.tapis(ui, &dit!("Aperçu en direct", "Live preview"));
        let (n, v) = (self.notes.clone(), self.version.clone());
        self.apercu(ui, n.trim(), v.trim(), false);
        self.grappe(ui, 5);
        let y = self.entete(ui, 5, &dit!("Première mise en ligne", "Time to go online"), &dit!("Un clic, et le kit exporte ton jeu, l'envoie et fabrique ton launcher.", "One click: the kit exports your game, uploads it and builds your launcher.")) + 22.0;
        if self.envoi.is_some() {
            return self.avancement(ui, y, false);
        }
        etiquette_champ(ui, X + 144.0, y, &dit!("Un mot pour tes joueurs", "A word for your players"));
        let y = etiquette_champ(ui, X, y, "Version");
        self.champ_version(ui, X, y);
        champ(ui, &mut self.notes, Champ { r: boite(X + 144.0, y, L - 144.0, 98.0), indice: &dit!("Si tu veux", "If you like"), max: 300, secret: false, lignes: true });
        let y = y + 122.0;
        if bouton(ui, boite(X, y, L, 92.0), &dit!("Mettre en ligne", "Go online"), 38.0, Genre::Plein, self.pret_a_exporter() && version_sure(self.version.trim()), &plein()) {
            self.publier(Source::Godot, self.version.clone(), self.notes.clone());
        }
        let y = y + 112.0;
        if !self.pret_a_exporter() && !self.cherche {
            avis(ui, X, y, L, &dit!("Il manque quelque chose pour exporter. Reviens à l'étape 1.", "Something is missing to export. Go back to step 1."), true);
        } else if self.erreur == Some(autre_jeu()) {
            let y = self.messages(ui, y) + 8.0;
            let y = para(ui, X, y, L, &dit!("C'est le même jeu et tu as une copie de secours ? Reprends-la plutôt. Sinon, tu peux repartir à zéro ici : ceux qui avaient l'ancien launcher devront télécharger le nouveau.", "Same game, and you have a backup? Restore it instead. Otherwise you can start again here: anyone with the old launcher will need to download the new one."), 16.0, DOUX) + 14.0;
            if bouton(ui, boite(X, y, 250.0, 46.0), &dit!("Repartir à zéro ici", "Start again here"), 17.0, Genre::Contour, true, &plein()) {
                self.p.repartir = true;
                self.publier(Source::Godot, self.version.clone(), self.notes.clone());
                self.p.repartir = false;
            }
        } else {
            self.messages(ui, y);
        }
        self.retour(ui, if self.pret_a_exporter() { Vue::Cle } else { Vue::Jeu });
    }

    fn copier(&mut self, ui: &Ui, quoi: &'static str) {
        ui.ctx().copy_text(if quoi == "code" { self.p.code.clone() } else { self.p.message() });
        self.copie = Some((quoi, Instant::now()));
    }

    /// Label of a copy button: says "Copied!" for a moment.
    fn dire_copie(&self, ui: &Ui, quoi: &str, t: String) -> String {
        if !self.copie.is_some_and(|c| c.0 == quoi && c.1.elapsed() < Duration::from_secs(3)) {
            return t;
        }
        ui.ctx().request_repaint_after(Duration::from_millis(500));
        dit!("Copié !", "Copied!")
    }

    /// The message for the players, always written from the current link and code.
    fn invitation(&mut self, ui: &mut Ui, y: f32) -> f32 {
        let j = gras(&self.p.message(), 15.5, ENCRE, L - 40.0);
        let h = ui.painter().layout_job(j.clone()).size().y;
        let r = boite(X, y, L, h + 30.0);
        ui.painter().rect_filled(r, egui::CornerRadius { nw: 4, ne: 16, sw: 16, se: 16 }, Color32::from_rgb(0xe6, 0xef, 0xe9));
        choisissable(ui, boite(X + 20.0, y + 15.0, L - 40.0, h), j);
        let y = r.max.y + 16.0;
        let t = self.dire_copie(ui, "message", dit!("Copier le message", "Copy the message"));
        if bouton(ui, boite(X, y, 230.0, 52.0), &t, 18.0, Genre::Plein, true, &plein()) {
            self.copier(ui, "message");
        }
        if bouton(ui, boite(X + 246.0, y, 230.0, 52.0), &dit!("Voir le fichier", "Show the file"), 18.0, Genre::Contour, true, &plein()) {
            montrer_fichier(&self.p.lanceur_pret(&self.base));
        }
        y + 52.0
    }

    fn vue_inviter(&mut self, ui: &mut Ui) {
        if self.envoi.is_some() {
            return self.aller(Vue::Tableau); // an automatic publication has just started
        }
        self.tapis(ui, &dit!("Le launcher de ce jeu", "This game's launcher"));
        self.apercu(ui, "", self.p.envois.first().map_or("0.1.0", |e| e.version.as_str()), false);
        fiche_de(ui, &self.p);
        let y = bloc(ui, X, 66.0, L, &dit!("Inviter un joueur", "Invite a player"), police(38.0, "titre"), ENCRE);
        let mut y = para(ui, X, y + 4.0, L, &dit!("Pour un nouveau joueur, ou pour quelqu'un qui a perdu le message.", "For a new player, or for someone who lost the message."), 17.0, DOUX) + 14.0;
        if self.en_attente {
            y = avis(ui, X, y, L, &self.dire_attente(), true) + 14.0;
        }
        y = self.invitation(ui, y) + 22.0;
        if self.p.potes {
            ui.painter().hline(X..=X + L, y, Stroke::new(1.0, FILET));
            ui.painter().text(pos2(X, y + 14.0), Align2::LEFT_TOP, dit!("Juste le code", "Just the code"), police(18.5, "demi"), ENCRE);
            code_choisissable(ui, boite(X, y + 38.0, 260.0, 26.0), &self.p.code, police(18.0, "fort"));
            let t = self.dire_copie(ui, "code", dit!("Copier le code", "Copy the code"));
            if bouton(ui, boite(X + L - 166.0, y + 18.0, 166.0, 44.0), &t, 16.0, Genre::Contour, true, &plein()) {
                self.copier(ui, "code");
            }
        }
        if lien(ui, pos2(X, PIED + 40.0), Align2::LEFT_CENTER, &dit!("Retour", "Back"), 17.0, DOUX) || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.aller(self.origine);
        }
    }

    fn dire_attente(&self) -> String {
        if self.p.potes {
            dit!("Ce code ne marche pas encore. Publie d'abord une version, puis envoie-le.", "This code does not work yet. Publish a version first, then send it.")
        } else {
            dit!("Le jeu demande encore un code. Il s'ouvre à tout le monde à ta prochaine publication.", "The game still asks for a code. It opens to everyone with your next version.")
        }
    }

    fn vue_en_ligne(&mut self, ui: &mut Ui) {
        self.tapis(ui, &dit!("Terminé", "All done"));
        let (n, v) = self.p.envois.first().map_or(Default::default(), |e| (e.notes.clone(), e.version.clone()));
        self.apercu(ui, &n, &v, false);
        self.grappe(ui, 6);
        ui.painter().text(pos2(X, 72.0), Align2::LEFT_TOP, dit!("Étape 5 sur 5", "Step 5 of 5"), police(15.5, "texte"), DOUX);
        let y = bloc(ui, X, 96.0, L, &dit!("C'est en ligne !", "You are online!"), police(41.0, "titre"), ENCRE);
        let mut y = para(ui, X, y + 6.0, L, &dit!("Envoie ce message à tes joueurs, une seule fois. Après, tout se met à jour tout seul.", "Send this message to your players, once. After that, everything updates on its own."), 17.0, DOUX) + 16.0;
        if self.erreur.is_some() {
            y = self.messages(ui, y) + 12.0;
        }
        self.invitation(ui, y);
        if bouton(ui, boite(X + L - 190.0, PIED + 4.0, 190.0, 52.0), &dit!("Terminer", "Finish"), 19.0, Genre::Contour, true, &plein()) {
            self.aller(Vue::Tableau);
        }
    }

    // ------------------------------------------------------------ everyday screen
    fn vue_tableau(&mut self, ui: &mut Ui) {
        self.tapis(ui, &dit!("Ce que tes joueurs verront", "What your players will see"));
        let (n, v) = (self.notes.clone(), self.version.clone());
        self.apercu(ui, if n.trim().is_empty() { "" } else { n.trim() }, v.trim(), true);
        let r = boite(34.0, 420.0, 432.0, 306.0);
        ui.painter().rect_filled(r, 0, MAT);
        ui.painter().text(pos2(34.0, 432.0), Align2::LEFT_CENTER, dit!("Déjà en ligne", "Already online"), police(21.0, "demi"), IVOIRE);
        let clair = Color32::from_rgb(0xc6, 0xe2, 0xda);
        for (i, e) in self.p.envois.clone().iter().take(5).enumerate() {
            let y = 454.0 + i as f32 * 50.0;
            ui.painter().hline(34.0..=466.0, y, Stroke::new(1.0, Color32::from_rgb(0x2f, 0x8a, 0x79)));
            let c = y + 25.0;
            ui.painter().text(pos2(34.0, c), Align2::LEFT_CENTER, couper(&e.version, 9), police(16.5, "fort"), Color32::WHITE);
            let fin = if i == 0 { 466.0 } else { 372.0 };
            let quand = il_y_a(e.date);
            let q = ui.painter().text(pos2(fin, c), Align2::RIGHT_CENTER, &quand, police(15.0, "texte"), clair);
            let place = ((q.min.x - 118.0) / 8.0) as usize;
            ui.painter().text(pos2(108.0, c), Align2::LEFT_CENTER, couper(&e.notes, place.max(4)), police(16.0, "texte"), Color32::WHITE);
            let sur = self.remettre == Some(e.numero);
            if i > 0 && self.envoi.is_none() && lien(ui, pos2(466.0, c), Align2::RIGHT_CENTER, &if sur { dit!("Confirmer", "Confirm") } else { dit!("Remettre", "Restore") }, 15.5, if sur { Color32::WHITE } else { Color32::from_rgb(0xff, 0xb3, 0x9f) }) {
                if !sur {
                    (self.remettre, self.erreur) = (Some(e.numero), None);
                    self.info = Some(dit!("Remettre la {} à tous les joueurs ? Clique sur Confirmer.", "Put {} back for every player? Click Confirm.", e.version));
                    continue;
                }
                self.remettre = None;
                self.erreur = None;
                self.info = None;
                self.publier(Source::Retour(e.clone()), e.version.clone(), e.notes.clone());
            }
        }
        // right side
        ui.painter().image(self.icone.id(), boite(X, 64.0, 48.0, 48.0), ENTIER, Color32::WHITE);
        ui.painter().text(pos2(X + 62.0, 66.0), Align2::LEFT_TOP, couper(&self.p.nom, 24), police(20.0, "demi"), ENCRE);
        let qui = ui.painter().text(pos2(X + 62.0, 92.0), Align2::LEFT_TOP, if self.p.potes { dit!("Seulement mes potes", "Only my friends") } else { dit!("Tout le monde", "Everyone") }, police(15.5, "texte"), DOUX);
        if self.envoi.is_none() {
            if lien(ui, pos2(qui.max.x + 14.0, qui.center().y), Align2::LEFT_CENTER, &dit!("Inviter", "Invite"), 15.5, ENCRE) {
                self.origine = Vue::Tableau;
                return self.aller(Vue::Inviter);
            }
            if lien(ui, pos2(X + L, 88.0), Align2::RIGHT_CENTER, &dit!("Réglages", "Settings"), 17.0, DOUX) {
                return self.aller(Vue::Reglages);
            }
            if lien(ui, pos2(X + L - 100.0, 88.0), Align2::RIGHT_CENTER, &dit!("Tous mes jeux", "All my games"), 17.0, DOUX) {
                return self.aller(Vue::Accueil);
            }
        }
        let y = bloc(ui, X, 142.0, L, &if self.envoi.is_some() { dit!("C'est parti", "On its way") } else { dit!("Quoi de neuf ?", "What's new?") }, police(41.0, "titre"), ENCRE) + 8.0;
        if self.envoi.is_some() {
            return self.avancement(ui, y + 14.0, false);
        }
        let mut y = para(ui, X, y, L, &dit!("Une phrase pour tes joueurs. Tu peux aussi laisser vide.", "One sentence for your players. You can also leave it empty."), 17.0, DOUX) + 14.0;
        champ(ui, &mut self.notes, Champ { r: boite(X, y, L, 98.0), indice: &dit!("La grotte est ouverte !", "The cave is open!"), max: 300, secret: false, lignes: true });
        y += 114.0;
        let version = self.version.trim().to_string();
        let bon = version_sure(&version) && self.pret_a_exporter();
        if bouton(ui, boite(X, y, L, 92.0), &dit!("Publier la {version}", "Publish {version}"), 38.0, Genre::Plein, bon, &plein()) {
            self.publier(Source::Godot, version, self.notes.clone());
        }
        y += 106.0;
        ui.painter().text(pos2(X, y + 20.0), Align2::LEFT_CENTER, dit!("Numéro de version", "Version number"), police(16.0, "texte"), DOUX);
        let lv = ui.painter().layout_no_wrap(dit!("Numéro de version", "Version number"), police(16.0, "texte"), DOUX).size().x;
        champ(ui, &mut self.version, Champ { r: boite(X + lv + 14.0, y, 116.0, 40.0), indice: "0.1.0", max: 24, secret: false, lignes: false });
        y += 56.0;
        if !self.pret_a_exporter() && !self.cherche {
            avis(ui, X, y, L, &dit!("Godot ou ton projet a changé de place. Regarde dans Réglages, Projet Godot.", "Godot or your project has moved. See Settings, Godot project."), true);
        } else if self.erreur.is_none() && self.info.is_none() && !self.p.sauvegarde {
            if lien(ui, pos2(X, y + 12.0), Align2::LEFT_CENTER, &dit!("Fais une copie de secours", "Save a backup"), 16.0, ENCRE) {
                self.sauvegarder();
            }
            let l = ui.painter().layout_no_wrap(dit!("Fais une copie de secours", "Save a backup"), police(16.0, "fort"), ENCRE).size().x;
            ui.painter().text(pos2(X + l + 10.0, y + 12.0), Align2::LEFT_CENTER, dit!("pour pouvoir publier depuis un autre PC.", "so you can publish from another PC."), police(16.0, "texte"), DOUX);
        } else {
            self.messages(ui, y);
        }
        self.interrupteur_auto(ui);
    }

    fn interrupteur_auto(&mut self, ui: &mut Ui) {
        let y = 676.0;
        ui.painter().hline(X..=X + L, y - 14.0, Stroke::new(1.0, FILET));
        let i = ui.interact(boite(X, y, L, 46.0), ui.scope_id().with("auto"), Sense::click());
        i.widget_info(|| egui::WidgetInfo::selected(egui::Role::Switch, true, self.p.auto, dit!("Publier dès que j'exporte dans Godot", "Publish whenever I export from Godot")));
        let r = boite(X, y + 8.0, 54.0, 30.0);
        ui.painter().rect_filled(r, 15, if self.p.auto { MAT } else { Color32::from_rgb(0x80, 0x95, 0x8d) });
        ui.painter().circle_filled(pos2(if self.p.auto { r.max.x - 15.0 } else { r.min.x + 15.0 }, r.center().y), 11.0, Color32::WHITE);
        if i.has_focus() {
            ui.painter().rect_stroke(r.expand(4.0), 19, Stroke::new(2.0, ENCRE), StrokeKind::Inside);
        }
        ui.painter().text(pos2(X + 70.0, y + 2.0), Align2::LEFT_TOP, dit!("Publier dès que j'exporte dans Godot", "Publish whenever I export from Godot"), police(17.0, "fort"), ENCRE);
        ui.painter().text(pos2(X + 70.0, y + 25.0), Align2::LEFT_TOP, if self.p.auto && self.attend_export { dit!("J'attends. Dans Godot : Projet, Exporter, Exporter le projet.", "Waiting. In Godot: Project, Export, Export Project.") } else if self.p.auto { dit!("Le kit surveille ton export tant qu'il est ouvert.", "The kit watches your export while it is open.") } else { dit!("Pratique quand tu enchaînes les essais.", "Handy when you make one build after another.") }, police(15.5, "texte"), DOUX);
        if i.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if i.clicked() {
            (self.erreur, self.info) = (None, None);
            self.p.auto ^= true;
            // an export made before now does not count
            let maintenant = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
            let sortie = modele(&self.p.dossier).and_then(|m| m.sortie);
            self.attend_export = sortie.is_none();
            self.p.export_vu = (maintenant, 0);
            self.garder();
        }
    }

    fn sauvegarder(&mut self) {
        let p = self.p.clone();
        self.fil(move || {
            let f = rfd::FileDialog::new().set_title(dit!("Où garder la copie de secours ?", "Where should the backup go?")).set_file_name(format!("{}.aulbackup", simplifier(&p.nom))).add_filter("AutoUpdate Launcher", &["aulbackup"]).save_file()?;
            Some(Msg::Sauvegarde(p.sauvegarder(&f)))
        });
    }

    /// First page: every game, to open, set up or delete.
    fn vue_accueil(&mut self, ui: &mut Ui) {
        if self.envoi.is_some() {
            return self.aller(Vue::Tableau); // an automatic publication has just started
        }
        self.tapis(ui, &dit!("Ce que voient tes joueurs", "What your players see"));
        if let (Some(p), Some(v)) = (self.projets.iter().find(|p| p.jeu == self.montre), self.vitrines.iter().find(|v| v.jeu == self.montre)) {
            let e = p.envois.first();
            apercu_de(ui, p, &v.fond, v.bande, e.map_or("", |e| &e.notes), e.map_or("0.1.0", |e| &e.version), false);
            fiche_de(ui, p);
            if !p.pret {
                self.grappe(ui, etape(p).1);
            }
        }
        let y = self.entete(ui, 0, &dit!("Tes jeux", "Your games"), &dit!("Choisis un jeu pour publier une version, ou ajoutes-en un.", "Pick a game to publish a version, or add a new one.")) + 18.0;
        let message = self.erreur.is_some() || self.info.is_some();
        let zone = Rect::from_min_max(pos2(X - 4.0, y), pos2(X + L + 4.0, if message { 596.0 } else { 652.0 }));
        let pas = 94.0;
        let trop = (self.projets.len() as f32 * pas - 10.0 - zone.height()).max(0.0);
        if ui.rect_contains_pointer(zone) {
            self.defile -= ui.input(|i| i.smooth_scroll_delta().y);
        }
        self.defile = self.defile.clamp(0.0, trop);
        let mut choix = None;
        let mut u = ui.new_child(egui::UiBuilder::new().max_rect(zone));
        u.set_clip_rect(zone);
        for (i, p) in self.projets.iter().enumerate() {
            let r = boite(X, y + i as f32 * pas - self.defile, L, 84.0);
            if !r.intersects(zone) {
                continue;
            }
            let i = u.interact(r, u.scope_id().with(("jeu", &p.jeu)), Sense::click());
            i.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &p.nom));
            if u.rect_contains_pointer(r) || i.has_focus() {
                self.montre = p.jeu.clone();
            }
            let vif = self.montre == p.jeu;
            u.painter().rect(r, 14, Color32::WHITE, Stroke::new(if vif { 2.5 } else { 1.5 }, if vif { ORANGE } else { CARTE }), StrokeKind::Inside);
            if let Some(v) = self.vitrines.iter().find(|v| v.jeu == p.jeu) {
                u.painter().image(v.icone.id(), Rect::from_min_size(r.min + vec2(16.0, 16.0), vec2(52.0, 52.0)), ENTIER, Color32::WHITE);
            }
            let x = r.min.x + 84.0;
            u.painter().text(pos2(x, r.center().y - 13.0), Align2::LEFT_CENTER, couper(&p.nom, 25), police(21.0, "demi"), ENCRE);
            let etat = p.envois.first().map_or(dit!("Pas encore en ligne", "Not online yet"), |e| dit!("{} en ligne, {}", "{} online, {}", couper(&e.version, 12), il_y_a(e.date)));
            u.painter().text(pos2(x, r.center().y + 15.0), Align2::LEFT_CENTER, etat, police(15.0, "texte"), DOUX);
            if i.hovered() {
                u.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if i.clicked() {
                choix = Some((p.clone(), None));
            }
            let d = pos2(r.max.x - 18.0, r.center().y);
            if lien(&mut u, if p.pret { d + vec2(0.0, 15.0) } else { d }, Align2::RIGHT_CENTER, &dit!("Supprimer", "Delete"), 15.0, DOUX) {
                choix = Some((p.clone(), Some(Vue::Supprimer)));
            }
            if p.pret && lien(&mut u, d - vec2(0.0, 13.0), Align2::RIGHT_CENTER, &dit!("Réglages", "Settings"), 15.0, DOUX) {
                choix = Some((p.clone(), Some(Vue::Reglages)));
            }
        }
        if trop > 0.0 {
            let h = zone.height() * zone.height() / (zone.height() + trop);
            let haut = zone.min.y + (zone.height() - h) * self.defile / trop;
            ui.painter().rect_filled(boite(X + L + 14.0, haut, 5.0, h), 2, BORD);
        }
        if message {
            self.messages(ui, 612.0);
        }
        if lien(ui, pos2(X, PIED + 26.0), Align2::LEFT_CENTER, &dit!("Reprendre une copie de secours", "Restore a backup"), 17.0, DOUX) {
            self.restaurer();
        }
        if self.suite(ui, &dit!("Ajouter un jeu", "Add a game"), true) {
            return self.nouveau_jeu();
        }
        if let Some((p, v)) = choix {
            self.choisir_jeu(p);
            if let Some(v) = v {
                self.origine = Vue::Accueil;
                self.aller(v);
            }
        }
    }

    fn vue_supprimer(&mut self, ui: &mut Ui) {
        if self.envoi.is_some() {
            return self.aller(Vue::Tableau);
        }
        self.tapis(ui, &dit!("Le launcher de ce jeu", "This game's launcher"));
        self.apercu(ui, "", self.p.envois.first().map_or("0.1.0", |e| e.version.as_str()), false);
        let mut y = self.entete(ui, 0, &dit!("Supprimer {} ?", "Delete {}?", self.p.nom.trim()), &dit!("Le kit oublie ce jeu, sa clé et ses réglages.", "The kit forgets this game, its key and its settings.")) + 18.0;
        y = para(ui, X, y, L, &dit!("**Ton projet Godot ne bouge pas.** Tes scènes et ton code restent où ils sont.", "**Your Godot project stays.** Your scenes and your code are left where they are."), 17.0, ENCRE) + 12.0;
        if self.p.numero > 0 {
            y = para(ui, X, y, L, &dit!("**Ce qui est en ligne reste sur GitHub.** Tes joueurs peuvent toujours jouer. Pour l'enlever aussi, supprime les Releases du jeu sur GitHub.", "**What is online stays on GitHub.** Your players can still play. To remove that too, delete the game's Releases on GitHub."), 17.0, ENCRE) + 12.0;
            y = para(ui, X, y, L, &dit!("**Tu ne pourras plus envoyer de mise à jour** à ces joueurs, sauf si tu gardes une copie de secours.", "**You can no longer update these players**, unless you keep a backup."), 17.0, ROUGE) + 18.0;
            if bouton(ui, boite(X, y, 290.0, 50.0), &dit!("Enregistrer une copie", "Save a backup"), 17.0, Genre::Contour, true, &plein()) {
                self.sauvegarder();
            }
            y += 68.0;
        }
        self.messages(ui, y);
        if lien(ui, pos2(X, PIED + 26.0), Align2::LEFT_CENTER, &dit!("Garder ce jeu", "Keep this game"), 17.0, DOUX) || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            return self.aller(self.origine);
        }
        let rouge = Teintes { fond: ROUGE, encre: Color32::WHITE, ..plein() };
        if bouton(ui, boite(X + L - 190.0, PIED, 190.0, 52.0), &dit!("Supprimer", "Delete"), 19.0, Genre::Plein, true, &rouge) {
            self.supprimer();
        }
    }

    fn vue_reglages(&mut self, ui: &mut Ui) {
        if self.envoi.is_some() {
            return self.aller(Vue::Tableau); // an automatic publication has just started
        }
        self.tapis(ui, &dit!("Le launcher de ce jeu", "This game's launcher"));
        self.apercu(ui, "", self.p.envois.first().map_or("0.1.0", |e| e.version.as_str()), false);
        fiche_de(ui, &self.p);
        ui.painter().rect_filled(boite(34.0, 650.0, 230.0, 52.0), 10, MAT);
        if bouton(ui, boite(34.0, 650.0, 230.0, 52.0), &dit!("Tous mes jeux", "All my games"), 18.0, Genre::Contour, true, &Teintes { trait_: IVOIRE, ..plein() }) {
            self.garder();
            return self.aller(Vue::Accueil);
        }
        let mut y = bloc(ui, X, 66.0, L, &dit!("Réglages", "Settings"), police(38.0, "titre"), ENCRE) + 14.0;
        let ligne = |ui: &mut Ui, y: &mut f32, titre: &str, d: &str, boutons: &[(&str, f32)]| -> Option<usize> {
            let place: f32 = boutons.iter().map(|b| b.1 + 10.0).sum();
            ui.painter().hline(X..=X + L, *y, Stroke::new(1.0, FILET));
            ui.painter().text(pos2(X, *y + 10.0), Align2::LEFT_TOP, titre, police(18.5, "demi"), ENCRE);
            para(ui, X, *y + 33.0, L - place, d, 15.0, DOUX);
            let (mut x, mut r) = (X + L - place + 10.0, None);
            for (i, (t, l)) in boutons.iter().enumerate() {
                if bouton(ui, boite(x, *y + 13.0, *l, 44.0), t, 16.0, Genre::Contour, true, &plein()) {
                    r = Some(i);
                }
                x += l + 10.0;
            }
            *y += 70.0;
            r
        };
        let changer = dit!("Changer", "Change");
        if ligne(ui, &mut y, &dit!("Look", "Look"), &dit!("Nom, icône, image et couleur", "Name, icon, picture and color"), &[(&changer, 112.0)]).is_some() {
            return self.aller(Vue::Look);
        }
        let g = self.p.dossier.file_name().map_or(String::new(), |n| n.to_string_lossy().to_string());
        if ligne(ui, &mut y, &dit!("Projet Godot", "Godot project"), &couper(&g, 40), &[(&changer, 112.0)]).is_some() {
            return self.aller(Vue::Jeu);
        }
        if ligne(ui, &mut y, &dit!("Clé GitHub", "GitHub key"), &couper(&self.p.depot, 44), &[(&dit!("Remplacer", "Replace"), 124.0)]).is_some() {
            (self.p.jeton, self.cle_bonne) = (String::new(), false);
            return self.aller(Vue::Cle);
        }
        if ligne(ui, &mut y, &dit!("Qui peut jouer", "Who can play"), &if self.p.potes { dit!("Seulement mes potes", "Only my friends") } else { dit!("Tout le monde", "Everyone") }, &[(&changer, 112.0)]).is_some() {
            return self.aller(Vue::Qui);
        }
        if self.p.potes {
            let sur = self.sur == Some("code");
            let d = if sur { dit!("Tous devront entrer le nouveau code.", "Everyone will have to enter the new code.") } else { String::new() };
            let (oui, non, neuf) = (dit!("Changer le code", "Change the code"), dit!("Annuler", "Cancel"), dit!("Nouveau code", "New code"));
            let copier = self.dire_copie(ui, "code", dit!("Copier", "Copy"));
            // a double click on "New code" ends on "Cancel"
            let b: &[(&str, f32)] = if sur { &[(&oui, 156.0), (&non, 142.0)] } else { &[(&copier, 100.0), (&neuf, 142.0)] };
            if !sur {
                code_choisissable(ui, boite(X, y + 33.0, 260.0, 22.0), &self.p.code, police(15.5, "texte"));
            }
            match (ligne(ui, &mut y, &dit!("Code d'invitation", "Invitation code"), &d, b), sur) {
                (Some(0), false) => self.copier(ui, "code"),
                (Some(1), false) => self.sur = Some("code"),
                (Some(1), true) => self.sur = None,
                (Some(_), _) => {
                    (self.sur, self.p.code) = (None, nouveau_code());
                    self.copie = None; // what was copied is the old code
                    self.garder();
                    self.en_attente = self.p.invitation_en_attente(&self.base);
                    self.info = Some(dit!("Nouveau code prêt. Il s'applique à la prochaine publication.", "New code ready. It applies to your next version."));
                }
                _ => {}
            }
        }
        let copier = self.dire_copie(ui, "message", dit!("Copier", "Copy"));
        match ligne(ui, &mut y, &dit!("Message d'invitation", "Invitation message"), &if self.p.potes { dit!("Le lien, les étapes et le code", "The link, the steps and the code") } else { dit!("Le lien et les étapes", "The link and the steps") }, &[(&copier, 100.0), (&dit!("Voir", "View"), 142.0)]) {
            Some(0) => self.copier(ui, "message"),
            Some(_) => {
                self.origine = Vue::Reglages;
                return self.aller(Vue::Inviter);
            }
            None => {}
        }
        if ligne(ui, &mut y, &dit!("Copie de secours", "Backup"), &if self.p.sauvegarde { dit!("Faite. Garde-la pour toi.", "Done. Keep it to yourself.") } else { dit!("Sans elle, impossible de publier depuis un autre PC.", "Without it, you cannot publish from another PC.") }, &[(&dit!("Enregistrer", "Save"), 128.0)]).is_some() {
            self.sauvegarder();
        }
        if ligne(ui, &mut y, &dit!("Supprimer ce jeu", "Delete this game"), &dit!("Du kit seulement, pas de ton PC.", "From the kit only, not from your PC."), &[(&dit!("Supprimer", "Delete"), 124.0)]).is_some() {
            self.origine = Vue::Reglages;
            return self.aller(Vue::Supprimer);
        }
        if lien(ui, pos2(X + L, 92.0), Align2::RIGHT_CENTER, &dit!("Retour", "Back"), 18.0, DOUX) || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.garder();
            return self.aller(Vue::Tableau);
        }
        if self.en_attente && self.erreur.is_none() && self.info.is_none() {
            avis(ui, X, y + 6.0, L, &self.dire_attente(), true);
        }
        self.messages(ui, y + 6.0);
    }
}

impl eframe::App for Kit {
    fn raw_input_hook(&mut self, _: &egui::Context, i: &mut egui::RawInput) {
        #[cfg(debug_assertions)]
        if let Some(r) = &mut self.robot {
            r.vider(i);
        }
        // the key pastes even when the field is not selected, and is tried at once
        if self.vue == Vue::Cle && !self.occupe {
            let mut colle = None;
            i.events.retain(|e| {
                if let egui::Event::Paste(t) = e {
                    colle = Some(t.split_whitespace().collect::<String>());
                }
                colle.is_none() || !matches!(e, egui::Event::Paste(_))
            });
            if let Some(t) = colle.filter(|t| !t.is_empty()) {
                self.p.jeton = t.chars().take(400).collect();
                self.verifier_cle();
            }
        }
    }

    /// Also called while minimised: the automatic publication keeps working.
    fn logic(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.recevoir();
        self.surveiller();
        self.finir_maj();
        if self.p.auto {
            ctx.request_repaint_after(Duration::from_secs(2));
        }
        // small screens: the whole window shrinks
        if let Some(m) = ctx.input(|i| i.viewport().monitor_size) {
            let z = ctx.zoom_factor();
            let voulu = ((m.x * z / 1200.0).min((m.y * z - 60.0) / 750.0)).clamp(0.5, 1.0);
            if (voulu - z).abs() > 0.01 && m.x > 100.0 {
                ctx.set_zoom_factor(voulu);
                ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(vec2(1200.0, 750.0)));
            }
        }
        #[cfg(debug_assertions)]
        if let Some(mut r) = self.robot.take() {
            let occupe = self.envoi.is_some() || self.occupe || self.cherche;
            let etat = format!("{:?}\nerreur={:?}\ninfo={:?}\nversion={} numero={} lanceur={}\ncode={}\n", self.vue, self.erreur, self.info, self.version, self.p.numero, self.p.numero_lanceur, self.p.code);
            if let Some(o) = r.suivre(ctx, occupe, || etat) {
                self.ordre(&o);
            }
            self.robot = Some(r);
        }
    }

    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        ui.painter().rect_filled(boite(500.0, 38.0, 700.0, 712.0), 0, PAPIER);
        match self.vue {
            Vue::Accueil => self.vue_accueil(ui),
            Vue::Jeu => self.vue_jeu(ui),
            Vue::Look => self.vue_look(ui),
            Vue::Qui => self.vue_qui(ui),
            Vue::Ou => self.vue_ou(ui),
            Vue::Cle => self.vue_cle(ui),
            Vue::Envoi => self.vue_envoi(ui),
            Vue::EnLigne => self.vue_en_ligne(ui),
            Vue::Tableau => self.vue_tableau(ui),
            Vue::Reglages => self.vue_reglages(ui),
            Vue::Inviter => self.vue_inviter(ui),
            Vue::Supprimer => self.vue_supprimer(ui),
        }
        self.barre(ui);
    }
}

#[cfg(debug_assertions)]
impl Kit {
    /// Test orders that replace a file dialog or a second visit.
    fn ordre(&mut self, o: &str) {
        let (c, v) = o.split_once('=').unwrap_or((o, ""));
        match c {
            "folder" => self.lire_dossier(v.into()),
            "background" => { let _ = self.tx.send(Msg::Fond(std::fs::read(std::path::Path::new(v)).map_err(|e| e.to_string()).and_then(|o| preparer_fond(&o)))); }
            "icon" => { let _ = self.tx.send(Msg::Icone(std::fs::read(std::path::Path::new(v)).map_err(|e| e.to_string()).and_then(|o| preparer_icone(&o)))); }
            "repo" => self.depot = v.into(),
            "notes" => self.notes = v.into(),
            "backup" => { let r = self.p.sauvegarder(std::path::Path::new(v)); let _ = self.tx.send(Msg::Sauvegarde(r)); }
            "restore" => { let _ = self.tx.send(Msg::Restaure(Box::new(Projet::restaurer(std::path::Path::new(v))))); }
            "lang" => choisir_langue(v == "fr"),
            "view" => self.aller(match v { "home" => Vue::Accueil, "look" => Vue::Look, "who" => Vue::Qui, "where" => Vue::Ou, "key" => Vue::Cle, "send" => Vue::Envoi, "online" => Vue::EnLigne, "settings" => Vue::Reglages, "invite" => Vue::Inviter, "game" => Vue::Jeu, _ => Vue::Tableau }),
            _ => {}
        }
    }
}
