# LetMeAFK

<p align="center"><img src="logo.png" alt="LetMeAFK logo: a crescent moon and Zz inside a white loop on a dark background" width="180"></p>

<p align="center">
  <a href="https://github.com/SkyeSlav/letmeafk/releases/latest"><img src="https://img.shields.io/github/v/release/SkyeSlav/letmeafk" alt="Latest release"></a>
  <a href="https://github.com/SkyeSlav/letmeafk/actions/workflows/release.yml"><img src="https://github.com/SkyeSlav/letmeafk/actions/workflows/release.yml/badge.svg" alt="Release build status"></a>
  <a href="LICENSE"><img src="https://img.shields.io/github/license/SkyeSlav/letmeafk" alt="License: MIT"></a>
  <a href="https://github.com/SkyeSlav/letmeafk/commits/main"><img src="https://img.shields.io/github/last-commit/SkyeSlav/letmeafk" alt="Last commit"></a>
</p>

<p align="center">
  <a href="https://github.com/SkyeSlav/letmeafk/stargazers"><img src="https://img.shields.io/github/stars/SkyeSlav/letmeafk" alt="Stars"></a>
  <a href="https://github.com/SkyeSlav/letmeafk/releases/latest"><img src="https://img.shields.io/github/downloads/SkyeSlav/letmeafk/total" alt="Downloads"></a>
  <a href="https://github.com/SkyeSlav/letmeafk"><img src="https://img.shields.io/github/languages/top/SkyeSlav/letmeafk" alt="Top language"></a>
  <a href="https://github.com/starling-client/starling"><img src="https://img.shields.io/badge/Starling-Preview%207-1f1e48" alt="Built for Starling Preview 7"></a>
</p>

Keeps you from going AFK. Toggle it with `/lmafk` or **F8** and it moves, jumps, sneaks, swings, punches and uses the held item on timers, walks a WASD cycle, 
turns the camera, swaps the hotbar and offhand, opens the inventory, eats when hungry, chats on a schedule or sends a small command instead, and logs out after 
a set time.

