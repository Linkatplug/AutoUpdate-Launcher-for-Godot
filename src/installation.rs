//! Install, update, repair, go back.
//!
//!   root/versions/000012-0.1.2/...     game files
//!   root/versions/000012-0.1.2.json    signed description of this version
//!   root/etat.json                     active and previous version, replaced in one go
//!   root/temp/...                      assembly in progress, resumed after a cut
use crate::*;
use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::{Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering::Relaxed};
use std::time::Duration;

#[derive(Serialize, Deserialize, Clone, Default, Debug, PartialEq)]
pub struct Etat {
    pub active: Option<String>,
    pub precedente: Option<String>,
    /// Version that did not start: no longer offered automatically.
    #[serde(default)]
    pub refusee: u64,
    /// Highest number installed: an older manifest is ignored.
    #[serde(default)]
    pub plus_haut: u64,
}

#[derive(Default)]
pub struct Suivi {
    /// 1 checking, 2 downloading, 3 final check
    pub phase: AtomicU8,
    pub fait: AtomicU64,
    pub total: AtomicU64,
    pub arret: AtomicBool,
}

impl Suivi {
    pub fn phase(&self, p: u8, total: u64) {
        self.fait.store(0, Relaxed);
        self.total.store(total, Relaxed);
        self.phase.store(p, Relaxed);
    }
    pub fn continuer(&self) -> Res<()> {
        if self.arret.load(Relaxed) { Err(ARRET.into()) } else { Ok(()) }
    }
}
pub const ARRET: &str = "arrêt demandé";
pub fn absente() -> String {
    dit!("Aucune version n'est en ligne pour l'instant.", "No version is online yet.")
}

/// Version found online, with the signed file as is.
pub type Trouvee = (Manifeste, Vec<u8>);

pub struct Depot {
    pub racine: PathBuf,
    /// Releases page, for example https://github.com/owner/repo/releases
    pub adresse: String,
    pub cle_publique: Vec<u8>,
    pub cle: Option<Cle>,
    /// Game identifier and program started by PLAY: fixed in the launcher, never read online.
    pub jeu: String,
    pub programme: String,
    /// First version of this game when the repository already held those of another one.
    pub depuis: u64,
    /// Final addresses of the packages: GitHub gives them for a few minutes.
    pub finales: std::sync::Mutex<HashMap<String, (String, std::time::Instant)>>,
}

/// Written aside, then swapped: a half-written file is never found.
pub fn ecrire_dun_coup(p: &Path, o: &[u8]) -> Res<()> {
    let t = p.with_extension("nouveau");
    let mut f = File::create(&t).map_err(dire(&dit!("écriture impossible", "cannot write")))?;
    f.write_all(o).and_then(|_| f.sync_all()).map_err(dire(&dit!("écriture impossible", "cannot write")))?;
    drop(f);
    fs::rename(&t, p).map_err(dire(&dit!("écriture impossible", "cannot write")))
}

/// GitHub over https only, except this PC during tests.
fn adresse_permise(a: &str) -> bool {
    if cfg!(any(debug_assertions, test)) && a.starts_with("http://127.0.0.1:") {
        return true;
    }
    let hote = a.strip_prefix("https://").and_then(|r| r.split(['/', '?', '#']).next()).unwrap_or("");
    hote == "github.com" || (hote.ends_with(".githubusercontent.com") && !hote.contains(['@', ':']))
}

#[allow(deprecated)] // ring reste entretenu ; il lui manque seulement le post-quantique
pub fn agent(adresse: &str) -> ureq::Agent {
    let _ = rustls::crypto::ring::default_provider().install_default(); // no effect after the first time
    let tls = ureq::tls::TlsConfig::builder().root_certs(ureq::tls::RootCerts::PlatformVerifier).build();
    ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(10)))
        .timeout_recv_response(Some(Duration::from_secs(30)))
        .timeout_recv_body(Some(Duration::from_secs(900)))
        .tls_config(tls)
        .https_only(adresse.starts_with("https://"))
        .max_redirects(0)
        .http_status_as_error(false)
        .user_agent("AutoUpdate-Launcher")
        .build()
        .into()
}

