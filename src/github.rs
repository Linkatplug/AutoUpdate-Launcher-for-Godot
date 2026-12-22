//! What the kit asks GitHub: check the key, upload a version, show it in one go.
use crate::{installation::agent, *};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::time::Duration;

fn base(nom: &str, defaut: &str) -> String {
    reglage_essai("AUL_GITHUB").map(|b| b + "/" + nom).unwrap_or_else(|| defaut.into())
}

/// Releases page of an "owner/name" repository.
pub fn page(depot: &str) -> String {
    format!("{}/{depot}/releases", base("web", "https://github.com"))
}

/// Launcher address that never changes, to give to players.
pub fn adresse_lanceur(depot: &str, programme: &str) -> String {
    format!("{}/download/launcher/{}", page(depot), programme.replace(' ', "."))
}

pub fn page_nouveau_depot(nom: &str, jeu: &str) -> String {
    format!("https://github.com/new?name={}&visibility=public&description={}", coder(nom), coder(&dit!("Les versions de {jeu}", "Builds of {jeu}")))
}

/// Key creation page, already filled in. Only the repository is left to choose.
pub fn page_nouvelle_cle(jeu: &str, depot: &str) -> String {
    let nom: String = dit!("Publier {jeu}", "Publish {jeu}").chars().take(38).collect();
    format!("https://github.com/settings/personal-access-tokens/new?name={}&description={}&expires_in=none&contents=write&target_name={}", coder(&nom), coder(PRODUIT), coder(depot.split('/').next().unwrap_or("")))
}

pub fn coder(t: &str) -> String {
    t.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

/// Accepts "owner/repo", an address copied from the browser, or a git address.
pub fn lire_depot(t: &str) -> Option<String> {
    let t = t.trim().trim_end_matches('/');
    let t = t.split_once("github.com").map_or(t, |(_, r)| r.trim_start_matches([':', '/']));
    let mut p = t.split('/');
    let (a, b) = (p.next()?.trim(), p.next()?.trim());
    let b = b.trim_end_matches(".git").split(['?', '#']).next()?;
    let bon = |x: &str, plus: &str| !x.is_empty() && x.len() <= 100 && x.chars().all(|c| c.is_ascii_alphanumeric() || plus.contains(c));
    (bon(a, "-") && bon(b, "-_.") && b != "." && b != "..").then(|| format!("{a}/{b}"))
}

pub struct GitHub {
    pub depot: String,
    jeton: String,
    agent: ureq::Agent,
}

pub struct Publiee {
    pub id: u64,
    pub etiquette: String,
    pub brouillon: bool,
    /// name, size, identifier, complete
    pub fichiers: Vec<(String, u64, u64, bool)>,
}

impl Publiee {
    fn lire(v: &Value) -> Self {
        let fichiers = v["assets"].as_array().into_iter().flatten().map(|a| (a["name"].as_str().unwrap_or("").into(), a["size"].as_u64().unwrap_or(0), a["id"].as_u64().unwrap_or(0), a["state"] == "uploaded")).collect();
        Self { id: v["id"].as_u64().unwrap_or(0), etiquette: v["tag_name"].as_str().unwrap_or("").into(), brouillon: v["draft"] == true, fichiers }
    }
}

/// Counts what goes to GitHub and stops on request.
struct Compte<'a> {
    reste: &'a [u8],
    envoye: &'a AtomicU64,
    arret: &'a AtomicBool,
}

impl Read for Compte<'_> {
    fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> {
        if self.arret.load(Relaxed) {
            return Err(std::io::Error::other(installation::ARRET));
        }
        let n = self.reste.read(b)?;
        self.envoye.fetch_add(n as u64, Relaxed);
        Ok(n)
    }
}

impl GitHub {
    pub fn new(depot: &str, jeton: &str) -> Self {
        Self { depot: depot.into(), jeton: jeton.trim().into(), agent: agent(&base("api", "https://api.github.com")) }
    }

    fn appel(&self, methode: &str, chemin: &str, corps: Option<Value>) -> Res<(u16, Value)> {
        let u = format!("{}{chemin}", base("api", "https://api.github.com"));
        let mut q = ureq::http::Request::builder().method(methode).uri(u).header("accept", "application/vnd.github+json").header("x-github-api-version", "2022-11-28");
        if !self.jeton.is_empty() {
            q = q.header("authorization", format!("Bearer {}", self.jeton));
        }
        let o = corps.map(|c| c.to_string().into_bytes()).unwrap_or_default();
        let q = q.header("content-type", "application/json").body(&o[..]).map_err(|_| dit!("La clé contient un signe interdit. Copie-la de nouveau.", "The key contains a forbidden character. Copy it again."))?;
        let q = self.agent.configure_request(q).allow_non_standard_methods(true).build();
        let mut r = self.agent.run(q).map_err(|e| dit!("Pas de liaison avec GitHub ({e}).", "No connection to GitHub ({e})."))?;
        let t = r.body_mut().with_config().limit(32 << 20).read_to_vec().unwrap_or_default();
        Ok((r.status().as_u16(), serde_json::from_slice(&t).unwrap_or(Value::Null)))
    }

