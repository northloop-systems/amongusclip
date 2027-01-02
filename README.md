# AmongUsClip

Among Us on Linux, in one program. It downloads DroidBridge and the official
Android version of the game, checks that Innersloth signed it, prepares it and
runs it. The game is not part of this program. AmongUsClip is not made or endorsed by Innersloth.

## Install (Arch, Ubuntu 24.04 or newer)

Download `install.sh` and run `sh install.sh`. **Among Us** then appears in the applications menu.

- Copy a lobby code by clicking it, and use Ctrl+C, Ctrl+X and Ctrl+V in text boxes. They take the whole text, since the game cannot select a part.
- The game fills the window at any size and shape. A wide window shows more of the map to the sides.
- Ctrl and `-`, `+` or `0` in a lobby or match change the size of the interface; it is remembered.
- The plugin **Zoom** comes with it, and is off until you turn it on in the main menu's **Plugins**. Then Ctrl, Shift and `-`, `+` or `0` show more of the map.
- With Shift too, they change how much of the map shows. What is dark stays dark.
- **Play with voice chat** in the menu entry's right-click menu, or `amongusclip --voice`, also starts [BetterCrewLink](#voice-chat).
- `amongusclip --profile NAME` or **Choose a profile** in that right-click menu plays with [another account](#more-than-one-account), also at the same time.
- `amongusclip --help` lists the options, such as `--practice` for an offline match.
- New versions of Among Us, DroidBridge and this program are installed when you start it.
- `sh install.sh --uninstall` removes everything except your saves and plugins.
- Without internet you can still play locally and practise.
- In the game: T opens the chat, Escape closes it, WASD also works in vents.

## More than one account

Right-click the menu entry and pick **Choose a profile**. There you can make another one, and tick
"Always use this one" to start it without being asked. In a terminal:

    amongusclip --profiles                  # the same window
    amongusclip --profile second            # asks for a Google account the first time
    amongusclip --profile second --install  # adds "Among Us (second)" to the menu

With several profiles, starting the game asks which one to use, unless one is always used. The first one is called `main`.
Each profile has its own Google account, save and settings in the game, and can run next to the others.
They share the downloaded game, DroidBridge and the plugins, so another profile needs hardly any space.
Updates wait until only one is running, and only one at a time can have voice chat.
`--login`, `--logout` and `--uninstall` with `--profile` are about that profile; `--uninstall` then only removes its menu entry.

## Plugins

A plugin is one file, such as `hello.clip`. Put it into `~/.local/share/amongusclip/plugins`, and it is loaded into the game, even while that runs.
Plugins can hook the game's methods, and change any of its files: Java code, native code, assets and the rest.
**Plugins** in the main menu, next to Credits, says all about them and turns them on and off; `amongusclip --help` lists commands for that. A plugin can do everything that the game can, so only use those from people you trust.
[docs/plugins.md](docs/plugins.md) says how to use and write them, and [examples/hello](examples/hello) is one.

## Voice chat

`--voice` downloads [BetterCrewLink](https://github.com/OhMyGuus/BetterCrewLink) 3.2.2 once (138 MB, 340 MB unpacked)
from its own releases, and starts and closes it with the game. It is a separate program under the GPL-3.0, used
unchanged, with its own settings and voice server. You talk with everyone in the lobby who uses it, on a PC or a phone.

BetterCrewLink reads the match from the memory of the PC game. Here a small helper process with the same name holds
a copy of what it looks for: players, positions, roles, doors and so on. It sends the voice server what it would send on a PC.
If a game update changes something that voice chat needs, a message says so when the game starts.

## How it works

[DroidBridge](https://github.com/northloop-systems/droidbridge) runs Android apps and knows nothing about Among Us. Everything for the game is here:

| Place | Contents |
| --- | --- |
| `patch` | changes to the running game: keyboard controls, chat keys, interface size, the mod stamp, practice and offline start, what voice chat needs to know, loading plugins with their hooks, and their page in the main menu |
| `patches` | changes to the game's files, if there are any |
| `plugins` | the plugins that come with it, which are off at first |
| `src/bridge.rs` | how DroidBridge is started for the game: its signer, servers and patch |
| `src/voice.rs` | the helper process for BetterCrewLink, and its download |
| `src/plugins.rs` | which plugins the game gets, what they need, their file patches, and its copies of them |
| `src/profile.rs` | profiles, and who may change the files they share |
| `src/google.rs` | the optional, unofficial Google sign-in |
| `src/game.rs`, `src/runtime.rs`, `src/update.rs` | downloads and updates of the game, DroidBridge and this program |

The downloaded game is never changed; file patches go into a copy. If an update does not start, the version before it is used.
Your saves are in `~/.local/share/amongusclip`; `last.log` there says what happened in the last game, and `last-crash.log` in the last one that crashed.
Those of other profiles are in `profiles` there.
Look through a log before you share it: it can contain things about your account.

## Build

    rustup target add aarch64-linux-android
    cargo build --release
    cargo test

The tests are in `tests` and in a `tests.rs` next to each part. They use neither the network nor your own files.

`release.sh` publishes the version in `Cargo.toml`. It needs the release key in
`~/.config/amongusclip/release.pem`. Installed copies accept updates signed with
that key only, so keep a backup of it.

## License

[MIT](LICENSE). The program contains [other people's libraries](THIRD_PARTY.md) under
their own licenses; after changing them, run `UPDATE_LICENSES=1 cargo test licenses`.
None of this covers Among Us, which belongs to Innersloth.

This mod is not affiliated with Among Us or Innersloth LLC, and the content contained therein is not endorsed or otherwise
sponsored by Innersloth LLC. Portions of the materials contained herein are property of Innersloth LLC. © Innersloth LLC.
