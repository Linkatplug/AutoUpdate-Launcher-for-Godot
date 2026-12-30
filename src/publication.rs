//! Publishes a version: export, cut into blocks, send only the new ones, show everything at once.
use crate::{github::*, installation::*, projet::*, *};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering::Relaxed;

/// Phases shown by the kit.
pub const EXPORT: u8 = 1;
pub const PREPARER: u8 = 2;
pub const ENVOYER: u8 = 3;
pub const CONTROLE: u8 = 4;

const PAQUET_MAX: usize = 48 << 20;
/// Above this many small packages, one clean full package is sent again.
const PAQUETS_MAX: usize = 24;

pub enum Source {
    /// The kit asks Godot to export
    Godot,
    /// Export already made by the user
    Export(PathBuf),
    /// Puts back a version that is still online
    Retour(Envoi),
}

pub fn identique() -> String {
    dit!("Rien n'a changé depuis la dernière version.", "Nothing changed since the last version.")
}

/// The repository holds versions signed with a key this game does not have.
pub fn autre_jeu() -> String {
    dit!("Ce dépôt contient déjà les versions d'un autre jeu, ou d'un jeu supprimé du kit.", "This repository already holds the versions of another game, or of a game deleted from the kit.")
}

struct Colis {
    paquets: Vec<Paquet>,
    neufs: Vec<Vec<u8>>,
    connus: HashMap<String, Bloc>,
    anciens: usize,
    etiquette: String,
}

impl Colis {
    fn ajouter(&mut self, chemin: &str, contenu: &[u8], cle: Option<&Cle>, suivi: &Suivi) -> Res<Fichier> {
        let morceaux = decouper(contenu);
        let connus = &self.connus;
        let fils = std::thread::available_parallelism().map_or(4, |n| (n.get() / 2).clamp(1, 12));
        let mut faits: Vec<Option<(String, Option<Vec<u8>>)>> = vec![None; morceaux.len()];
        let part = morceaux.len().div_ceil(fils).max(1);
        std::thread::scope(|s| {
            for (e, r) in morceaux.chunks(part).zip(faits.chunks_mut(part)) {
                s.spawn(move || {
                    for (m, c) in e.iter().zip(r) {
                        if suivi.arret.load(Relaxed) {
                            return;
                        }
                        let h = sha256(m);
                        *c = if connus.contains_key(&h) { Some((h, None)) } else { emballer(m, cle).ok().map(|o| (h, Some(o))) };
                        suivi.fait.fetch_add(m.len() as u64, Relaxed);
                    }
                });
            }
        });
        suivi.continuer()?;
        let mut blocs = vec![];
        for (m, f) in morceaux.iter().zip(faits) {
            let (h, o) = f.ok_or("compression")?;
            if !self.connus.contains_key(&h) {
                let o = o.ok_or("compression")?;
                if self.neufs.last().is_none_or(|n| n.len() + o.len() > PAQUET_MAX) {
                    self.paquets.push(Paquet { etiquette: self.etiquette.clone(), nom: format!("data{}.bin", self.neufs.len()), taille: 0 });
                    self.neufs.push(vec![]);
                }
                let (p, n) = (self.paquets.len() - 1, self.neufs.last_mut().unwrap());
                self.connus.insert(h.clone(), Bloc { h: h.clone(), t: m.len() as u32, p: p as u32, o: n.len() as u64, c: o.len() as u32 });
                n.extend(o);
                self.paquets[p].taille = n.len() as u64;
            }
            blocs.push(self.connus[&h].clone());
        }
        Ok(Fichier { chemin: chemin.into(), taille: contenu.len() as u64, sha256: sha256(contenu), blocs })
    }

    /// Drops the older packages that no block uses any more.
    fn alleger(&mut self, m: &mut Manifeste) {
        let tous = |m: &mut Manifeste, f: &mut dyn FnMut(&mut Bloc)| m.fichiers.iter_mut().chain(m.lanceur.iter_mut().map(|l| &mut l.fichier)).flat_map(|x| &mut x.blocs).for_each(f);
        let mut sert = vec![false; self.paquets.len()];
        tous(m, &mut |b| sert[b.p as usize] = true);
        let mut place = vec![0u32; sert.len()];
        let mut l = vec![];
        for (i, p) in self.paquets.iter().enumerate() {
            place[i] = l.len() as u32;
            if sert[i] || i >= self.anciens {
                l.push(p.clone());
            }
        }
        tous(m, &mut |b| b.p = place[b.p as usize]);
        m.paquets = l;
    }
}