    fn erreur(n: u16, v: &Value) -> String {
        match n {
            401 => dit!("GitHub ne reconnaît pas cette clé. Elle est peut-être mal copiée, ou supprimée.", "GitHub does not know this key. It may be badly copied, or deleted."),
            403 if v["message"].as_str().unwrap_or("").contains("rate limit") => dit!("GitHub demande de patienter un peu. Réessaie dans quelques minutes.", "GitHub asks you to wait a little. Try again in a few minutes."),
            403 => dit!("Cette clé n'a pas le droit d'écrire. Il faut « Contents » sur « Read and write ».", "This key is not allowed to write. “Contents” must be “Read and write”."),
            404 => dit!("Cette clé ne voit pas le bon dépôt. Choisis-le dans « Only select repositories ».", "This key cannot see the right repository. Pick it under “Only select repositories”."),
            500.. => dit!("GitHub a un souci passager (code {n}). Réessaie dans un moment.", "GitHub has a temporary problem (code {n}). Try again in a moment."),
            _ => dit!("GitHub refuse (code {n}) : {}", "GitHub refuses (code {n}): {}", v["message"].as_str().unwrap_or("?")),
        }
    }

    fn bon(r: Res<(u16, Value)>) -> Res<Value> {
        match r? {
            (200..=299, v) => Ok(v),
            (n, v) => Err(Self::erreur(n, &v)),
        }
    }

    /// Exact name of a repository that anyone can see; nothing when it is private or missing.
    pub fn visible(depot: &str) -> Res<Option<String>> {
        match Self::new(depot, "").appel("GET", &format!("/repos/{depot}"), None)? {
            (200, v) => Ok(Some(v["full_name"].as_str().unwrap_or(depot).into())),
            (404, _) => Ok(None),
            (n, v) => Err(Self::erreur(n, &v)),
        }
    }

    /// The repository exists and anyone can download from it. Returns its exact name.
    pub fn depot_public(depot: &str) -> Res<String> {
        Self::visible(depot)?.ok_or_else(|| dit!("Je ne vois pas ce dépôt. S'il est privé, tes joueurs ne pourraient rien télécharger : crée un dépôt public rien que pour les versions.", "I cannot see this repository. If it is private, your players could not download anything: create a public one just for your versions."))
    }

    /// Proves that the key can write: adds the README, or a draft removed at once.
    pub fn verifier(&self, accueil: &str) -> Res<()> {
        let v = Self::bon(self.appel("GET", &format!("/repos/{}", self.depot), None))?;
        if v["private"] == true {
            return Err(dit!("Ce dépôt est privé : tes potes ne pourraient rien télécharger. Passe-le en « Public » dans ses réglages.", "This repository is private: your friends could not download anything. Make it “Public” in its settings."));
        }
        if self.accueillir(accueil, false)? {
            return Ok(());
        }
        let v = Self::bon(self.appel("POST", &format!("/repos/{}/releases", self.depot), Some(json!({ "tag_name": "essai-du-kit", "draft": true }))))?;
        Self::bon(self.appel("DELETE", &format!("/repos/{}/releases/{}", self.depot, v["id"]), None)).map(|_| ())
    }

    /// Writes README.md; an empty repository needs it before its first release. Returns true when something was written.
    pub fn accueillir(&self, texte: &str, remplacer: bool) -> Res<bool> {
        let chemin = format!("/repos/{}/contents/README.md", self.depot);
        let (n, v) = self.appel("GET", &chemin, None)?;
        let mut corps = json!({ "message": "Download page", "content": base64(texte.as_bytes()) });
        match n {
            200 if !remplacer => return Ok(false),
            200 if v["content"].as_str().unwrap_or("").replace('\n', "") == base64(texte.as_bytes()) => return Ok(false),
            // a README written by the owner is never replaced
            200 if !String::from_utf8_lossy(&debase64(v["content"].as_str().unwrap_or(""))).contains(PRODUIT) => return Ok(false),
            200 => corps["sha"] = v["sha"].clone(),
            // a repository that already holds a project is left as it is
            404 if self.appel("GET", &format!("/repos/{}/contents/", self.depot), None)?.0 == 200 => return Ok(false),
            404 => {}
            n => return Err(Self::erreur(n, &v)),
        }
        Self::bon(self.appel("PUT", &chemin, Some(corps))).map(|_| true)
    }

    pub fn publiees(&self) -> Res<Vec<Publiee>> {
        let mut l = vec![];
        for p in 1..=10 {
            let v = Self::bon(self.appel("GET", &format!("/repos/{}/releases?per_page=100&page={p}", self.depot), None))?;
            let a = v.as_array().cloned().unwrap_or_default();
            l.extend(a.iter().map(Publiee::lire));
            if a.len() < 100 {
                break;
            }
        }
        Ok(l)
    }

