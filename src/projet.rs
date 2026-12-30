//! A game known by the kit. Secrets are locked with the Windows account (DPAPI).
use crate::{fabrique::Contenu, *};
use ring::signature::{Ed25519KeyPair, KeyPair};
use std::path::{Path, PathBuf};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Envoi {
    pub numero: u64,
    pub version: String,
    pub notes: String,
    pub date: u64,
}

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct Projet {
    pub jeu: String,
    pub nom: String,
    /// Fixed at creation: renaming the game must not change the program or the player's folder.
    pub programme: String,
    pub dossier: PathBuf,
    pub godot: PathBuf,
    pub couleur: [u8; 3],
    pub titre_visible: bool,
    pub potes: bool,
    pub depot: String,
    pub numero: u64,
    pub numero_lanceur: u64,
    pub envois: Vec<Envoi>,
    /// First version of this game when its repository already held those of another one
    pub depuis: u64,
    /// The author agreed to start again in such a repository
    #[serde(skip)]
    pub repartir: bool,
    pub auto: bool,
    /// Last export made from Godot that was published or seen.
    pub export_vu: (u64, u64),
    /// Pictures already taken from the game's `launcher` folder: icon, background
    pub images_vues: [String; 2],
    pub sauvegarde: bool,
    pub pret: bool,
    /// Locked on disk
    pub secrets: String,
    #[serde(skip)]
    pub jeton: String,
    #[serde(skip)]
    pub code: String,
    #[serde(skip)]
    pub signature: Vec<u8>,
    #[serde(skip)]
    pub fond: Vec<u8>,
    #[serde(skip)]
    pub icone: Vec<u8>,
}

#[derive(Serialize, Deserialize, Default)]
struct Secrets {
    jeton: String,
    code: String,
    signature: String,
}

/// Everything needed on another PC, except the GitHub key.
#[derive(Serialize, Deserialize)]
struct Sauvegarde {
    kit: String,
    projet: Projet,
    code: String,
    signature: String,
    fond: String,
    icone: String,
}

pub fn base() -> PathBuf {
    reglage_essai("AUL_DOSSIER").map(PathBuf::from).unwrap_or_else(|| dirs::data_local_dir().unwrap_or_else(|| ".".into()).join("AutoUpdateLauncherKit"))
}

fn dpapi(o: &[u8], fermer: bool) -> Res<Vec<u8>> {
    use windows_sys::Win32::{Foundation::LocalFree, Security::Cryptography::*};
    let e = CRYPT_INTEGER_BLOB { cbData: o.len() as u32, pbData: o.as_ptr() as *mut u8 };
    let mut s = CRYPT_INTEGER_BLOB { cbData: 0, pbData: std::ptr::null_mut() };
    unsafe {
        let n = std::ptr::null_mut();
        let bon = if fermer { CryptProtectData(&e, std::ptr::null(), std::ptr::null(), n as *const _, std::ptr::null(), CRYPTPROTECT_UI_FORBIDDEN, &mut s) } else { CryptUnprotectData(&e, std::ptr::null_mut(), std::ptr::null(), n as *const _, std::ptr::null(), CRYPTPROTECT_UI_FORBIDDEN, &mut s) };
        if bon == 0 {
            return Err(dit!("Windows ne peut pas ouvrir les clés du kit. Reprends ta copie de secours.", "Windows cannot open the kit's keys. Use your backup."));
        }
        let r = std::slice::from_raw_parts(s.pbData, s.cbData as usize).to_vec();
        LocalFree(s.pbData as _);
        Ok(r)
    }
}

impl Projet {
    pub fn nouveau() -> Self {
        let doc = Ed25519KeyPair::generate_pkcs8(&ring::rand::SystemRandom::new()).expect("no random source");
        Self { jeu: hexa(&hasard::<8>()), couleur: [0xff, 0xb9, 0x38], titre_visible: true, potes: true, code: nouveau_code(), signature: doc.as_ref().to_vec(), ..Default::default() }
    }

    pub fn paire(&self) -> Res<Ed25519KeyPair> {
        Ed25519KeyPair::from_pkcs8(&self.signature).map_err(|_| dit!("La clé de signature est illisible. Reprends ta copie de secours.", "The signing key cannot be read. Use your backup."))
    }

    fn dossier_kit(&self, base: &Path) -> PathBuf {
        base.join("jeux").join(&self.jeu)
    }

