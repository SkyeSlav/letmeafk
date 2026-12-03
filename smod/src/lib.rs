//! LetMeAFK for Sunrise (native .smod): the hooks that feed the
//! pure-logic engine in `engine.rs`.
//!
//! The engine keeps all state behind one mutex; the hooks do the game's I/O:
//! - `client_tick_pre` reads the local player (look, ground, hunger,
//!   hotbar food, nearby players), runs the engine, and acts on its
//!   answer: rotation through `set_local_rotation`, hotbar selection,
//!   holding the use key to eat (a resolved `key.use` mapping held down),
//!   inventory opens, swing and offhand swaps through raw packets, punch
//!   and use through one click each on the game's own mappings, chat
//!   messages and auto-commands, disconnects;
//! - `movement_input_update` applies the engine's wanted keys (the WASD walk
//!   cycle, timed jump, sneak toggle, random pauses) — it leaves the
//!   input alone while the mod is toggled off, so vanilla movement
//!   stands until the player turns it on. The event carries the key
//!   presses and the `[left, forward]` move vector; sprint is never
//!   touched;
//! - `input_key` toggles the mod on the registered keybind (default F8,
//!   rebindable in Controls — the bound key is read back through the
//!   resolved mod mapping, so a rebind keeps working);
//! - `render_gui_post` draws the `[AFK] mm:ss` timer in the top-left
//!   corner while the mod is on;
//! - `register_client_commands` declares `/lmafk` and `/letmeafk` and their usages to
//!   the chat tree, each carrying an executor, so typing it colours and
//!   completes like the game's own commands instead of showing red as
//!   unknown;
//! - `register` declares the settings on the mod's page and the toggle
//!   keybind; the settings are categorised under "LetMeAFK";
//! - `client_player_logging_in` resets the run per connection;
//! - `client_player_logging_out` records the last server's address, so the
//!   auto-reconnect in a later version is one call site (there is no
//!   `client_connect` in the mod API yet, so 1.1.0 does not reconnect).
//!
//! The registered settings hold the values the settings page edits.
//! The chat messages, the command list, the ignore list and the last
//! server live in the mod's own files under the game's `config/`
//! folder (`letmeafk-chat_messages`, `letmeafk-commands`,
//! `letmeafk-ignored_players`, `letmeafk-last_server`), so the
//! commands can still change them. On first load the files are
//! migrated from the old SDK's data files
//! (`sunrise-mod-data/letmeafk/` in the game folder) when the new
//! files do not exist yet; a fresh install has nothing to migrate.
//!
//! Chat lines the mod prints are branded amber (#dc8d2c) and bold, in
//! the glue `say()` helper only; the engine keeps returning plain lines.

use mod_api::{
    self, ClientHost, ClientPlayerLoggingInEvent, ClientPlayerLoggingOutEvent, ClientTickPreEvent,
    Command, CommandArgument, CommandArgumentValue, CommandInvocation, EntityRef, Hooks, Host, Identifier,
    InputKeyEvent, KeyAction, KeyRegistration, MovementInputUpdateEvent,
    RegisterClientCommandsEvent, Registrar, RegistrationContext, RenderGuiPostEvent,
    ServerboundPlayPacket, SettingChangedEvent, SettingKey, SettingSpec, SettingValue, Text,
    VanillaKeyMappingRef,
};
use mod_api::text::TextStyle;
use std::collections::HashMap;
use std::ops::ControlFlow;
use std::sync::{LazyLock, Mutex};

mod engine;

/// The settings the mod's page edits; the two lists live in files
/// of the same names under `config/`, so the commands can still change them.
const REGISTERED_SETTINGS: [&str; 41] = [
    "jump",
    "sneak",
    "swing",
    "punch",
    "use_item",
    "movement",
    "spin",
    "mouse_movement",
    "mouse_jitter",
    "random_pause",
    "random_interval",
    "auto_eat",
    "random_hotbar",
    "offhand_swap",
    "open_inventory",
    "auto_chat",
    "auto_command",
    "auto_disconnect",
    "disconnect_on_damage",
    "auto_logout",
    "hud",
    "action_delay",
    "min_secs",
    "max_secs",
    "spin_speed",
    "mouse_range",
    "eat_below",
    "hotbar_min",
    "hotbar_max",
    "offhand_min",
    "offhand_max",
    "offhand_hold",
    "inv_min",
    "inv_max",
    "inv_hold",
    "chat_min",
    "chat_max",
    "cmd_min",
    "cmd_max",
    "disconnect_radius",
    "logout_minutes",
];

