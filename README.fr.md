<p align="center"><img src="marque/logo.png" width="112" alt=""></p>

<p align="center">
<a href="README.md"><img src="docs/lang-en.png" height="44" alt="Read in English"></a>
<a href="README.fr.md"><img src="docs/lang-fr-on.png" height="44" alt="Français (cette page)"></a>
</p>

# AutoUpdate Launcher for Godot

Fabrique un launcher pour ton jeu Godot, envoie-le une seule fois à tes potes, puis publie chaque mise à jour avec un bouton. Les versions sont rangées sur GitHub, gratuitement.

Tu obtiens un seul `.exe`, avec le nom, l'icône et l'image de ton jeu. Il installe le jeu, le garde à jour et répare les fichiers abîmés. Pas de serveur à faire tourner, rien à coder.

**[Télécharger la version 1.0.10](https://github.com/Linkatplug/AutoUpdate-Launcher-for-Godot/releases/download/v1.0.10/AutoUpdate-Launcher-for-Godot-1.0.10.exe)** (un seul fichier, rien à installer)

Le kit s'ouvre en anglais : clique sur **Français**, en haut de la fenêtre.

![Le kit, prêt à publier une mise à jour](docs/publish.fr.png)

## Ce qu'il te faut

- Windows 10 ou 11, 64 bits
- Un projet Godot 4, avec les modèles d'exportation Windows installés
- Un compte GitHub gratuit

## Comment ça marche

1. **Jeu.** Glisse le dossier de ton projet Godot. Le kit trouve le nom, l'icône et Godot tout seul, puis te montre le dossier, la version et la dernière modification pour vérifier que c'est la bonne copie.
2. **Look.** Choisis une image de fond et une couleur de bouton, ou [laisse le kit trouver tes images](#icône-et-image). L'aperçu montre le vrai launcher.
3. **GitHub.** Choisis qui peut jouer, puis où vont tes versions : dans un nouveau dépôt public, ou dans celui que ton jeu a déjà. Le kit le trouve tout seul, t'explique ce que fait chaque choix et te laisse décider.
4. **Clé.** Le kit ouvre la bonne page de GitHub, déjà remplie, et te montre où cliquer.
5. **Launcher.** Un clic exporte le jeu, l'envoie et fabrique ton launcher. Copie le message et envoie-le à tes joueurs.

![Le kit montre où cliquer sur GitHub](docs/key.fr.png)

Ensuite, écris une phrase sur les nouveautés et clique sur **Publier**. Le kit peut aussi publier dès que tu exportes depuis Godot. Le kit s'ouvre sur la liste de tes jeux : choisis celui que tu veux.

![Le launcher que voient tes joueurs](docs/launcher.fr.png)

Dans le launcher, **Outils** permet de réparer le jeu, de revenir à la version précédente, d'ouvrir le dossier du jeu ou de le déplacer.

Le launcher prend la langue du kit au moment où tu publies. Chaque joueur peut en changer dans **Outils**.

## Icône et image

Mets tes deux images dans un dossier nommé `launcher`, à côté de `project.godot`. Le kit les charge dès que tu lui donnes ton jeu.

```
mon-jeu/
├── project.godot
└── launcher/
    ├── icon.png
    ├── background.png
    └── .gdignore
```

Garde bien ces noms de fichiers en anglais, c'est eux que le kit cherche.

| Fichier | Taille idéale | Bon à savoir |
|---|---|---|
| `icon.png` (l'icône) | 512 × 512, carré | Le fond transparent est permis. Une seule grande forme simple : Windows l'affiche aussi en tout petit. |
| `background.png` (l'image de fond) | 1920 × 1080, en largeur | Pas de transparence. Garde le sujet principal à droite : le nom du jeu et les nouveautés s'écrivent à gauche. |
| `.gdignore` | fichier vide | Facultatif. Dit à Godot de ne pas mettre ce dossier dans ton jeu. |

- PNG, JPG et WebP fonctionnent. Les autres tailles aussi, le kit les adapte.
- Pas de `launcher/icon.png` ? Le kit prend l'icône réglée dans ton projet Godot.
- Tu changes l'icône plus tard ? Publie une version : le launcher et le raccourci sur le bureau de tes joueurs suivent.
- Pas de `launcher/background.png` ? Tu peux choisir une image dans le kit, ou garder le fond simple qu'il fabrique à partir de ton icône.
- Si ton image montre déjà le titre du jeu, décoche **Écrire le nom sur l'image** dans le kit.
- Pour changer de look plus tard, remplace les fichiers et rouvre le kit. Le nouveau look part avec ta prochaine version.

### Pas encore d'images ? Demande à une IA

Copie ce texte dans l'IA que tu utilises. Si elle peut ouvrir tes fichiers (Claude Code, Codex, Cursor...), lance-la dans le dossier de ton jeu. Si c'est une discussion qui fabrique des images, décris ton jeu ou joins quelques captures d'écran, puis range toi-même les deux images dans le dossier `launcher`.

```text
J'ai besoin de deux images pour le launcher de mon jeu Godot : une icône et un fond.

D'abord, regarde à quoi ressemble le jeu. Si tu peux ouvrir mes fichiers, lis project.godot
et regarde les images du jeu, ses menus et ses captures d'écran. Sinon, sers-toi des captures
et de la description que je te donne, et demande-les-moi si elles manquent. Respecte le style,
les couleurs et les personnages du jeu. N'invente pas un autre look.

1. launcher/icon.png
   - PNG, exactement 512 x 512 pixels, fond transparent permis
   - un seul grand sujet simple, centré, encore reconnaissable en 32 x 32 pixels
   - aucun texte

2. launcher/background.png
   - PNG, exactement 1920 x 1080 pixels, sans transparence
   - sujet principal dans le tiers droit de l'image
   - les deux tiers gauches calmes et plutôt sombres : le launcher y écrit le nom du jeu
     et les nouveautés en clair
   - rien d'important à moins de 40 pixels des bords : ils peuvent être coupés
   - aucun texte, aucun logo, aucun bouton, aucun cadre de fenêtre

Où les mettre :
- Si tu peux écrire des fichiers, crée un dossier nommé « launcher » à côté de project.godot,
  enregistre les deux images dedans avec exactement ces noms, et ajoute un fichier vide nommé
  « .gdignore » dans le même dossier. Ne change rien d'autre dans le projet.
- Si tu ne peux pas écrire de fichiers, donne-moi les deux images à télécharger, avec
  exactement ces noms.

Si tu ne peux pas générer d'images, pars d'un dessin ou d'une capture qui existe déjà dans le
jeu, recadre et redimensionne. S'il n'y a rien d'utilisable, dis-le-moi au lieu de dessiner des
formes provisoires, et écris-moi un prompt pour un générateur d'images.

À la fin, ouvre les deux fichiers, vérifie leur taille et leur format, et montre-les-moi.
```

Ensuite, ouvre le kit et glisse le dossier de ton jeu : les deux images sont déjà en place.

## Bon à savoir

**Les petites mises à jour restent petites.** Seules les parties du jeu qui ont changé sont envoyées et téléchargées. Dans notre projet d'essai, changer une ligne de script donnait 13 Ko à télécharger, pour un jeu de 37 Mo.

**« Seulement mes potes » verrouille le jeu avec un code.** Le dépôt reste public, mais les fichiers du jeu sont chiffrés, et tous tes potes utilisent le même code. Un pote peut quand même le donner à quelqu'un. Tu peux le changer : tout le monde aura besoin du nouveau pour la version suivante, mais l'ancien ouvre toujours les anciennes versions.

**Un joueur a perdu l'invitation ?** Clique sur **Inviter**, sous le nom du jeu. Le kit réécrit le message avec le lien et le code actuels, et tu peux le copier en entier ou copier juste le code.

**Tu peux utiliser le dépôt de ton jeu** s'il est public. Ton code et ta page d'accueil restent comme ils sont ; le kit ajoute seulement des releases, nommées `n1`, `n2` et ainsi de suite, plus une nommée `launcher`. Si ton code est privé, crée un dépôt public à part pour les versions.

**Windows peut afficher un avertissement bleu.** Le launcher n'est pas signé avec un certificat payant, donc SmartScreen peut ne pas le connaître. Le message que tu envoies à tes joueurs explique où cliquer.

**Fais une copie de secours.** Chaque version est signée avec une clé qui n'existe que sur ton PC. Si tu la perds, les launchers déjà envoyés refuseront tes nouvelles versions. *Réglages > Copie de secours* l'enregistre. Garde ce fichier pour toi : il contient aussi ton code d'invitation. Il ne contient pas ta clé GitHub.

**Une version ratée ?** Clique sur **Remettre** à côté d'une plus ancienne. Tes joueurs la reçoivent comme une mise à jour.

**Fini avec un jeu ?** **Supprimer**, dans la liste des jeux, l'enlève du kit. Ton projet Godot et ce qui est sur GitHub restent en place. Sans copie de secours, tu ne pourras plus envoyer de mise à jour aux joueurs qui ont déjà ce launcher.

**Le kit se met à jour.** Quand une nouvelle version sort, un bouton orange apparaît en haut de la fenêtre. Un clic l'installe et relance le kit. Tes jeux, tes réglages et tes clés sont gardés.

## Sécurité

- Ta clé GitHub reste sur ton PC, verrouillée avec ton compte Windows. Elle n'ouvre que le dépôt que tu choisis, et elle n'est jamais mise dans un launcher. GitHub n'a pas de clé limitée aux releases : si tu utilises le dépôt de ton jeu, la clé pourrait aussi modifier son code. Le kit ne le fait jamais. Si ça te gêne, prends plutôt un dépôt à part.
- Le launcher vérifie la signature de chaque version et l'empreinte de chaque fichier avant d'installer. Il refuse les versions plus anciennes que celle installée.
- GitHub ne fournit que des données. Le programme lancé par le bouton JOUER est fixé dans le launcher.
- Quand le kit s'ouvre, il demande à GitHub le numéro de sa dernière version. Il ne la télécharge que si tu cliques, et vérifie son empreinte avant de se remplacer.
- Le launcher ne collecte et n'envoie rien. Le diagnostic est seulement copié dans le presse-papiers, quand le joueur le demande.

## Le compiler toi-même

Installe [Rust](https://rustup.rs), puis lance `build.cmd`. Le résultat est `dist\AutoUpdate-Launcher-for-Godot-<version>.exe`.

| Où | Quoi |
|---|---|
| `src/bin/kit.rs` | Le kit |
| `src/bin/lanceur.rs` | Le launcher que reçoivent les joueurs |
| `src/bin/assembler.rs` | Range le launcher vide dans le kit |
| `src/publication.rs`, `src/github.rs` | La publication |
| `src/installation.rs` | Installer, mettre à jour, réparer |
| `src/maj.rs` | La mise à jour du kit lui-même |
| `src/fabrique.rs` | Transforme le launcher vide en ton launcher, sans compilateur |
| `src/exporter.rs` | Lit et exporte le projet Godot |
| `tests/fake_github.py` | Un faux GitHub local, pour essayer tout le parcours hors ligne |

`cargo test` lance les tests. `cargo test -- --ignored` lit aussi le vrai GitHub.

## Licence

[GPL-3.0](LICENSE). Le launcher est un programme séparé qui démarre ton jeu ; il n'est pas intégré dedans. Les polices, Bricolage Grotesque et Atkinson Hyperlegible Next, sont sous licence SIL Open Font (voir `polices/`).

Launcher By LNK Labs ©. Sans lien avec Godot Engine ni GitHub.

L'icône du kit reprend le [logo de Godot](https://godotengine.org/press/), d'Andrea Calabró, modifié, sous licence [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/).