    pub fn travail(&self, base: &Path) -> PathBuf {
        base.join("travail").join(&self.jeu)
    }

    /// Signed description of the last version published from this PC.
    pub fn copie_version(&self, base: &Path) -> PathBuf {
        self.dossier_kit(base).join("version.json")
    }

    /// Finished launcher, kept to be sent by hand.
    pub fn lanceur_pret(&self, base: &Path) -> PathBuf {
        self.dossier_kit(base).join("launcher").join(&self.programme)
    }

    pub fn garder(&mut self, base: &Path) -> Res<()> {
        let d = self.dossier_kit(base);
        std::fs::create_dir_all(&d).map_err(dire("kit"))?;
        let s = Secrets { jeton: self.jeton.clone(), code: self.code.clone(), signature: hexa(&self.signature) };
        self.secrets = hexa(&dpapi(&serde_json::to_vec(&s).unwrap(), true)?);
        installation::ecrire_dun_coup(&d.join("fond.jpg"), &self.fond)?;
        installation::ecrire_dun_coup(&d.join("icone.png"), &self.icone)?;
        installation::ecrire_dun_coup(&d.join("jeu.json"), &serde_json::to_vec_pretty(self).unwrap())
    }

    pub fn ouvrir(base: &Path, jeu: &str) -> Res<Self> {
        let d = base.join("jeux").join(jeu);
        let mut p: Self = serde_json::from_slice(&std::fs::read(d.join("jeu.json")).map_err(dire("kit"))?).map_err(dire("kit"))?;
        let s: Secrets = serde_json::from_slice(&dpapi(&dehexa(&p.secrets)?, false)?).map_err(dire("kit"))?;
        (p.jeton, p.code, p.signature) = (s.jeton, s.code, dehexa(&s.signature)?);
        p.fond = std::fs::read(d.join("fond.jpg")).unwrap_or_default();
        p.icone = std::fs::read(d.join("icone.png")).unwrap_or_default();
        Ok(p)
    }

    /// Known games, last published first.
    pub fn tous(base: &Path) -> Vec<Self> {
        let mut l: Vec<Self> = std::fs::read_dir(base.join("jeux")).into_iter().flatten().flatten().filter_map(|e| Self::ouvrir(base, &e.file_name().to_string_lossy()).ok()).collect();
        l.sort_by_key(|p| std::cmp::Reverse(p.envois.first().map_or(0, |e| e.date)));
        l
    }

    /// The program name cannot change once players have it.
    pub fn nommer(&mut self) {
        if self.numero == 0 {
            let n: String = self.nom.chars().filter(|c| c.is_ascii_alphanumeric() || " -_".contains(*c)).collect();
            let n = n.trim();
            self.programme = format!("{}.exe", if n.len() == self.nom.trim().len() && chemin_sur(n) && n.len() <= 40 { n.into() } else { simplifier(&self.nom) });
        }
    }

    pub fn cle(&self) -> Option<Cle> {
        if self.potes { Cle::depuis(&self.code, &self.jeu).ok() } else { None }
    }

    pub fn contenu(&self) -> Res<Contenu> {
        let fiche = fabrique::Fiche {
            jeu: self.jeu.clone(),
            nom: self.nom.trim().into(),
            programme: self.programme.clone(),
            adresse: github::page(&self.depot),
            cle_publique: hexa(self.paire()?.public_key().as_ref()),
            verrou: self.potes,
            couleur: self.couleur,
            titre_visible: self.titre_visible,
            francais: !anglais(),
            numero: self.numero_lanceur,
            depuis: self.depuis,
        };
        Ok(Contenu { fiche, fond: self.fond.clone(), icone: self.icone.clone() })
    }

    /// Same view of the online version as a player.
    pub fn depot_public(&self, base: &Path) -> Res<installation::Depot> {
        Ok(installation::Depot {
            racine: self.travail(base).join("controle"),
            adresse: github::page(&self.depot),
            cle_publique: self.paire()?.public_key().as_ref().to_vec(),
            cle: self.cle(),
            jeu: self.jeu.clone(),
            programme: self.programme.clone(),
            depuis: self.depuis,
            finales: Default::default(),
        })
    }

    /// Ready-to-paste message for the players.
    /// Do players still need the previous code, or no code at all, until the next version?
    pub fn invitation_en_attente(&self, base: &Path) -> bool {
        let Ok(o) = std::fs::read(self.copie_version(base)) else { return false };
        let Ok(p) = self.paire() else { return false };
        Manifeste::ouvrir(&o, p.public_key().as_ref(), &self.jeu).is_ok_and(|m| m.temoin != self.cle().map_or(String::new(), |c| c.temoin()))
    }