/// Which cluster of the config page a setting belongs to. The game
/// renders one heading per category, so the 41 settings split into 8
/// clusters instead of one long list. An unknown key falls through to
/// "Uncategorised" on purpose: the test below fails on it, so a key
/// added to REGISTERED_SETTINGS without a mapping here is caught
/// instead of being silently misfiled under another cluster.
fn setting_category(key: &str) -> &'static str {
    match key {
        // Actions.
        "jump" | "sneak" | "swing" | "punch" | "use_item" | "movement" => "Actions",
        // Camera.
        "spin" | "spin_speed" | "mouse_movement" | "mouse_range" | "mouse_jitter" => "Camera",
        // Timing.
        "random_pause" | "random_interval" | "action_delay" | "min_secs" | "max_secs" => "Timing",
        // Eating.
        "auto_eat" | "eat_below" => "Eating",
        // Items.
        "random_hotbar" | "hotbar_min" | "hotbar_max" | "offhand_swap" | "offhand_min"
        | "offhand_max" | "offhand_hold" | "open_inventory" | "inv_min" | "inv_max"
        | "inv_hold" => "Items",
        // Chat.
        "auto_chat" | "chat_min" | "chat_max" | "auto_command" | "cmd_min" | "cmd_max" => "Chat",
        // Safety.
        "auto_disconnect" | "disconnect_radius" | "disconnect_on_damage" | "auto_logout"
        | "logout_minutes" => "Safety",
        // Display.
        "hud" => "Display",
        _ => "Uncategorised",
    }
}

/// The toggle settings (the rest are ranges).
const BOOL_SETTINGS: [&str; 21] = [
    "jump",
    "sneak",
    "swing",
    "punch",
    "use_item",
    "movement",
    "spin",
    "mouse_movement",
    "mouse_jitter",
    "random_pause",
    "random_interval",
    "auto_eat",
    "random_hotbar",
    "offhand_swap",
    "open_inventory",
    "auto_chat",
    "auto_command",
    "auto_disconnect",
    "disconnect_on_damage",
    "auto_logout",
    "hud",
];

/// New file names under `config/`; the old SDK's data-file names are
/// the same names without the `letmeafk-` prefix, for the one-time migration.
const CHAT_FILE: &str = "letmeafk-chat_messages";
const CMD_FILE: &str = "letmeafk-commands";
const IGNORED_FILE: &str = "letmeafk-ignored_players";
const LAST_SERVER_FILE: &str = "letmeafk-last_server";
const OLD_CHAT_FILE: &str = "chat_messages";
const OLD_CMD_FILE: &str = "commands";
const OLD_IGNORED_FILE: &str = "ignored_players";
const OLD_LAST_SERVER_FILE: &str = "last_server";

/// The toggle keybind's registration id and its default key.
const TOGGLE_KEY_ID: &str = "toggle_afk";
const TOGGLE_KEY_DEFAULT: &str = "key.keyboard.f8";

/// The player's own inventory menu, as the client shows it: 46 slots
/// (crafting result, grid and armour, then the main inventory and the
/// hotbar).
const INVENTORY_MENU_SLOTS: usize = 46;

/// The `minecraft:swing` packet's hand: the main hand.
const MAIN_HAND: u32 = 0;
/// The `minecraft:player_action` action for swapping with the offhand.
const SWAP_WITH_OFFHAND: u32 = 6;
/// The `minecraft:player_action` direction for the swap: down.
const DIRECTION_DOWN: u32 = 0;
/// The auto-disconnect box half-size: the largest radius the settings
/// page allows, so the engine's own radius check does the filtering.
const NEARBY_BOX: f64 = 64.0;

/// The owner-bound keys `register` returned for the registered settings.
static SETTING_KEYS: LazyLock<Mutex<HashMap<String, SettingKey>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

#[derive(Default)]
struct Mod {
    /// Whether a failed packet send has been told to the player this
    /// session, so a refused send does not spam chat every tick.
    send_failed: Mutex<bool>,
}

/// One file as text, if it exists and is UTF-8. When the new file does not
/// exist yet, the old SDK's data file is read instead and copied into the
/// new location, so saved chat messages, commands, the ignore list and
/// the last server survive the SDK move.
fn read_file(host: &dyn ClientHost, name: &str, old_name: &str) -> Option<String> {
    let path = host.config_dir().join(name);
    if let Ok(text) = std::fs::read_to_string(&path) {
        return Some(text);
    }
    let old_path = host
        .instance_dir()
        .join("sunrise-mod-data")
        .join(engine::ID)
        .join(old_name);
    let text = std::fs::read_to_string(old_path).ok()?;
    let _ = std::fs::write(&path, &text);
    Some(text)
}

/// Replace one file with `text`.
fn write_file(host: &dyn ClientHost, name: &str, text: &str) {
    let _ = std::fs::create_dir_all(host.config_dir());
    let _ = std::fs::write(host.config_dir().join(name), text);
}

/// The registered setting key for a setting name, if `register` ran.
fn setting_key(name: &str) -> Option<SettingKey> {
    SETTING_KEYS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(name)
        .copied()
}