/// Publishes and returns the updated game. `vide` is the empty launcher.
pub fn publier(mut p: Projet, version: &str, notes: &str, source: Source, vide: &[u8], base: &Path, suivi: &Suivi) -> Res<Projet> {
    if !version_sure(version) {
        return Err(dit!("Ce numéro de version ne convient pas. Exemple : 0.1.0", "This version number does not work. Example: 0.1.0"));
    }
    let travail = p.travail(base);
    let gh = GitHub::new(&p.depot, &p.jeton);
    let mut public = p.depot_public(base)?;
    let cle = p.cle();
    let temoin = cle.as_ref().map_or(String::new(), |c| c.temoin());

    // 1. the game files
    suivi.phase(EXPORT, 0);
    let mut vu = None;
    let fichiers = match &source {
        Source::Godot => {
            let m = exporter::modele(&p.dossier).ok_or(dit!("Il manque le préréglage d'exportation Windows. Regarde dans Réglages.", "The Windows export preset is missing. See Settings."))?;
            let but = travail.join("export").join(&p.programme);
            exporter::exporter(&p.godot, &p.dossier, &m.nom, &but, &suivi.arret)?;
            vu = m.sortie.and_then(|s| exporter::empreinte_export(&s));
            exporter::fichiers_du_jeu(&but, &p.programme, true)?
        }
        Source::Export(e) => {
            vu = exporter::empreinte_export(e);
            exporter::fichiers_du_jeu(e, &p.programme, false)?
        }
        Source::Retour(_) => vec![],
    };

    // 2. what is already online
    suivi.phase(PREPARER, 0);
    let publiees = liste(&gh, p.numero, suivi)?;
    let en_ligne = match derniere_en_ligne(&public, &publiees, &p.copie_version(base), suivi) {
        Err(e) if p.numero == 0 && e == signature_fausse() => {
            if !p.repartir {
                return Err(autre_jeu());
            }
            None
        }
        r => r?,
    };
    // leftovers of an interrupted publication
    for r in publiees.iter().filter(|r| r.brouillon && r.etiquette.strip_prefix('n').is_some_and(|n| n.parse::<u64>().is_ok())) {
        let _ = gh.retirer(r.id);
    }
    let la = |q: &Paquet| publiees.iter().any(|r| !r.brouillon && r.etiquette == q.etiquette && r.fichiers.iter().any(|f| f.0 == q.nom && f.1 == q.taille));
    let numero = publiees.iter().filter_map(|r| r.etiquette.strip_prefix('n')?.parse::<u64>().ok()).chain([p.numero, en_ligne.as_ref().map_or(0, |m| m.numero)]).max().unwrap_or(0) + 1;
    if p.repartir && en_ligne.is_none() {
        (p.depuis, public.depuis) = (numero, numero);
    }
    p.repartir = false;
    let mut colis = Colis { paquets: vec![], neufs: vec![], connus: Default::default(), anciens: 0, etiquette: etiquette(numero) };
    let ancien = match &source {
        Source::Retour(e) => Some(public.numero(e.numero).map_err(|x| if x == absente() { dit!("La {} n'est plus sur GitHub.", "Version {} is no longer on GitHub.", e.version) } else { x })?.0),
        _ => en_ligne.clone(),
    };
    if let Some(m) = &ancien {
        let bon = m.temoin == temoin && m.paquets.iter().all(la);
        if matches!(source, Source::Retour(_)) && !bon {
            return Err(dit!("Impossible de revenir à cette version : le code a changé depuis, ou ses fichiers ne sont plus sur GitHub.", "Cannot go back to this version: the code changed since, or its files are no longer on GitHub."));
        }
        if bon && (m.paquets.len() < PAQUETS_MAX || matches!(source, Source::Retour(_))) {
            colis.paquets = m.paquets.clone();
            colis.anciens = m.paquets.len();
            for b in m.fichiers.iter().chain(m.lanceur.iter().map(|l| &l.fichier)).flat_map(|f| &f.blocs) {
                colis.connus.entry(b.h.clone()).or_insert_with(|| b.clone());
            }
        }
    }

    // 3. the launcher: new number only when it really changed
    p.numero_lanceur = p.numero_lanceur.max(en_ligne.as_ref().and_then(|m| m.lanceur.as_ref()).map_or(0, |l| l.numero)).max(1);
    let mut lanceur = fabrique::fabriquer(vide, &p.contenu()?, &travail)?;
    let meme = en_ligne.as_ref().and_then(|m| m.lanceur.as_ref()).is_some_and(|l| l.numero == p.numero_lanceur && l.fichier.sha256 == sha256(&lanceur));
    if !meme && en_ligne.is_some() {
        p.numero_lanceur += 1;
        lanceur = fabrique::fabriquer(vide, &p.contenu()?, &travail)?;
    }

    // 4. blocks
    let mut m = Manifeste { format: FORMAT, jeu: p.jeu.clone(), version: version.into(), numero, notes: notes.trim().into(), date: 0, temoin, paquets: vec![], fichiers: vec![], lanceur: None };
    let total: u64 = fichiers.iter().map(|(_, c)| std::fs::metadata(c).map_or(0, |m| m.len())).sum::<u64>() + lanceur.len() as u64;
    suivi.phase(PREPARER, total);
    match (&source, ancien) {
        (Source::Retour(_), Some(a)) => m.fichiers = a.fichiers,
        _ => {
            for (nom, chemin) in &fichiers {
                let o = std::fs::read(chemin).map_err(|e| format!("{nom} : {e}"))?;
                m.fichiers.push(colis.ajouter(nom, &o, cle.as_ref(), suivi)?);
            }
        }
    }
    let f = colis.ajouter(&p.programme, &lanceur, cle.as_ref(), suivi)?;
    m.lanceur = Some(Lanceur { numero: p.numero_lanceur, fichier: f });
    let pareil = |a: &Manifeste| a.temoin == m.temoin && a.fichiers.len() == m.fichiers.len() && a.fichiers.iter().zip(&m.fichiers).all(|(x, y)| x.chemin == y.chemin && x.sha256 == y.sha256);
    if meme && en_ligne.as_ref().is_some_and(pareil) {
        if let Some(v) = vu {
            p.export_vu = v;
        }
        let _ = p.garder(base);
        return Err(identique());
    }
    colis.alleger(&mut m);
    m.controler(&p.jeu)?;
    m.date = maintenant();
    let signe = m.signer(&p.paire()?);

    // 5. upload, invisible until the end
    let nom = p.programme.replace(' ', ".");
    let nouveau_lanceur = !meme || !publiees.iter().any(|r| r.etiquette == "launcher" && !r.brouillon && r.fichiers.iter().any(|f| f.0 == nom && f.1 == lanceur.len() as u64));
    let poids: u64 = colis.neufs.iter().map(|n| n.len() as u64).sum::<u64>() + signe.len() as u64 + if nouveau_lanceur { lanceur.len() as u64 } else { 0 };
    suivi.phase(ENVOYER, poids);
    gh.accueillir(&p.accueil(), true)?;
    let b = gh.brouillon(&etiquette(numero), &format!("{} {version}", p.nom.trim()), notes.trim())?;
    let envoi = || -> Res<()> {
        for (i, n) in colis.neufs.iter().enumerate() {
            gh.deposer(b.id, &format!("data{i}.bin"), n, &suivi.fait, &suivi.arret)?;
        }
        gh.deposer(b.id, FICHIER_VERSION, &signe, &suivi.fait, &suivi.arret)?;
        if nouveau_lanceur {
            deposer_lanceur(&gh, &p, &publiees, &lanceur, suivi)?;
        }
        suivi.continuer()?;
        gh.montrer(b.id, true)
    };
    if let Err(e) = envoi() {
        let _ = gh.retirer(b.id);
        return Err(e);
    }

    // 6. online from here on: remember it, whatever happens next
    p.numero = numero;
    p.pret = true;
    if let Some(v) = vu {
        p.export_vu = v;
    }
    p.envois.insert(0, Envoi { numero, version: version.into(), notes: notes.trim().into(), date: maintenant() });
    p.envois.truncate(50);
    let l = p.lanceur_pret(base);
    let _ = std::fs::create_dir_all(l.parent().unwrap()).and_then(|_| std::fs::write(&l, &lanceur));
    let _ = ecrire_dun_coup(&p.copie_version(base), &signe);
    p.garder(base)?;
    let _ = std::fs::remove_dir_all(travail.join("export"));
    suivi.phase(CONTROLE, 0);
    controler(&public, numero)?;
    Ok(p)
}