    pub fn message(&self) -> String {
        let (n, a) = (self.nom.trim(), github::adresse_lanceur(&self.depot, &self.programme));
        let mut t = dit!("Salut ! Voilà {n}.\n\n1. Télécharge le launcher : {a}\n2. Ouvre-le. Si Windows affiche un avertissement bleu, clique sur « Informations complémentaires », puis « Exécuter quand même ».",
            "Hi! Here is {n}.\n\n1. Download the launcher: {a}\n2. Open it. If Windows shows a blue warning, click “More info”, then “Run anyway”.");
        if self.potes {
            t += &dit!("\n3. Colle ce code quand il le demande : {}", "\n3. Paste this code when it asks: {}", self.code);
        }
        t + &dit!("\n\nEnsuite, les mises à jour arrivent toutes seules.", "\n\nAfter that, updates arrive on their own.")
    }

    /// README of the download repository.
    pub fn accueil(&self) -> String {
        let (n, a) = (self.nom.trim(), github::adresse_lanceur(&self.depot, &self.programme));
        let v = if self.potes { dit!("Il faut un code d'invitation pour jouer.", "You need an invitation code to play.") } else { String::new() };
        dit!("# {n}\n\n**[Télécharger le launcher]({a})** (Windows 10 ou 11, 64 bits)\n\nIl installe le jeu et le garde à jour. {v}\n\nLes fichiers des « Releases » sont lus par le launcher : ne les supprime pas.\n\n<sub>AutoUpdate Launcher for Godot, by LinkAtPlug</sub>\n",
            "# {n}\n\n**[Download the launcher]({a})** (Windows 10 or 11, 64-bit)\n\nIt installs the game and keeps it up to date. {v}\n\nThe launcher reads the files in “Releases”: do not delete them.\n\n<sub>AutoUpdate Launcher for Godot, by LinkAtPlug</sub>\n")
    }

    pub fn sauvegarder(&self, vers: &Path) -> Res<()> {
        let s = Sauvegarde { kit: PRODUIT.into(), projet: Self { secrets: String::new(), ..self.clone() }, code: self.code.clone(), signature: hexa(&self.signature), fond: hexa(&self.fond), icone: hexa(&self.icone) };
        installation::ecrire_dun_coup(vers, &serde_json::to_vec(&s).unwrap())
    }

    pub fn restaurer(de: &Path) -> Res<Self> {
        let faux = || dit!("Ce fichier n'est pas une copie de secours du kit.", "This file is not a kit backup.");
        let s: Sauvegarde = serde_json::from_slice(&std::fs::read(de).map_err(|e| e.to_string())?).map_err(|_| faux())?;
        let mut p = s.projet;
        (p.code, p.signature, p.fond, p.icone) = (s.code, dehexa(&s.signature)?, dehexa(&s.fond)?, dehexa(&s.icone)?);
        p.paire()?;
        if s.kit != PRODUIT || !p.jeu.chars().all(|c| c.is_ascii_hexdigit()) || p.jeu.len() != 16 || !chemin_sur(&p.programme) {
            return Err(faux());
        }
        (p.sauvegarde, p.auto) = (true, false);
        Ok(p)
    }

    /// Removes the game from the kit only: the Godot project and GitHub are left alone.
    pub fn oublier(&self, base: &Path) -> Res<()> {
        if self.jeu.len() != 16 || !self.jeu.chars().all(|c| c.is_ascii_hexdigit()) {
            return Err("kit".into()); // never the folder that holds every game
        }
        // this file makes the game exist; a launcher still open can only keep its own leftovers
        match std::fs::remove_file(self.dossier_kit(base).join("jeu.json")) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(dit!("Impossible de supprimer ce jeu : {e}", "Cannot delete this game: {e}")),
            _ => {}
        }
        let _ = std::fs::remove_dir_all(self.dossier_kit(base));
        let _ = std::fs::remove_dir_all(self.travail(base));
        Ok(())
    }
}

