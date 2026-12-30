<p align="center"><img src="marque/logo.png" width="112" alt=""></p>

<p align="center">
<a href="README.md"><img src="docs/lang-en-on.png" height="44" alt="English (this page)"></a>
<a href="README.fr.md"><img src="docs/lang-fr.png" height="44" alt="Lire en français"></a>
</p>

# AutoUpdate Launcher for Godot

Make a launcher for your Godot game, send it to your friends once, and publish every update with one button. The builds are stored on GitHub, for free.

You get a single `.exe` with your game's name, icon and picture. It installs the game, keeps it up to date and repairs damaged files. No server to run, nothing to code.

**[Download version 1.0.10](https://github.com/Linkatplug/AutoUpdate-Launcher-for-Godot/releases/download/v1.0.10/AutoUpdate-Launcher-for-Godot-1.0.10.exe)** (one file, nothing to install)

![The kit, ready to publish an update](docs/publish.png)

## What you need

- Windows 10 or 11, 64-bit
- A Godot 4 project, with the Windows export templates installed
- A free GitHub account

## How it works

1. **Game.** Drop your Godot project folder. The kit finds the name, the icon and Godot itself, then shows the folder, the version and the last change so you can check it is the right copy.
2. **Look.** Pick a background picture and a button color, or [let the kit find your pictures](#icon-and-picture). The preview is the real launcher.
3. **GitHub.** Choose who can play, then where your builds go: a new public repository, or the one your game already has. The kit finds it on its own, explains what each choice does, and lets you pick.
4. **Key.** The kit opens the right GitHub page, already filled in, and shows you where to click.
5. **Launcher.** One click exports the game, uploads it and builds your launcher. Copy the message and send it to your players.

![The kit shows where to click on GitHub](docs/key.png)

After that, write one sentence about what's new and click **Publish**. You can also let the kit publish whenever you export from Godot. The kit opens on the list of your games: pick one to go on.

![The launcher your players see](docs/launcher.png)

In the launcher, **Tools** lets players repair the game, go back to the previous version, open the game's folder or move it.

The kit and the launcher open in English. Both can be switched to French.

## Icon and picture

Put your two pictures in a folder named `launcher`, next to `project.godot`. The kit loads them as soon as you give it your game.

```
my-game/
├── project.godot
└── launcher/
    ├── icon.png
    ├── background.png
    └── .gdignore
```

| File | Best size | Good to know |
|---|---|---|
| `icon.png` | 512 × 512, square | A transparent background is fine. One big, simple shape: Windows also shows it very small. |
| `background.png` | 1920 × 1080, landscape | No transparency. Keep the main subject on the right: the game's name and the update notes are written on the left. |
| `.gdignore` | empty file | Optional. Tells Godot to leave this folder out of your game. |

- PNG, JPG and WebP all work. Other sizes work too; the kit resizes them.
- No `launcher/icon.png`? The kit uses the icon set in your Godot project.
- Changed the icon later? Publish a version: your players' launcher and desktop shortcut follow.
- No `launcher/background.png`? You can pick a picture in the kit, or keep the plain background it makes from your icon.
- If your picture already shows the game's title, untick **Write the name on the picture** in the kit.
- To change the look later, replace the files and reopen the kit. The new look goes out with your next version.

### No pictures yet? Ask an AI

Copy this prompt into the AI you use. If it can open your files (Claude Code, Codex, Cursor...), start it in your game's folder. If it is a chat that makes images, describe your game or attach a few screenshots, then save the two pictures in the `launcher` folder yourself.

```text
I need two pictures for the launcher of my Godot game: an icon and a background.

First, learn what the game looks like. If you can open my files, read project.godot and look
at the game's own art, menus and screenshots. If you cannot, use the screenshots and the
description I give you, and ask me for them if they are missing. Match the game's style,
colors and characters. Do not invent a different look.

1. launcher/icon.png
   - PNG, exactly 512 x 512 pixels, transparent background allowed
   - one big, simple subject, centered, still easy to recognize at 32 x 32 pixels
   - no text

2. launcher/background.png
   - PNG, exactly 1920 x 1080 pixels, no transparency
   - main subject in the right third of the picture
   - left two thirds calm and rather dark: the launcher writes the game's name and the
     update notes there in light text
   - nothing important within 40 pixels of the edges: they may be cropped
   - no text, no logo, no buttons, no window frame

Where to put them:
- If you can write files, create a folder named "launcher" next to project.godot, save both
  pictures there with exactly these names, and add an empty file named ".gdignore" in the
  same folder. Do not change anything else in the project.
- If you cannot write files, give me both pictures to download with exactly these names.

If you cannot generate images, start from art or a screenshot that is already in the game
and crop and resize it. If there is nothing usable, tell me so instead of drawing
placeholder shapes, and write me a prompt for an image generator.

At the end, open both files, check their size and format, and show them to me.
```

Then open the kit and drop your game folder: both pictures are already in place.

## Good to know

**Small updates stay small.** Only the parts of the game that changed are uploaded and downloaded. In our test project, a one-line script change was a 13 KB download for a 37 MB game.

**"Only my friends" locks the game with a code.** The repository stays public, but the game files are encrypted, and all your friends use the same code. A friend can still pass the code on. You can change it: everyone then needs the new one for the next version, but the old code still opens the older versions.

**A player lost the invitation?** Click **Invite**, under the game's name. The kit writes the message again with the current link and code, and you can copy all of it or just the code.

**You can use your game's own repository** if it is public. Your code and your README stay as they are; the kit only adds releases, named `n1`, `n2` and so on, plus one called `launcher`. If your code is private, create a separate public repository for the builds.

**Windows may show a blue warning.** The launcher is not signed with a paid certificate, so SmartScreen may not know it. The message you send to your players explains what to click.

**Save a backup.** Every version is signed with a key that exists only on your PC. If you lose it, the launchers you already sent will refuse your new versions. *Settings > Backup* saves it. Keep that file private: it also holds your invitation code. It does not contain your GitHub key.

**Bad version?** Click **Restore** next to an older one. Players get it as an update.

**Done with a game?** **Delete**, in the list of games, removes it from the kit. Your Godot project and what is on GitHub stay. Without a backup, you can no longer update the players who already have that launcher.

**The kit updates itself.** When a new version is out, an orange button appears at the top of the window. One click installs it and restarts the kit. Your games, settings and keys are kept.

## Security

- Your GitHub key stays on your PC, locked with your Windows account. It only has access to the repository you choose, and it is never put in a launcher. GitHub has no key limited to releases: if you use your game's own repository, the key could also change its code. The kit never does. Prefer a separate repository if that bothers you.
- The launcher checks the signature of every version and the fingerprint of every file before installing. It refuses versions older than the one installed.
- GitHub only provides data. The program that PLAY starts is fixed inside the launcher.
- When the kit opens, it asks GitHub for the number of its latest version. It downloads that version only when you click, and checks its fingerprint before replacing itself.
- Nothing is collected or sent by the launcher. Diagnostics are copied to the clipboard only when the player asks.

## Build it yourself

Install [Rust](https://rustup.rs), then run `build.cmd`. The result is `dist\AutoUpdate-Launcher-for-Godot-<version>.exe`.

| Where | What |
|---|---|
| `src/bin/kit.rs` | The kit |
| `src/bin/lanceur.rs` | The launcher players receive |
| `src/bin/assembler.rs` | Puts the empty launcher inside the kit |
| `src/publication.rs`, `src/github.rs` | Publishing |
| `src/installation.rs` | Installing, updating, repairing |
| `src/maj.rs` | Updating the kit itself |
| `src/fabrique.rs` | Turns the empty launcher into yours, without a compiler |
| `src/exporter.rs` | Reads and exports the Godot project |
| `tests/fake_github.py` | A local stand-in for GitHub, for trying the whole journey offline |

`cargo test` runs the tests. `cargo test -- --ignored` also reads the real GitHub.

## License

[GPL-3.0](LICENSE). The launcher is a separate program that starts your game; it is not built into it. The fonts, Bricolage Grotesque and Atkinson Hyperlegible Next, are under the SIL Open Font License (see `polices/`).

Launcher By LNK Labs ©. Not affiliated with the Godot Engine or GitHub.

The kit's icon is based on the [Godot logo](https://godotengine.org/press/) by Andrea Calabró, modified, under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/).