/// Number of a published version, once its description has arrived.
fn numero_publie(r: &Publiee) -> Option<u64> {
    let n = r.etiquette.strip_prefix('n')?.parse().ok()?;
    (!r.brouillon && r.fichiers.iter().any(|f| f.0 == FICHIER_VERSION && f.3)).then_some(n)
}

fn patienter(suivi: &Suivi) -> Res<()> {
    std::thread::sleep(std::time::Duration::from_secs(2));
    suivi.continuer()
}

/// Everything on GitHub. The list can lag behind for a moment: wait for the last version we know of.
fn liste(gh: &GitHub, connu: u64, suivi: &Suivi) -> Res<Vec<Publiee>> {
    for _ in 0..4 {
        let l = gh.publiees()?;
        if l.iter().filter_map(numero_publie).max().unwrap_or(0) >= connu {
            return Ok(l);
        }
        patienter(suivi)?;
    }
    gh.publiees() // the owner really deleted it
}

/// Latest version online, from the real list. GitHub's "latest" address may answer "nothing" for
/// a few minutes after a publication: trusting it would send the whole game again.
fn derniere_en_ligne(public: &Depot, publiees: &[Publiee], copie: &Path, suivi: &Suivi) -> Res<Option<Manifeste>> {
    let n = publiees.iter().filter_map(numero_publie).max().unwrap_or(0);
    let gardee = std::fs::read(copie).ok().and_then(|o| Manifeste::ouvrir(&o, &public.cle_publique, &public.jeu).ok());
    if let Some(m) = gardee.filter(|m| m.numero == n || (m.numero > n && public.numero(m.numero).is_ok())) {
        return Ok(Some(m));
    }
    if n == 0 {
        return Ok(None);
    }
    for _ in 0..5 {
        match public.numero(n) {
            Ok(t) => return Ok(Some(t.0)),
            Err(e) if e == absente() => patienter(suivi)?,
            Err(e) => return Err(e),
        }
    }
    Err(dit!("GitHub ne me laisse pas encore relire la version en ligne. Rien n'a été envoyé. Réessaie dans une minute.", "GitHub does not let me read the online version yet. Nothing was uploaded. Try again in a minute."))
}