/// One file from GitHub, in memory, with its progress.
pub fn obtenir(adresse: &str, taille: u64, suivi: &Suivi) -> Res<Vec<u8>> {
    let d = Depot { racine: PathBuf::new(), adresse: String::new(), cle_publique: vec![], cle: None, jeu: String::new(), programme: String::new(), depuis: 0, finales: Default::default() };
    let mut flux = d.demander(adresse, None)?.into_body().into_reader().take(taille + 1);
    let (mut o, mut tampon) = (Vec::with_capacity(taille as usize), vec![0; 1 << 16]);
    loop {
        suivi.continuer()?;
        let n = flux.read(&mut tampon).map_err(dire(&dit!("liaison coupée", "connection lost")))?;
        if n == 0 {
            return Ok(o);
        }
        o.extend_from_slice(&tampon[..n]);
        suivi.fait.store(o.len() as u64, Relaxed);
    }
}

impl Depot {
    pub fn etat(&self) -> Etat {
        fs::read(self.racine.join("etat.json")).ok().and_then(|o| serde_json::from_slice(&o).ok()).unwrap_or_default()
    }

    fn noter(&self, e: &Etat) -> Res<()> {
        ecrire_dun_coup(&self.racine.join("etat.json"), &serde_json::to_vec_pretty(e).unwrap())
    }

    pub fn dossier(&self, nom: &str) -> PathBuf {
        self.racine.join("versions").join(nom)
    }

    fn description(&self, nom: &str) -> Res<Vec<u8>> {
        if !chemin_sur(nom) || nom.contains('/') {
            return Err("nom de version refusé".into());
        }
        fs::read(self.racine.join("versions").join(format!("{nom}.json"))).map_err(dire("description absente"))
    }

    /// Description of an installed version; its signature is checked again.
    pub fn manifeste(&self, nom: &str) -> Res<Manifeste> {
        let m = Manifeste::ouvrir(&self.description(nom)?, &self.cle_publique, &self.jeu)?;
        if m.dossier() != nom { Err("description d'une autre version".into()) } else { Ok(m) }
    }

    pub fn active(&self) -> Option<Manifeste> {
        let n = self.etat().active?;
        self.manifeste(&n).ok().filter(|_| self.dossier(&n).join(&self.programme).is_file())
    }

    pub fn programme(&self) -> Option<PathBuf> {
        self.active().map(|m| self.dossier(&m.dossier()).join(&self.programme))
    }

    // ------------------------------------------------------------ network
    /// Follows GitHub's redirects, only to its own servers.
    fn demander(&self, a: &str, plage: Option<(u64, u64)>) -> Res<ureq::http::Response<ureq::Body>> {
        let connue = self.finales.lock().unwrap().get(a).filter(|(_, t)| t.elapsed() < Duration::from_secs(120)).map(|(f, _)| f.clone());
        let mut u = connue.unwrap_or_else(|| a.to_string());
        for _ in 0..6 {
            if !adresse_permise(&u) {
                return Err(dit!("adresse refusée", "address refused"));
            }
            let mut r = agent(&u).get(&u);
            if let Some((d, f)) = plage {
                r = r.header("range", format!("bytes={d}-{}", f - 1));
            }
            let r = r.call().map_err(|e| {
                self.finales.lock().unwrap().remove(a);
                dit!("pas de liaison avec GitHub ({e})", "no connection to GitHub ({e})")
            })?;
            match r.status().as_u16() {
                301 | 302 | 303 | 307 | 308 => {
                    let vers = r.headers().get("location").and_then(|l| l.to_str().ok()).ok_or("renvoi illisible")?.to_string();
                    u = if vers.starts_with('/') { u.split('/').take(3).collect::<Vec<_>>().join("/") + &vers } else { vers };
                }
                200 | 206 => {
                    self.finales.lock().unwrap().insert(a.into(), (u, std::time::Instant::now()));
                    return Ok(r);
                }
                n => {
                    self.finales.lock().unwrap().remove(a);
                    return Err(match n {
                        404 => absente(),
                        429 | 500.. => dit!("GitHub a un souci passager (code {n}). Réessaie plus tard", "GitHub has a temporary problem (code {n}). Try again later"),
                        n => dit!("GitHub refuse la demande (code {n})", "GitHub refuses the request (code {n})"),
                    });
                }
            }
        }
        Err(dit!("GitHub renvoie en boucle", "GitHub keeps redirecting"))
    }