Built for Starling. The `.smod` is a Sunrise native mod, so it also
runs on Sunrise (Starling's upstream). Originally built for Horizon; the current
build is the `.smod` below — the `.hmod` is frozen at 1.0.0, see
[Legacy (.hmod)](#legacy-hmod).

> **Releases:** grab the ready-built file from the [latest release](https://github.com/SkyeSlav/letmeafk/releases/latest) — no build needed. 
`letmeafk-1.1.1.smod` is the Sunrise native build (SDK `814d486a`,
game 26.3). It loads on Starling Preview 7.

> AFK automation is against the rules on many servers. This mod moves, clicks, chats and sends commands for you — exactly the kind of input anticheats watch for
 — so using it can get you flagged, kicked, or banned, temporarily or permanently, even on a server where it seems to work fine. It does not hide itself from 
detection, and there is no way to use it safely on a server that forbids it. Check each server's rules before you turn it on, and use it at your own risk.

## Install

### Sunrise (`.smod`, 1.1.1)

Targets Starling; also compatible with Sunrise (Starling's upstream).

Download `letmeafk-1.1.1.smod` from the
[latest release](https://github.com/SkyeSlav/letmeafk/releases/latest),
then install it in the Sunrise launcher: Mods > Installed > Add from
source > Local `.smod` file. Or copy it into the instance's
`sunrise-native-mods/` folder and add `mod.letmeafk:true` to
`sunrise-mods.txt` in the same game folder. You can also install
straight from this repo (Add from source > Repository); the launcher
builds it from `smod/`.

Newly installed mods are off by default — enable it on the Mods page,
then turn it on with `/lmafk` or F8. First install shows a trust
notice: a native `.smod` runs unsandboxed on your machine, so the
launcher asks you to confirm it comes from a source you trust. The
install must allow native code.

Build it from this repo if you want (needs Rust 1.99+ and the
`cargo sunrise-mod` tool; the tool fetches the pinned SDK itself):

```sh
cd smod && cargo sunrise-mod build   # target/sunrise-mod/letmeafk-1.1.1.smod
```

## Commands

All commands start with `/lmafk` or `/letmeafk` — both roots do the same thing:

- `/lmafk` — toggle on/off
- `/lmafk status` — show what is on and how long you have been AFK
- `/lmafk reset` — restore the original AntiAfk defaults
- `/lmafk help` — list every subcommand
- `/lmafk interval set <secs>` — fixed delay between actions
- `/lmafk interval random <min> <max>` — random delay between actions
- `/lmafk interval` — show the current interval
- `/lmafk swing`, `/lmafk jump`, `/lmafk sneak`, `/lmafk movement` — toggle one feature
- `/lmafk punch` — attack whatever is under the crosshair, on the timed action. It can hit mobs, players and blocks, so only use it where that is safe.
- `/lmafk use` — use the held item, on the timed action. It does what a click does: place, throw, draw — so hold something harmless.
- `/lmafk spin [<secs>]` — toggle spinning, optionally at a set speed
- `/lmafk mousemovement [<range>]` — toggle camera movement, optionally with a set range
- `/lmafk eat [<level>]` — toggle auto-eat, optionally at a set hunger level
- `/lmafk hotbar`, `/lmafk offhand`, `/lmafk inventory`, `/lmafk jitter`, `/lmafk pause` — toggle one feature
- `/lmafk chat [add <message...> | list | clear]` — manage the auto-chat messages
- `/lmafk command` — send a small command now and then instead of a chat message; `/lmafk cmd add <command> | remove <number> | list | clear` — the command 
list; `/lmafk command min <secs>` / `max <secs>` — how often. The default list is `/letmeafk`, `/zzz` and `/afk-check`. `/zzz` and `/afk-check` do not exist, so the server
just answers "Unknown command" to you alone — nothing shows in public chat. `/letmeafk` is now the mod's own long root, so when the auto-command sends it the mod toggles instead; drop it from the list with `/lmafk cmd remove <number>` if you use the auto-command.
- `/lmafk disconnect [<radius>]` — toggle disconnecting when a player gets close
- `/lmafk damage` — toggle disconnecting the moment you take damage
- `/lmafk ignore add <name> | remove <name> | list` — players the disconnect check ignores
- `/lmafk logout <minutes>` / `/lmafk logout off` — automatic logout timer
- `/lmafk hud` — toggle the `[AFK] mm:ss` display
- `/lmafk random [<min> <max>]` — toggle random action intervals

## Settings

Everything above is also in the mod's settings page, grouped into eight clusters: Actions, Camera, Timing, Eating, Items, Chat, Safety, Display
 — 41 settings in total. The toggle key (F8 by default) can be rebound from the keybinds screen.

Out of the box it matches the original AntiAfk: only auto-jump (every 5 seconds) and auto-eat are on. Turn the rest on one by one with `/lmafk <feature>` or the
 settings page. If you installed the earlier test build, run `/lmafk reset` once — it kept the busier settings.

## Notes

- It never reconnects on its own: if you get disconnected, rejoin by hand.
- It disconnects you itself when a non-ignored player comes within your set radius, and when you take damage if that is on.
- It warns in chat at 80% of the logout timer, then logs out at 100%.
- It keeps working behind menus: jumping, swinging, eating, the camera and chat all continue while a screen is open. Only the movement keys hold still, so it 
never walks you anywhere while you are in a menu.
- The HUD timer draws at a fixed spot in the `.smod` build (the old corner placement has no equivalent in the new API yet).
- **Two-color chat** — chat lines carry an amber bold `[LetMeAFK]` tag and a moon-grey message.

## Legacy (.hmod)

- **1.0.0 `.hmod`** (`hmod/`): the native mod for Starling 0.9.0 and
  the Horizon launcher. Frozen — no new work goes here; new work is
  the `.smod` above. It puts all 41 settings on one long page instead
  of the eight clusters, and its HUD timer used the old corner
  placement.

## Credit

Inspired by AntiAfk for Fabric by CIOCOLATA47 (MIT). This is a clean-room rewrite for Starling/Horizon — no code from the original is used.

## Layout

- `smod/`: the 1.1.1 native `.smod` (Rust crate on the Sunrise mod API):
  `src/engine.rs` is the shared logic with its unit tests,
  `src/lib.rs` the hooks.
- `hmod/`: the frozen 1.0.0 `.hmod` source.
- `horizon-registry.toml`: name, summary, description, authors and license for the Horizon registry entry.

## License

MIT, see [LICENSE](LICENSE).
