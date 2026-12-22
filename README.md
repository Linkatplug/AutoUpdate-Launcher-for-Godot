<p align="center"><img src="marque/logo.png" width="112" alt=""></p>

# AutoUpdate Launcher for Godot

Make a launcher for your Godot game, send it to your friends once, and publish every update with one button. The builds are stored on GitHub, for free.

You get a single `.exe` with your game's name, icon and picture. It installs the game, keeps it up to date and repairs damaged files. No server to run, nothing to code.

**[Download the kit](https://github.com/Linkatplug/AutoUpdate-Launcher-for-Godot/releases/latest/download/AutoUpdate-Launcher-for-Godot.exe)** (one file, nothing to install)

![The kit, ready to publish an update](docs/publish.png)

## What you need

- Windows 10 or 11, 64-bit
- A Godot 4 project, with the Windows export templates installed
- A free GitHub account

## How it works

1. **Game.** Drop your Godot project folder. The kit finds the name, the icon and Godot itself.
2. **Look.** Pick a background picture and a button color. The preview is the real launcher.
3. **GitHub.** Choose who can play, then where your builds go: a new public repository, or the one your game already has. The kit finds it on its own, explains what each choice does, and lets you pick.
4. **Key.** The kit opens the right GitHub page, already filled in, and shows you where to click.
5. **Launcher.** One click exports the game, uploads it and builds your launcher. Copy the message and send it to your players.

![The kit shows where to click on GitHub](docs/key.png)

After that, write one sentence about what's new and click **Publish**. You can also let the kit publish whenever you export from Godot.

![The launcher your players see](docs/launcher.png)

The kit and the launcher open in English. Both can be switched to French.

## Good to know

**Small updates stay small.** Only the parts of the game that changed are uploaded and downloaded. In our test project, a one-line script change was a 13 KB download for a 37 MB game.

**"Only my friends" locks the game with a code.** The repository stays public, but the game files are encrypted, and all your friends use the same code. A friend can still pass the code on. You can change it: everyone then needs the new one for the next version, but the old code still opens the older versions.

**You can use your game's own repository** if it is public. Your code and your README stay as they are; the kit only adds releases, named `n1`, `n2` and so on, plus one called `launcher`. If your code is private, create a separate public repository for the builds.

**Windows may show a blue warning.** The launcher is not signed with a paid certificate, so SmartScreen may not know it. The message you send to your players explains what to click.

**Save a backup.** Every version is signed with a key that exists only on your PC. If you lose it, the launchers you already sent will refuse your new versions. *Settings > Backup* saves it. Keep that file private: it also holds your invitation code. It does not contain your GitHub key.

**Bad version?** Click **Restore** next to an older one. Players get it as an update.

## Security

- Your GitHub key stays on your PC, locked with your Windows account. It only has access to the repository you choose, and it is never put in a launcher. GitHub has no key limited to releases: if you use your game's own repository, the key could also change its code. The kit never does. Prefer a separate repository if that bothers you.
- The launcher checks the signature of every version and the fingerprint of every file before installing. It refuses versions older than the one installed.
- GitHub only provides data. The program that PLAY starts is fixed inside the launcher.
- Nothing is collected or sent by the launcher. Diagnostics are copied to the clipboard only when the player asks.

## Build it yourself

Install [Rust](https://rustup.rs), then run `build.cmd`. The result is `dist\AutoUpdate Launcher for Godot.exe`.

| Where | What |
|---|---|
| `src/bin/kit.rs` | The kit |
| `src/bin/lanceur.rs` | The launcher players receive |
| `src/bin/assembler.rs` | Puts the empty launcher inside the kit |
| `src/publication.rs`, `src/github.rs` | Publishing |
| `src/installation.rs` | Installing, updating, repairing |
| `src/fabrique.rs` | Turns the empty launcher into yours, without a compiler |
| `src/exporter.rs` | Reads and exports the Godot project |
| `tests/fake_github.py` | A local stand-in for GitHub, for trying the whole journey offline |

`cargo test` runs the tests. `cargo test -- --ignored` also reads the real GitHub.

## License

[GPL-3.0](LICENSE). The launcher is a separate program that starts your game; it is not built into it. The fonts, Bricolage Grotesque and Atkinson Hyperlegible Next, are under the SIL Open Font License (see `polices/`).

By LinkAtPlug. Not affiliated with the Godot Engine or GitHub.