    fn telecharger(&self, a: &str) -> Res<Trouvee> {
        self.finales.lock().unwrap().remove(a); // "latest" changes with every publication
        let o = self.demander(a, None)?.body_mut().with_config().limit(32 << 20).read_to_vec().map_err(dire(&dit!("liaison coupée", "connection lost")))?;
        Ok((Manifeste::ouvrir(&o, &self.cle_publique, &self.jeu)?, o))
    }

    /// Latest published version, whatever is installed. GitHub's "latest" address can stay several
    /// minutes behind (or answer "nothing"), so the next numbers are then asked for directly.
    pub fn derniere(&self) -> Res<Trouvee> {
        let mut t = match self.telecharger(&format!("{}/latest/download/{FICHIER_VERSION}", self.adresse)) {
            Err(e) if e == absente() || self.depuis > 1 => self.numero(self.etat().plus_haut.max(self.depuis).max(1))?,
            r => r?,
        };
        while let Ok(suivante) = self.numero(t.0.numero + 1) {
            if suivante.0.numero <= t.0.numero {
                break;
            }
            t = suivante;
        }
        Ok(t)
    }

    pub fn numero(&self, n: u64) -> Res<Trouvee> {
        self.telecharger(&format!("{}/download/{}/{FICHIER_VERSION}", self.adresse, etiquette(n)))
    }

    /// Latest published version. One older than what is installed is refused.
    pub fn chercher(&self) -> Res<Trouvee> {
        let t = self.derniere()?;
        if t.0.numero < self.etat().plus_haut {
            return Err(dit!("GitHub propose une version plus ancienne. Elle est ignorée.", "GitHub offers an older version. It is ignored."));
        }
        Ok(t)
    }

    fn paquet(&self, m: &Manifeste, p: u32) -> String {
        let p = &m.paquets[p as usize];
        format!("{}/download/{}/{}", self.adresse, p.etiquette, p.nom)
    }

    /// Downloads and opens one block of each package: proof that everything can be reached and read.
    pub fn essayer_paquets(&self, m: &Manifeste) -> Res<()> {
        let mut vus = std::collections::HashSet::new();
        for b in m.fichiers.iter().flat_map(|f| &f.blocs).filter(|b| vus.insert(b.p)) {
            let mut r = self.demander(&self.paquet(m, b.p), Some((b.o, b.o + b.c as u64)))?;
            if r.status() != 206 {
                return Err(dit!("GitHub n'envoie pas les morceaux demandés", "GitHub does not send the requested parts"));
            }
            let o = r.body_mut().with_config().limit(b.c as u64 + 1).read_to_vec().map_err(dire("paquet illisible"))?;
            deballer(b, o, if m.temoin.is_empty() { None } else { self.cle.as_ref() })?;
        }
        Ok(())
    }

    pub fn invitation_correcte(&self, m: &Manifeste) -> bool {
        m.temoin.is_empty() || self.cle.as_ref().is_some_and(|c| c.temoin() == m.temoin)
    }