/// Read the settings and files into the engine. The registered settings
/// come from the host's typed reads; the two lists come from files.
fn load(host: &dyn ClientHost) {
    let chat = read_file(host, CHAT_FILE, OLD_CHAT_FILE);
    let commands = read_file(host, CMD_FILE, OLD_CMD_FILE);
    let ignored = read_file(host, IGNORED_FILE, OLD_IGNORED_FILE);
    engine::load(&|key| match key {
        "jump"
        | "sneak"
        | "swing"
        | "punch"
        | "use_item"
        | "movement"
        | "spin"
        | "mouse_movement"
        | "mouse_jitter"
        | "random_pause"
        | "random_interval"
        | "auto_eat"
        | "random_hotbar"
        | "offhand_swap"
        | "open_inventory"
        | "auto_chat"
        | "auto_command"
        | "auto_disconnect"
        | "disconnect_on_damage"
        | "auto_logout"
        | "hud" => setting_key(key)
            .and_then(|k| host.setting_bool(k).ok())
            .map(|b| b.to_string()),
        "action_delay" | "min_secs" | "max_secs" | "spin_speed" | "mouse_range" | "eat_below"
        | "hotbar_min" | "hotbar_max" | "offhand_min" | "offhand_max" | "offhand_hold"
        | "inv_min" | "inv_max" | "inv_hold" | "chat_min" | "chat_max" | "cmd_min" | "cmd_max"
        | "disconnect_radius" | "logout_minutes" => setting_key(key)
            .and_then(|k| host.setting_f64(k).ok())
            .map(|f| format!("{f}")),
        "chat_messages" => chat.clone(),
        "commands" => commands.clone(),
        "ignored_players" => ignored.clone(),
        _ => None,
    });
}

/// Write the engine's queued store writes: registered settings through the
/// host, the two lists through their files.
fn persist(host: &mut dyn ClientHost) {
    let store = engine::take_store();
    if store.is_empty() {
        return;
    }
    for (key, value) in store {
        if key == "chat_messages" {
            write_file(host, CHAT_FILE, &value);
        } else if key == "commands" {
            write_file(host, CMD_FILE, &value);
        } else if key == "ignored_players" {
            write_file(host, IGNORED_FILE, &value);
        } else if REGISTERED_SETTINGS.contains(&key.as_str()) {
            if let Some(k) = setting_key(&key) {
                let setting = if BOOL_SETTINGS.contains(&key.as_str()) {
                    SettingValue::Toggle(value == "true")
                } else {
                    value
                        .parse::<f64>()
                        .map(SettingValue::Range)
                        .unwrap_or(SettingValue::Range(0.0))
                };
                let _ = host.set_setting(k, setting);
            }
        }
    }
}

/// A `minecraft:` id, or None when it does not parse.
fn ident(text: &str) -> Option<Identifier> {
    let (namespace, path) = text.split_once(':')?;
    Identifier::from_parts(namespace, path).ok()
}

/// Whether the player holds food in hotbar slot `slot` (0..9), read
/// from the inventory menu: the hotbar sits at menu slots 36..45.
fn slot_is_food(host: &dyn ClientHost, menu: &mod_api::MenuRef, slot: usize) -> bool {
    let Some(Some(stack)) = menu.slot(host, 36 + slot) else {
        return false;
    };
    host.item_default_component(stack.item(), "minecraft:food")
        .is_some()
}

/// A resolved vanilla mapping, or None when the name is unknown here.
fn vanilla_mapping(host: &dyn ClientHost, name: &str) -> Option<VanillaKeyMappingRef> {
    host.vanilla_key_mapping(name).ok()
}

/// Send one branded chat line: the tag in amber (#dc8d2c), bold, and the
/// message body in moon grey (#c3c6cf), two spans in one line. Built in
/// the glue `say()` helper only; the engine keeps returning plain lines.
/// `TextStyle` is `#[non_exhaustive]`, so it is built from its default
/// and the fields set, not from a struct literal.
fn say(host: &mut dyn ClientHost, line: &str) {
    let mut tag_style = TextStyle::default();
    tag_style.color = Some("#dc8d2c".to_string());
    tag_style.bold = Some(true);
    let mut body_style = TextStyle::default();
    body_style.color = Some("#c3c6cf".to_string());
    let text = Text::literal("[LetMeAFK] ")
        .with_style(tag_style)
        .append(Text::literal(line).with_style(body_style));
    let _ = host.chat_line(text);
}