/// "0.1.9" gives "0.1.10"; anything unusual restarts at 0.1.0.
pub fn version_suivante(v: &str) -> String {
    let mut p: Vec<u64> = v.split('.').map_while(|x| x.parse().ok()).collect();
    if p.is_empty() {
        return "0.1.0".into();
    }
    while p.len() < 3 {
        p.push(0);
    }
    *p.last_mut().unwrap() += 1;
    p.iter().map(u64::to_string).collect::<Vec<_>>().join(".")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn garde_et_rouvre() {
        let d = std::env::temp_dir().join(format!("aul-kit-{}", std::process::id()));
        let mut p = Projet::nouveau();
        p.nom = "Lanterne d'été".into();
        p.nommer();
        assert_eq!(p.programme, "lanterne-dete.exe");
        p.nom = "Ma Lanterne".into();
        p.nommer();
        assert_eq!(p.programme, "Ma Lanterne.exe");
        (p.jeton, p.fond, p.icone) = ("github_pat_secret".into(), vec![1], vec![2]);
        p.garder(&d).unwrap();
        let brut = std::fs::read_to_string(d.join("jeux").join(&p.jeu).join("jeu.json")).unwrap();
        assert!(!brut.contains("github_pat_secret") && !brut.contains(&p.code), "nothing readable on disk");
        let r = Projet::ouvrir(&d, &p.jeu).unwrap();
        assert!(r.jeton == p.jeton && r.code == p.code && r.signature == p.signature && r.fond == p.fond);
        p.sauvegarder(&d.join("copie")).unwrap();
        assert!(!std::fs::read_to_string(d.join("copie")).unwrap().contains("github_pat_secret"), "the GitHub key stays out of the backup");
        assert!(Projet::restaurer(&d.join("copie")).unwrap().code == p.code);
        assert_eq!(["0.1.9", "1", "", "beta", "2.4"].map(version_suivante), ["0.1.10", "1.0.1", "0.1.0", "0.1.0", "2.4.1"]);
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn invitation_apres_un_nouveau_code() {
        let d = std::env::temp_dir().join(format!("aul-code-{}", std::process::id()));
        let mut p = Projet::nouveau();
        p.garder(&d).unwrap();
        assert!(!p.invitation_en_attente(&d), "nothing online yet");
        let publier = |p: &Projet| {
            let m = Manifeste { format: FORMAT, jeu: p.jeu.clone(), version: "0.1.0".into(), numero: 1, notes: String::new(), date: 0, temoin: p.cle().map_or(String::new(), |c| c.temoin()), paquets: vec![], fichiers: vec![], lanceur: None };
            std::fs::write(p.copie_version(&d), m.signer(&p.paire().unwrap())).unwrap();
        };
        publier(&p);
        assert!(!p.invitation_en_attente(&d) && p.message().contains(&p.code));
        let ancien = std::mem::replace(&mut p.code, nouveau_code());
        assert!(p.invitation_en_attente(&d) && p.message().contains(&p.code) && !p.message().contains(&ancien));
        publier(&p);
        assert!(!p.invitation_en_attente(&d));
        p.potes = false;
        assert!(p.invitation_en_attente(&d) && !p.message().contains(&p.code));
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn oublie_un_seul_jeu() {
        let d = std::env::temp_dir().join(format!("aul-oubli-{}", std::process::id()));
        let godot = d.join("mon jeu");
        std::fs::create_dir_all(&godot).unwrap();
        std::fs::write(godot.join("project.godot"), "x").unwrap();
        let (mut a, mut b) = (Projet::nouveau(), Projet::nouveau());
        (a.dossier, b.dossier) = (godot.clone(), godot.clone());
        a.nom = "Lanterne".into();
        a.nommer();
        a.garder(&d).unwrap();
        b.garder(&d).unwrap();
        a.sauvegarder(&d.join("copie")).unwrap();
        a.oublier(&d).unwrap();
        assert!(!d.join("jeux").join(&a.jeu).exists());
        assert_eq!(Projet::tous(&d).iter().map(|p| &p.jeu).collect::<Vec<_>>(), [&b.jeu], "the other game stays");
        assert!(godot.join("project.godot").exists(), "the Godot project is never touched");
        assert!(Projet::restaurer(&d.join("copie")).unwrap().signature == a.signature, "the backup still works");
        a.oublier(&d).unwrap(); // twice changes nothing
        a.jeu.clear();
        assert!(a.oublier(&d).is_err(), "a game without identifier would be the folder of all games");
        assert_eq!(Projet::tous(&d).len(), 1);
        std::fs::remove_dir_all(d).unwrap();
    }
}