    // ------------------------------------------------------------ assembly
    /// Rebuilds the files in the target from what already exists, then downloads the rest.
    /// A cut loses nothing: next time, the good blocks are recognised.
    fn assembler(&self, m: &Manifeste, fichiers: &[&Fichier], cible: &Path, sources: &[(PathBuf, Manifeste)], suivi: &Suivi) -> Res<()> {
        if !self.invitation_correcte(m) {
            return Err(dit!("Le code n'est pas le bon.", "This is not the right code."));
        }
        let cle = if m.temoin.is_empty() { None } else { self.cle.as_ref() };
        let mut index: HashMap<&str, (PathBuf, u64)> = HashMap::new();
        for (d, s) in sources {
            for f in &s.fichiers {
                let mut o = 0;
                for b in &f.blocs {
                    index.entry(&b.h).or_insert_with(|| (d.join(&f.chemin), o));
                    o += b.t as u64;
                }
            }
        }
        suivi.phase(1, fichiers.iter().map(|f| f.taille).sum());
        // missing blocks: position in the package -> places to write
        let mut manquants: std::collections::BTreeMap<(u32, u64), (&Bloc, Vec<(usize, u64)>)> = Default::default();
        let mut ouverts = Vec::new();
        for (i, f) in fichiers.iter().enumerate() {
            let p = cible.join(&f.chemin);
            fs::create_dir_all(p.parent().unwrap()).map_err(dire(&dit!("dossier impossible à créer", "cannot create the folder")))?;
            let neuf = !p.exists();
            let mut h = OpenOptions::new().read(true).write(true).create(true).truncate(false).open(&p).map_err(dire(&dit!("écriture impossible", "cannot write")))?;
            h.set_len(f.taille).map_err(dire(&dit!("place insuffisante", "not enough space")))?;
            let mut o = 0;
            for b in &f.blocs {
                suivi.continuer()?;
                let bon = !neuf && lire_bloc(&mut h, o, b).is_some();
                if !bon {
                    let copie = index.get(b.h.as_str()).and_then(|(p, o)| lire_bloc(&mut File::open(p).ok()?, *o, b));
                    match copie {
                        Some(c) => ecrire_a(&mut h, o, &c)?,
                        None => manquants.entry((b.p, b.o)).or_insert((b, vec![])).1.push((i, o)),
                    }
                }
                o += b.t as u64;
                suivi.fait.fetch_add(b.t as u64, Relaxed);
            }
            ouverts.push(h);
        }
        suivi.phase(2, manquants.values().map(|(b, _)| b.c as u64).sum());
        let mut essais = 0;
        while !manquants.is_empty() {
            suivi.continuer()?;
            let avant = manquants.len();
            // neighbouring blocks: one request, 16 MB at most
            let ((paquet, debut), mut fin) = manquants.iter().next().map(|(q, (b, _))| (*q, q.1 + b.c as u64)).unwrap();
            let mut lot = vec![debut];
            for ((q, o), (b, _)) in manquants.iter().skip(1) {
                if *q != paquet || *o > fin + 4096 || o + b.c as u64 - debut > 16 << 20 {
                    break;
                }
                fin = o + b.c as u64;
                lot.push(*o);
            }
            let r = self.recevoir(m, paquet, debut, fin, &lot, &mut manquants, &mut ouverts, cle, suivi);
            if let Err(e) = r {
                if e == ARRET || (e.starts_with("place") || e.starts_with("not enough")) {
                    return Err(e);
                }
                essais = if manquants.len() < avant { 0 } else { essais + 1 };
                if essais >= 5 {
                    return Err(dit!("Le téléchargement s'est arrêté ({e}). Il reprendra où il en était.", "The download stopped ({e}). It will resume where it left off."));
                }
                // a damaged block is asked again at once; a lost connection gets time to come back
                for _ in 0..if e == ABIME { 0 } else { essais * essais * 5 } {
                    suivi.continuer()?;
                    std::thread::sleep(Duration::from_millis(100));
                }
            } else {
                essais = 0;
            }
        }
        suivi.phase(3, fichiers.iter().map(|f| f.taille).sum());
        for (f, h) in fichiers.iter().zip(ouverts) {
            suivi.continuer()?;
            h.sync_all().map_err(dire(&dit!("écriture impossible", "cannot write")))?;
            drop(h);
            if sha256_fichier(&cible.join(&f.chemin))? != f.sha256 {
                return Err(dit!("Le fichier {} est abîmé. Relance la mise à jour.", "The file {} is damaged. Start the update again.", f.chemin));
            }
            suivi.fait.fetch_add(f.taille, Relaxed);
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn recevoir(&self, m: &Manifeste, paquet: u32, debut: u64, fin: u64, lot: &[u64], manquants: &mut std::collections::BTreeMap<(u32, u64), (&Bloc, Vec<(usize, u64)>)>,
        ouverts: &mut [File], cle: Option<&Cle>, suivi: &Suivi) -> Res<()> {
        let r = self.demander(&self.paquet(m, paquet), Some((debut, fin)))?;
        let entier = r.status() == 200;
        let mut flux = r.into_body().into_reader();
        // a server without ranges sends everything: skip the beginning
        let mut place = if entier { 0 } else { debut };
        for o in lot {
            suivi.continuer()?;
            let (b, endroits) = manquants[&(paquet, *o)].clone();
            let saut = std::io::copy(&mut flux.by_ref().take(o - place), &mut std::io::sink()).map_err(dire(&dit!("liaison coupée", "connection lost")))?;
            if saut != o - place {
                return Err(dit!("liaison coupée", "connection lost"));
            }
            let mut brut = vec![0; b.c as usize];
            let mut n = 0;
            while n < brut.len() {
                suivi.continuer()?;
                let lu = flux.read(&mut brut[n..]).map_err(dire(&dit!("liaison coupée", "connection lost")))?;
                if lu == 0 {
                    suivi.fait.fetch_sub(n as u64, Relaxed);
                    return Err(dit!("liaison coupée", "connection lost"));
                }
                n += lu;
                suivi.fait.fetch_add(lu as u64, Relaxed);
            }
            place = o + b.c as u64;
            match deballer(b, brut, cle) {
                Ok(clair) => {
                    for (i, ou) in endroits {
                        ecrire_a(&mut ouverts[i], ou, &clair)?;
                    }
                }
                Err(e) => {
                    suivi.fait.fetch_sub(n as u64, Relaxed);
                    return Err(e);
                }
            }
            manquants.remove(&(paquet, *o));
        }
        Ok(())
    }

    // ------------------------------------------------------------ operations
    /// Installs the version without touching the one that works, then switches in one go.
    pub fn installer(&self, m: &Manifeste, brut: &[u8], sources: Vec<(PathBuf, Manifeste)>, suivi: &Suivi) -> Res<()> {
        let besoin = m.fichiers.iter().map(|f| f.taille).sum::<u64>() + (64 << 20);
        fs::create_dir_all(self.racine.join("versions")).map_err(dire(&dit!("dossier impossible à créer", "cannot create the folder")))?;
        let nom = m.dossier();
        let temp = self.racine.join("temp").join(&nom);
        if !temp.exists() && place_libre(&self.racine).is_some_and(|l| l < besoin) {
            return Err(dit!("place insuffisante : il faut {} Mo libres", "not enough space: {} MB needed", besoin >> 20));
        }
        let mut toutes = sources;
        let e = self.etat();
        for v in [&e.active, &e.precedente].into_iter().flatten() {
            if let Ok(x) = self.manifeste(v) {
                toutes.push((self.dossier(v), x));
            }
        }
        self.assembler(m, &m.fichiers.iter().collect::<Vec<_>>(), &temp, &toutes, suivi)?;
        // reinstalling the same version: the old one is set aside during the change
        let but = self.dossier(&nom);
        let ecart = self.racine.join("temp").join(format!("{nom}.ancienne"));
        let _ = fs::remove_dir_all(&ecart);
        if but.exists() {
            fs::rename(&but, &ecart).map_err(|_| dit!("Le jeu est encore ouvert. Ferme-le, puis recommence.", "The game is still open. Close it, then try again."))?;
        }
        if let Err(x) = fs::rename(&temp, &but) {
            let _ = fs::rename(&ecart, &but);
            return Err(dit!("installation impossible : {x}", "cannot install: {x}"));
        }
        let base = self.racine.join("versions");
        ecrire_dun_coup(&base.join(format!("{nom}.json")), brut)?;
        let mut n = e.clone();
        if n.active.as_ref() != Some(&nom) {
            n.precedente = n.active.take().filter(|v| self.dossier(v).join(&self.programme).is_file());
        }
        n.active = Some(nom);
        n.plus_haut = n.plus_haut.max(m.numero);
        if n.refusee == m.numero {
            n.refusee = 0;
        }
        self.noter(&n)?;
        self.menage(&n);
        Ok(())
    }

    /// Damaged or missing files of the active version.
    pub fn verifier(&self, suivi: &Suivi) -> Res<Vec<String>> {
        let nom = self.etat().active.ok_or(dit!("Aucune version installée.", "No version is installed."))?;
        let m = self.manifeste(&nom)?;
        suivi.phase(1, m.fichiers.iter().map(|f| f.taille).sum());
        let mut l = vec![];
        for f in &m.fichiers {
            suivi.continuer()?;
            if sha256_fichier(&self.dossier(&nom).join(&f.chemin)).ok().as_ref() != Some(&f.sha256) {
                l.push(f.chemin.clone());
            }
            suivi.fait.fetch_add(f.taille, Relaxed);
        }
        Ok(l)
    }

    /// Repairs the active version. Returns the number of files repaired.
    pub fn reparer(&self, suivi: &Suivi) -> Res<usize> {
        let nom = self.etat().active.ok_or(dit!("Aucune version installée.", "No version is installed."))?;
        let abimes = match self.verifier(suivi) {
            Ok(l) => l,
            Err(e) if e == ARRET => return Err(e),
            Err(_) => vec!["manifeste".into()],
        };
        if abimes.is_empty() {
            return Ok(0);
        }
        let (m, o) = match self.manifeste(&nom) {
            Ok(m) => (m, self.description(&nom)?),
            Err(_) => self.chercher()?,
        };
        self.installer(&m, &o, vec![], suivi)?;
        Ok(abimes.len())
    }

    /// Goes back to the previous version; the one we leave is no longer offered automatically.
    pub fn revenir(&self) -> Res<String> {
        let e = self.etat();
        let p = e.precedente.clone().ok_or(dit!("Il n'y a pas de version précédente.", "There is no previous version."))?;
        let m = self.manifeste(&p)?;
        if !self.dossier(&p).join(&self.programme).is_file() {
            return Err(dit!("La version précédente est incomplète.", "The previous version is incomplete."));
        }
        let quittee = e.active.as_ref().and_then(|a| a.split('-').next()?.parse().ok()).unwrap_or(0);
        self.noter(&Etat { active: Some(p), precedente: e.active, refusee: quittee, plus_haut: e.plus_haut })?;
        Ok(m.version)
    }

    /// Keeps the active and previous versions only. Touches nothing but folders created here.
    fn menage(&self, e: &Etat) {
        let garde = |n: &str| [&e.active, &e.precedente].iter().any(|v| v.as_deref() == Some(n));
        let _ = fs::remove_dir_all(self.racine.join("temp"));
        for d in fs::read_dir(self.racine.join("versions")).into_iter().flatten().flatten() {
            let n = d.file_name().to_string_lossy().to_string();
            let a_nous = n.len() > 7 && n[..6].bytes().all(|b| b.is_ascii_digit()) && &n[6..7] == "-";
            if d.path().is_dir() && a_nous && !garde(&n) && self.manifeste(&n).is_ok() && fs::remove_dir_all(d.path()).is_ok() {
                let _ = fs::remove_file(self.racine.join("versions").join(format!("{n}.json")));
            }
        }
    }

    /// Moves the active version to another folder without downloading it again.
    pub fn deplacer(&self, ailleurs: &Depot, suivi: &Suivi) -> Res<()> {
        let nom = self.etat().active.ok_or(dit!("Aucune version installée.", "No version is installed."))?;
        let m = self.manifeste(&nom)?;
        ailleurs.installer(&m, &self.description(&nom)?, vec![(self.dossier(&nom), m.clone())], suivi)?;
        // the new copy is checked: the old one can go
        self.noter(&Etat::default())?;
        self.menage(&Etat::default());
        let _ = fs::remove_file(self.racine.join("etat.json"));
        Ok(())
    }

    /// Prepares the new launcher and returns its path, checked.
    pub fn nouveau_launcher(&self, m: &Manifeste, suivi: &Suivi) -> Res<PathBuf> {
        let l = m.lanceur.as_ref().ok_or("pas de launcher dans cette version")?;
        let d = self.racine.join("launcher-nouveau");
        self.assembler(m, &[&l.fichier], &d, &[], suivi)?;
        Ok(d.join(&l.fichier.chemin))
    }
}

fn lire_bloc(f: &mut File, o: u64, b: &Bloc) -> Option<Vec<u8>> {
    let mut v = vec![0; b.t as usize];
    f.seek(SeekFrom::Start(o)).ok()?;
    f.read_exact(&mut v).ok()?;
    (sha256(&v) == b.h).then_some(v)
}

fn ecrire_a(f: &mut File, o: u64, v: &[u8]) -> Res<()> {
    f.seek(SeekFrom::Start(o)).and_then(|_| f.write_all(v)).map_err(dire(&dit!("place insuffisante ou disque protégé", "not enough space or protected disk")))
}

pub fn place_libre(p: &Path) -> Option<u64> {
    use std::os::windows::ffi::OsStrExt;
    let large: Vec<u16> = p.as_os_str().encode_wide().chain([0]).collect();
    let mut n = 0u64;
    let ok = unsafe { windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW(large.as_ptr(), &mut n, std::ptr::null_mut(), std::ptr::null_mut()) };
    (ok != 0).then_some(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_github_over_https() {
        for a in ["https://github.com/a/b", "https://release-assets.githubusercontent.com/x?y=1"] {
            assert!(adresse_permise(a), "{a}");
        }
        for a in ["http://github.com/a", "https://github.com.evil.io/a", "https://evil.io/github.com", "https://a@evil.githubusercontent.com:80/", "https://evil.io#.githubusercontent.com", "file:///c:/a"] {
            assert!(!adresse_permise(a), "{a}");
        }
    }

    /// Reads the real GitHub: cargo test -- --ignored
    #[test]
    #[ignore]
    fn real_github() {
        assert_eq!(crate::github::GitHub::depot_public("linkatplug/autoupdate-launcher-for-godot").unwrap(), "Linkatplug/AutoUpdate-Launcher-for-Godot");
        assert!(crate::github::GitHub::depot_public("linkatplug/this-does-not-exist-42").is_err());
        assert!(crate::github::GitHub::new("Linkatplug/AutoUpdate-Launcher-for-Godot", "github_pat_wrong").verifier("").unwrap_err().contains("does not know"));
        let d = |a: &str| Depot { racine: std::env::temp_dir(), adresse: format!("https://github.com/{a}/releases"), cle_publique: vec![], cle: None, jeu: String::new(), programme: String::new(), depuis: 0, finales: Default::default() };
        assert_eq!(d("Linkatplug/AutoUpdate-Launcher-for-Godot").derniere().unwrap_err(), absente());
        let g = d("godotengine/godot");
        let mut r = g.demander(&format!("{}/download/4.2-stable/SHA512-SUMS.txt", g.adresse), Some((10, 50))).unwrap();
        assert_eq!((r.status().as_u16(), r.body_mut().read_to_vec().unwrap().len()), (206, 40));
    }
}