/// The launcher has its own page, so its link never changes.
fn deposer_lanceur(gh: &GitHub, p: &Projet, publiees: &[Publiee], o: &[u8], suivi: &Suivi) -> Res<()> {
    let nom = p.programme.replace(' ', ".");
    let page = publiees.iter().find(|r| r.etiquette == "launcher");
    let (id, neuf) = match page {
        Some(r) => (r.id, r.brouillon),
        None => (gh.brouillon("launcher", "Launcher", &dit!("Le launcher à télécharger.", "The launcher to download."))?.id, true),
    };
    // the old launcher stays available until the new one has fully arrived
    let essai = format!("new-{nom}");
    let ancien = |n: &str| page.and_then(|r| r.fichiers.iter().find(|f| f.0 == n)).map(|f| f.2);
    if let Some(f) = ancien(&essai) {
        gh.retirer_fichier(f)?;
    }
    let neuf_id = gh.deposer(id, &essai, o, &suivi.fait, &suivi.arret)?;
    if let Some(f) = ancien(&nom) {
        gh.retirer_fichier(f)?;
    }
    gh.renommer_fichier(neuf_id, &nom)?;
    if neuf { gh.montrer(id, false) } else { Ok(()) }
}

/// Reads the version back exactly like a player.
fn controler(d: &Depot, numero: u64) -> Res<()> {
    let limite = std::time::Instant::now() + std::time::Duration::from_secs(45);
    loop {
        let r = d.derniere().and_then(|(m, _)| if m.numero == numero { d.essayer_paquets(&m) } else { Err(dit!("GitHub montre encore la version {}", "GitHub still shows version {}", m.version)) });
        match r {
            Ok(()) => return Ok(()),
            Err(e) if std::time::Instant::now() > limite => return Err(dit!("La version est envoyée, mais je n'arrive pas encore à la relire ({e}). Regarde dans quelques minutes si ton launcher la voit.", "The version is uploaded, but I cannot read it back yet ({e}). Check in a few minutes that your launcher sees it.")),
            Err(_) => std::thread::sleep(std::time::Duration::from_secs(3)),
        }
    }
}