/// What the adapter saw this tick. None when no player is in a world.
fn snapshot(host: &mut dyn ClientHost) -> Option<engine::Snapshot> {
    let mut snap = engine::Snapshot::default();
    let player = host.local_player()?;
    let (yaw, pitch) = host
        .camera()
        .map(|c| (c.yaw, c.pitch))
        .unwrap_or((0.0, 0.0));
    snap.yaw = yaw;
    snap.pitch = pitch;
    // The entity reads are methods on the refs, not on the host: the
    // host traits only carry the backend methods the game implements.
    // `PlayerRef` is `Copy`, so `player.into()` can make the entity
    // handle again wherever one is needed.
    let entity: EntityRef = player.into();
    snap.on_ground = entity.on_ground(&*host).unwrap_or(true);
    snap.screen_open = !host.playing() || host.observed_screen_id().is_some();
    snap.food_level = player.food(&*host).map(|f| f.level).unwrap_or(-1);
    snap.health = host
        .living(entity)
        .and_then(|living| living.health(&*host))
        .unwrap_or(-1.0);
    snap.selected_slot = player.selected_slot(&*host).unwrap_or(0);
    if let Some(menu) = player.container_menu(&*host)
        && menu.slot_count(&*host) == Some(INVENTORY_MENU_SLOTS)
    {
        for slot in 0..9usize {
            if slot_is_food(host, &menu, slot) {
                snap.food_slots.push(slot);
            }
        }
    }
    let pos = entity.position(&*host)?;
    snap.player_pos = pos;
    // Nearby players: every entity in the box whose type is the
    // player type, excluding the local player (same position — a
    // second player cannot stand on the exact same spot). The name
    // is the entity's name, which for a player is the profile name.
    // `entity_uuid` is server-side only, so it cannot tell the local
    // player from another here.
    if let Some(level) = player.level(&*host) {
        let min = [
            pos[0] - NEARBY_BOX,
            pos[1] - NEARBY_BOX,
            pos[2] - NEARBY_BOX,
        ];
        let max = [
            pos[0] + NEARBY_BOX,
            pos[1] + NEARBY_BOX,
            pos[2] + NEARBY_BOX,
        ];
        let mut nearby = Vec::new();
        let _ = level.visit_entities_in(&*host, min, max, &mut |other| {
            let is_player = other
                .kind(&*host)
                .and_then(|kind| kind.id(&*host))
                .map(|id| id.as_str() == "minecraft:player")
                .unwrap_or(false);
            if !is_player {
                return ControlFlow::Continue(());
            }
            if let Some(epos) = other.position(&*host) {
                if epos == pos {
                    return ControlFlow::Continue(());
                }
                if let Some(name) = other.name(&*host) {
                    nearby.push((name, epos));
                }
            }
            ControlFlow::Continue(())
        });
        snap.nearby = nearby;
    }
    snap.using_item = host.local_item_use().is_some();
    Some(snap)
}

/// A Minecraft protocol VarInt (LEB128, seven bits a byte).
fn write_varint(out: &mut Vec<u8>, mut value: u32) {
    loop {
        let mut byte = (value & 0x7F) as u8;
        value >>= 7;
        if value != 0 {
            byte |= 0x80;
        }
        out.push(byte);
        if value == 0 {
            break;
        }
    }
}

/// Send one raw packet, reporting the first refusal of the session to
/// the player once. False when the packet could not be sent.
fn send_packet(
    host: &mut dyn ClientHost,
    id_text: &str,
    body: Vec<u8>,
    reported: &Mutex<bool>,
) -> bool {
    let Some(id) = ident(id_text) else {
        return false;
    };
    match host.send_packet(ServerboundPlayPacket::new(id, body)) {
        Ok(()) => true,
        Err(error) => {
            let mut reported = reported.lock().unwrap_or_else(|e| e.into_inner());
            if !*reported {
                *reported = true;
                say(
                    host,
                    &format!("Could not send the {id_text} packet: {error:?}"),
                );
            }
            false
        }
    }
}

/// Swing the main hand: a `minecraft:swing` packet, VarInt hand.
/// Not a click of `key.attack` — that starts a real attack and
/// could hit an entity under the crosshair.
fn send_swing(host: &mut dyn ClientHost, reported: &Mutex<bool>) -> bool {
    let mut body = Vec::with_capacity(1);
    write_varint(&mut body, MAIN_HAND);
    send_packet(host, "minecraft:swing", body, reported)
}

/// The body of a `minecraft:player_action` packet: VarInt action, a
/// BlockPos (one packed i64, big-endian), VarInt direction, VarInt
/// sequence. The sequence is 0 here, as vanilla sends for the
/// offhand swap (and Geyser does for non-dig actions): the server
/// only uses it to acknowledge block-break predictions. An earlier
/// build left the sequence out entirely, so the packet was truncated
/// and the server never swapped — the swap silently did nothing.
fn player_action_body(action: u32) -> Vec<u8> {
    let mut body = Vec::with_capacity(17);
    write_varint(&mut body, action);
    body.extend_from_slice(&0i64.to_be_bytes());
    write_varint(&mut body, DIRECTION_DOWN);
    write_varint(&mut body, 0);
    body
}