    /// Latest release of the repository, as GitHub describes it.
    pub fn derniere_page(&self) -> Res<Value> {
        Self::bon(self.appel("GET", &format!("/repos/{}/releases/latest", self.depot), None))
    }

    /// Prepares an invisible version.
    pub fn brouillon(&self, etiquette: &str, titre: &str, notes: &str) -> Res<Publiee> {
        Self::bon(self.appel("POST", &format!("/repos/{}/releases", self.depot), Some(json!({ "tag_name": etiquette, "name": titre, "body": notes, "draft": true })))).map(|v| Publiee::lire(&v))
    }

    /// Shows the version to everyone, in one go.
    pub fn montrer(&self, id: u64, derniere: bool) -> Res<()> {
        let corps = json!({ "draft": false, "make_latest": if derniere { "true" } else { "false" } });
        Self::bon(self.appel("PATCH", &format!("/repos/{}/releases/{id}", self.depot), Some(corps))).map(|_| ())
    }

    pub fn retirer(&self, id: u64) -> Res<()> {
        Self::bon(self.appel("DELETE", &format!("/repos/{}/releases/{id}", self.depot), None)).map(|_| ())
    }

    pub fn retirer_fichier(&self, id: u64) -> Res<()> {
        Self::bon(self.appel("DELETE", &format!("/repos/{}/releases/assets/{id}", self.depot), None)).map(|_| ())
    }

    pub fn renommer_fichier(&self, id: u64, nom: &str) -> Res<()> {
        Self::bon(self.appel("PATCH", &format!("/repos/{}/releases/assets/{id}", self.depot), Some(json!({ "name": nom })))).map(|_| ())
    }

    fn fichiers(&self, id: u64) -> Res<Vec<(String, u64, u64, bool)>> {
        Self::bon(self.appel("GET", &format!("/repos/{}/releases/{id}", self.depot), None)).map(|v| Publiee::lire(&v).fichiers)
    }

    /// Uploads a file; a cut upload is removed and started again.
    pub fn deposer(&self, id: u64, nom: &str, o: &[u8], envoye: &AtomicU64, arret: &AtomicBool) -> Res<u64> {
        let b = base("envois", "https://uploads.github.com");
        let u = format!("{b}/repos/{}/releases/{id}/assets?name={}", self.depot, coder(nom));
        let depart = envoye.load(Relaxed);
        let mut dernier = String::new();
        for essai in 0..4u64 {
            if arret.load(Relaxed) {
                return Err(installation::ARRET.into());
            }
            if essai > 0 {
                std::thread::sleep(Duration::from_secs(essai * 3));
                // what remains of a cut upload keeps the name: remove it, unless it is complete
                if let Some((_, t, a, complet)) = self.fichiers(id).ok().and_then(|l| l.into_iter().find(|f| f.0 == nom)) {
                    if complet && t == o.len() as u64 {
                        envoye.store(depart + t, Relaxed);
                        return Ok(a);
                    }
                    let _ = self.retirer_fichier(a);
                }
            }
            envoye.store(depart, Relaxed);
            let mut lu = Compte { reste: o, envoye, arret };
            let r = agent(&b).post(&u).header("authorization", format!("Bearer {}", self.jeton)).header("accept", "application/vnd.github+json").header("content-type", "application/octet-stream")
                .header("content-length", o.len().to_string()).config().timeout_recv_response(Some(Duration::from_secs(120))).build().send(ureq::SendBody::from_reader(&mut lu));
            match r {
                Ok(mut r) => {
                    let n = r.status().as_u16();
                    let v: Value = r.body_mut().read_to_string().ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null);
                    if let (201, Some(a)) = (n, v["id"].as_u64()) {
                        return Ok(a);
                    }
                    dernier = Self::erreur(n, &v);
                    if matches!(n, 401 | 403 | 404) {
                        break;
                    }
                }
                Err(_) if arret.load(Relaxed) => return Err(installation::ARRET.into()),
                Err(e) => dernier = dit!("La liaison a coupé pendant l'envoi ({e}).", "The connection was lost while uploading ({e})."),
            }
        }
        Err(dernier)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn comprend_un_depot() {
        for t in ["Moi/mon-jeu", " https://github.com/Moi/mon-jeu/ ", "https://github.com/Moi/mon-jeu/releases?x=1", "git@github.com:Moi/mon-jeu.git", "github.com/Moi/mon-jeu#readme"] {
            assert_eq!(lire_depot(t).as_deref(), Some("Moi/mon-jeu"), "{t}");
        }
        for t in ["", "Moi", "Moi/", "a b/c", "Moi/..", "../x"] {
            assert_eq!(lire_depot(t), None, "{t}");
        }
        assert_eq!(coder("Clé & co"), "Cl%C3%A9%20%26%20co");
        assert_eq!((base64(b"a"), base64(b"ab"), base64(b"abc")), ("YQ==".into(), "YWI=".into(), "YWJj".into()));
        assert_eq!([debase64("YQ=="), debase64("YW\nI="), debase64("YWJj")], [b"a".to_vec(), b"ab".to_vec(), b"abc".to_vec()]);
    }
}