/// Send a `minecraft:player_action` packet. The swap uses action 6
/// (`SWAP_ITEM_WITH_OFFHAND`), BlockPos.ZERO and direction down —
/// exactly the packet vanilla sends for the offhand key.
fn send_player_action(host: &mut dyn ClientHost, action: u32, reported: &Mutex<bool>) -> bool {
    send_packet(
        host,
        "minecraft:player_action",
        player_action_body(action),
        reported,
    )
}

/// The toggle keybind's bound key, as Controls shows it — the saved
/// binding, or the default when there is none.
fn toggle_key(host: &dyn ClientHost) -> String {
    if let Ok(mapping) = host.mod_key_mapping(engine::ID, TOGGLE_KEY_ID)
        && let Ok((key, _)) = mapping.binding(host)
    {
        return key.to_string();
    }
    TOGGLE_KEY_DEFAULT.to_string()
}

/// Render one parsed argument back to the text the player typed: a
/// `String` (word/string/greedy text) arrives as typed, numbers as
/// decimal.
fn render_argument(value: &CommandArgumentValue) -> String {
    match value {
        CommandArgumentValue::String(text) => text.clone(),
        CommandArgumentValue::Integer(n) => n.to_string(),
        CommandArgumentValue::Long(n) => n.to_string(),
        CommandArgumentValue::Number(n) => {
            if n.fract() == 0.0 {
                format!("{}", *n as i64)
            } else {
                format!("{n}")
            }
        }
        CommandArgumentValue::Boolean(b) => b.to_string(),
        _ => String::new(),
    }
}

/// Rebuild the typed command line from a v3 invocation, WITH a leading
/// slash: the engine's `command()` strips an optional `/` and answers the
/// bare root, so the rebuilt line keeps the slash exactly as typed.
fn rebuild_command_line(literals: &[String], arguments: &[CommandArgument]) -> String {
    let mut line = format!("/{}", literals.join(" "));
    for argument in arguments {
        line.push(' ');
        line.push_str(&render_argument(&argument.value));
    }
    line
}

/// One `/lmafk` or `/letmeafk` usage, answered through the engine. The executor is a
/// plain function: it uses the module-level state, never borrows the
/// registration event.
fn execute_command(host: &mut dyn ClientHost, invocation: &CommandInvocation) -> Option<i32> {
    if !host.on(engine::ID) {
        return None;
    }
    load(host);
    let line = rebuild_command_line(&invocation.literals, &invocation.arguments);
    let out = engine::command(&line)?;
    for line in out.lines {
        say(host, &line);
    }
    persist(host);
    Some(0)
}

#[mod_api::sunrise_mod]
impl Hooks for Mod {
    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        // The page is one flat list the game renders in
        // registration order, categorised under "LetMeAFK" — so the
        // settings are registered in clusters, each range right under
        // the feature it belongs to: actions, camera, timing, eating,
        // items, chat, safety, display.
        let mut keys = HashMap::new();
        // Actions.
        if let Ok(k) = r.register_setting(SettingSpec::toggle("jump", "Auto jump", true)) {
            keys.insert("jump".to_string(), k);
        }
        if let Ok(k) = r.register_setting(SettingSpec::toggle("sneak", "Sneak mode", false)) {
            keys.insert("sneak".to_string(), k);
        }
        if let Ok(k) = r.register_setting(SettingSpec::toggle("swing", "Swing hand", false)) {
            keys.insert("swing".to_string(), k);
        }
        if let Ok(k) = r.register_setting(SettingSpec::toggle("punch", "Punch", false)) {
            keys.insert("punch".to_string(), k);
        }
        if let Ok(k) = r.register_setting(SettingSpec::toggle("use_item", "Use item", false)) {
            keys.insert("use_item".to_string(), k);
        }
        if let Ok(k) = r.register_setting(SettingSpec::toggle("movement", "Player movement", false))
        {
            keys.insert("movement".to_string(), k);
        }
        // Camera.
        if let Ok(k) = r.register_setting(SettingSpec::toggle("spin", "Auto spin", false)) {
            keys.insert("spin".to_string(), k);
        }
        if let Ok(k) = r.register_setting(SettingSpec::range(
            "spin_speed",
            "Spin speed (seconds per turn)",
            2.0,
            30.0,
            1.0,
            5.0,
        )) {
            keys.insert("spin_speed".to_string(), k);
        }
        if let Ok(k) = r.register_setting(SettingSpec::toggle(
            "mouse_movement",
            "Mouse movement",
            false,
        )) {
            keys.insert("mouse_movement".to_string(), k);
        }
        if let Ok(k) = r.register_setting(SettingSpec::range(
            "mouse_range",
            "Mouse movement range",
            5.0,
            90.0,
            5.0,
            60.0,
        )) {
            keys.insert("mouse_range".to_string(), k);
        }
        if let Ok(k) = r.register_setting(SettingSpec::toggle("mouse_jitter", "Mouse jitter", false))
        {
            keys.insert("mouse_jitter".to_string(), k);
        }
        // Timing.
        if let Ok(k) = r.register_setting(SettingSpec::toggle("random_pause", "Random pauses", false))
        {
            keys.insert("random_pause".to_string(), k);
        }
        if let Ok(k) = r.register_setting(SettingSpec::toggle(
            "random_interval",
            "Random intervals",
            false,
        )) {
            keys.insert("random_interval".to_string(), k);
        }
        if let Ok(k) = r.register_setting(SettingSpec::range(
            "action_delay",
            "Action delay",
            0.5,
            60.0,
            0.5,
            5.0,
        )) {
            keys.insert("action_delay".to_string(), k);
        }
        if let Ok(k) = r.register_setting(SettingSpec::range(
            "min_secs",
            "Random interval min",
            0.5,
            60.0,
            0.5,
            3.0,
        )) {
            keys.insert("min_secs".to_string(), k);
        }
        if let Ok(k) = r.register_setting(SettingSpec::range(
            "max_secs",
            "Random interval max",
            0.5,
            60.0,
            0.5,
            7.0,
        )) {
            keys.insert("max_secs".to_string(), k);
        }
        // Eating.
        if let Ok(k) = r.register_setting(SettingSpec::toggle("auto_eat", "Auto eat", true)) {
            keys.insert("auto_eat".to_string(), k);
        }
        if let Ok(k) = r.register_setting(SettingSpec::range(
            "eat_below",
            "Eat below hunger",
            1.0,
            20.0,
            1.0,
            16.0,
        )) {
            keys.insert("eat_below".to_string(), k);
        }
        // Items.
        if let Ok(k) = r.register_setting(SettingSpec::toggle("random_hotbar", "Random hotbar", false))
        {
            keys.insert("random_hotbar".to_string(), k);
        }
        if let Ok(k) = r.register_setting(SettingSpec::range(
            "hotbar_min",
            "Hotbar min",
            1.0,
            120.0,
            1.0,
            5.0,
        )) {
            keys.insert("hotbar_min".to_string(), k);
        }
        if let Ok(k) = r.register_setting(SettingSpec::range(
            "hotbar_max",
            "Hotbar max",
            1.0,
            300.0,
            1.0,
            15.0,
        )) {
            keys.insert("hotbar_max".to_string(), k);
        }
        if let Ok(k) = r.register_setting(SettingSpec::toggle("offhand_swap", "Offhand swap", false))
        {
            keys.insert("offhand_swap".to_string(), k);
        }
        if let Ok(k) = r.register_setting(SettingSpec::range(
            "offhand_min",
            "Offhand min",
            1.0,
            300.0,
            1.0,
            15.0,
        )) {
            keys.insert("offhand_min".to_string(), k);
        }
        if let Ok(k) = r.register_setting(SettingSpec::range(
            "offhand_max",
            "Offhand max",
            1.0,
            600.0,
            1.0,
            45.0,
        )) {
            keys.insert("offhand_max".to_string(), k);
        }
        if let Ok(k) = r.register_setting(SettingSpec::range(
            "offhand_hold",
            "Offhand hold",
            1.0,
            30.0,
            1.0,
            3.0,
        )) {
            keys.insert("offhand_hold".to_string(), k);
        }
        if let Ok(k) = r.register_setting(SettingSpec::toggle(
            "open_inventory",
            "Open inventory",
            false,
        )) {
            keys.insert("open_inventory".to_string(), k);
        }
        if let Ok(k) = r.register_setting(SettingSpec::range(
            "inv_min",
            "Inventory min",
            1.0,
            300.0,
            1.0,
            10.0,
        )) {
            keys.insert("inv_min".to_string(), k);
        }
        if let Ok(k) = r.register_setting(SettingSpec::range(
            "inv_max",
            "Inventory max",
            1.0,
            600.0,
            1.0,
            25.0,
        )) {
            keys.insert("inv_max".to_string(), k);
        }
        if let Ok(k) = r.register_setting(SettingSpec::range(
            "inv_hold",
            "Inventory hold",
            1.0,
            30.0,
            1.0,
            2.0,
        )) {
            keys.insert("inv_hold".to_string(), k);
        }
        // Chat.
        if let Ok(k) = r.register_setting(SettingSpec::toggle(
            "auto_chat",
            "Auto chat messages",
            false,
        )) {
            keys.insert("auto_chat".to_string(), k);
        }
        if let Ok(k) = r.register_setting(SettingSpec::range(
            "chat_min", "Chat min", 1.0, 1200.0, 1.0, 30.0,
        )) {
            keys.insert("chat_min".to_string(), k);
        }
        if let Ok(k) = r.register_setting(SettingSpec::range(
            "chat_max", "Chat max", 1.0, 3600.0, 1.0, 120.0,
        )) {
            keys.insert("chat_max".to_string(), k);
        }
        if let Ok(k) = r.register_setting(SettingSpec::toggle("auto_command", "Auto command", false))
        {
            keys.insert("auto_command".to_string(), k);
        }
        if let Ok(k) = r.register_setting(SettingSpec::range(
            "cmd_min",
            "Command min",
            1.0,
            1200.0,
            1.0,
            30.0,
        )) {
            keys.insert("cmd_min".to_string(), k);
        }
        if let Ok(k) = r.register_setting(SettingSpec::range(
            "cmd_max",
            "Command max",
            1.0,
            3600.0,
            1.0,
            120.0,
        )) {
            keys.insert("cmd_max".to_string(), k);
        }
        // Safety.
        if let Ok(k) = r.register_setting(SettingSpec::toggle(
            "auto_disconnect",
            "Auto disconnect",
            false,
        )) {
            keys.insert("auto_disconnect".to_string(), k);
        }
        if let Ok(k) = r.register_setting(SettingSpec::range(
            "disconnect_radius",
            "Disconnect radius",
            1.0,
            64.0,
            1.0,
            10.0,
        )) {
            keys.insert("disconnect_radius".to_string(), k);
        }
        if let Ok(k) = r.register_setting(SettingSpec::toggle(
            "disconnect_on_damage",
            "Disconnect on damage",
            false,
        )) {
            keys.insert("disconnect_on_damage".to_string(), k);
        }
        if let Ok(k) = r.register_setting(SettingSpec::toggle("auto_logout", "Auto logout", false))
        {
            keys.insert("auto_logout".to_string(), k);
        }
        if let Ok(k) = r.register_setting(SettingSpec::range(
            "logout_minutes",
            "Auto-logout after (minutes)",
            0.0,
            240.0,
            5.0,
            30.0,
        )) {
            keys.insert("logout_minutes".to_string(), k);
        }
        // Display.
        if let Ok(k) = r.register_setting(SettingSpec::toggle("hud", "AFK timer HUD", true)) {
            keys.insert("hud".to_string(), k);
        }
        *SETTING_KEYS.lock().unwrap_or_else(|e| e.into_inner()) = keys;
        for key in REGISTERED_SETTINGS {
            let _ = r.categorize_setting(key, setting_category(key));
        }
        r.register_key_mapping(
            KeyRegistration::new(TOGGLE_KEY_ID, TOGGLE_KEY_DEFAULT).label("Toggle LetMeAFK"),
        );
    }

    fn client_tick_pre(&self, host: &mut dyn ClientHost, _event: &mut ClientTickPreEvent) {
        if !host.on(engine::ID) {
            // Off: forget the run, so turning it back on does not
            // resume a stale walk cycle or eat.
            engine::reset();
            return;
        }
        load(host);
        let Some(snap) = snapshot(host) else {
            // No player in a world: the run is over until the player
            // joins again and toggles on.
            engine::reset();
            return;
        };
        let out = engine::tick(snap);
        if let Some((yaw, pitch)) = out.rotation {
            let _ = host.set_local_rotation(yaw, pitch);
        }
        if let Some(slot) = out.select_slot {
            let _ = host.select_hotbar_slot(slot);
        }
        if let Some(hold) = out.hold_use {
            // Hold (or release) the use mapping itself: the game
            // starts and repeats the eat while it is held, as the
            // player's own key would.
            if let Some(mapping) = vanilla_mapping(host, "key.use") {
                let _ = mapping.set_down(host, hold);
            }
        }
        if out.open_inventory {
            let _ = host.open_inventory();
        }
        if out.close_screen {
            let _ = host.close_screen();
        }
        if out.swing {
            send_swing(host, &self.send_failed);
        }
        if out.punch {
            // One click of the attack mapping: the game attacks
            // whatever is under the crosshair, as the player's own
            // click would. Dropped while a screen is open.
            if let Some(mapping) = vanilla_mapping(host, "key.attack") {
                let _ = mapping.click(host);
            }
        }
        if out.use_item {
            // One click of the use mapping: the held item's own use.
            if let Some(mapping) = vanilla_mapping(host, "key.use") {
                let _ = mapping.click(host);
            }
        }
        if out.swap_offhand {
            send_player_action(host, SWAP_WITH_OFFHAND, &self.send_failed);
        }
        if let Some(message) = out.send_chat {
            let _ = host.send_chat(&message);
        }
        if let Some(reason) = out.disconnect {
            let _ = host.disconnect(Some(Text::literal(reason)));
        }
        for line in out.lines {
            say(host, &line);
        }
        persist(host);
    }

    fn movement_input_update(
        &self,
        host: &dyn ClientHost,
        event: &mut MovementInputUpdateEvent<'_>,
    ) {
        if !host.on(engine::ID) || !engine::is_active() {
            // Toggled off: leave the player's own input alone.
            return;
        }
        let keys = engine::wanted_keys();
        event.input.key_presses.forward = keys.forward;
        event.input.key_presses.backward = keys.backward;
        event.input.key_presses.left = keys.left;
        event.input.key_presses.right = keys.right;
        event.input.key_presses.jump = keys.jump;
        event.input.key_presses.sneak = keys.sneak;
        // The move vector follows the keys, as vanilla derives it:
        // [left, forward], each -1, 0 or 1.
        event.input.move_vector = [
            (keys.left as i8 - keys.right as i8) as f32,
            (keys.forward as i8 - keys.backward as i8) as f32,
        ];
        // `sprint` is left untouched: the mod never sprints.
    }

    fn input_key(&self, host: &mut dyn ClientHost, event: &mut InputKeyEvent<'_>) {
        if !host.on(engine::ID) {
            return;
        }
        if event.action != KeyAction::Press {
            return;
        }
        let bound = toggle_key(host);
        if event.key != bound.as_str() {
            return;
        }
        load(host);
        let active = engine::toggle();
        say(
            host,
            &format!(
                "{}.",
                if active { "On" } else { "Off" }
            ),
        );
        persist(host);
    }

    fn render_gui_post(&self, host: &dyn ClientHost, event: &mut RenderGuiPostEvent<'_>) {
        if !host.on(engine::ID) || !engine::is_active() {
            return;
        }
        let Some(line) = engine::hud_line() else {
            return;
        };
        // Top-left corner. (The new event carries no corner
        // placement helper; the old `corners.place(TopLeft, ...)`
        // drew here too.)
        event.draw.text(&line, [2.0, 2.0], 0xFFFFFFFF, true);
    }

    fn register_client_commands(
        &self,
        _host: &mut dyn ClientHost,
        event: &mut RegisterClientCommandsEvent<'_>,
    ) {
        // Declare every usage to the chat tree, each with its
        // executor attached, so typing it colours and completes like
        // the game's own commands instead of showing red as unknown.
        // The usages come from the engine, so the tree cannot drift
        // from what the mod actually runs. Asked at connect, never per
        // frame; level 0 throughout, the only level a client command
        // may have.
        event.commands.extend(
            engine::COMMAND_USAGES
                .iter()
                .map(|u| Command::new(u).executes_client(execute_command)),
        );
    }

    fn setting_changed(&self, _host: &dyn Host, _event: &mut SettingChangedEvent<'_>) {
        // No-op: `load()` re-reads every setting on each tick, chat
        // line and command anyway, so a change is picked up at once.
    }

    fn client_player_logging_in(
        &self,
        host: &mut dyn ClientHost,
        _event: &mut ClientPlayerLoggingInEvent,
    ) {
        if let Ok(mut reported) = self.send_failed.lock() {
            *reported = false;
        }
        if !host.on(engine::ID) {
            return;
        }
        load(host);
        engine::reset();
    }

    fn client_player_logging_out(
        &self,
        host: &mut dyn ClientHost,
        _event: &mut ClientPlayerLoggingOutEvent,
    ) {
        // Record the server just left, so a later version with a
        // `client_connect` can offer to rejoin it. There is no such
        // call in the mod API yet, so 1.1.0 only records it. This
        // fires before disconnect teardown, while the session still
        // reads.
        if let Some(server) = host.client_session().client_server()
            && let Some(address) = server.address
        {
            write_file(host, LAST_SERVER_FILE, address);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn player_action_body_has_the_sequence() {
        // VarInt 6 (swap), BlockPos.ZERO (8 bytes), VarInt 0
        // (direction down), VarInt 0 (sequence). Leaving the
        // sequence out truncated the packet and the server never
        // swapped — this is the regression test for that.
        assert_eq!(
            player_action_body(SWAP_WITH_OFFHAND),
            vec![0x06, 0, 0, 0, 0, 0, 0, 0, 0, 0x00, 0x00]
        );
    }

    #[test]
    fn every_setting_has_a_cluster_category() {
        // The config page renders one heading per category; every
        // registered setting must land in one of the 8 clusters, and
        // no cluster may be empty, or the page is one long list again.
        const CLUSTERS: [&str; 8] = [
            "Actions", "Camera", "Timing", "Eating", "Items", "Chat", "Safety", "Display",
        ];
        let mut seen = [false; 8];
        for key in REGISTERED_SETTINGS {
            let category = setting_category(key);
            let i = CLUSTERS
                .iter()
                .position(|c| *c == category)
                .unwrap_or_else(|| panic!("setting {key} maps to unknown category {category}"));
            seen[i] = true;
        }
        assert!(seen.iter().all(|s| *s), "a cluster has no settings");
    }

    #[test]
    fn rebuild_command_line_has_leading_slash() {
        assert_eq!(
            rebuild_command_line(&["lmafk".to_string(), "status".to_string()], &[]),
            "/lmafk status"
        );
        assert_eq!(
            rebuild_command_line(&["letmeafk".to_string()], &[]),
            "/letmeafk"
        );
    }
}
