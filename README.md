# AmongUsClip

Among Us on Linux, in one program. It downloads DroidBridge and the official
Android version of the game, checks that Innersloth signed it, prepares it and
runs it. The game is not part of this program. AmongUsClip is not made or endorsed by Innersloth.

## Install (Arch, Ubuntu 24.04 or newer)

Download `install.sh` and run `sh install.sh`. **Among Us** then appears in the applications menu.

- The game fills the window at any size and shape. A wide window shows more of the map to the sides.
- Ctrl and `-`, `+` or `0` in a lobby or match change the size of the interface; it is remembered.
- With Shift too, they change how much of the map shows. Online that works only once you are dead,
  because it would be an advantage over other players.
- `amongusclip --help` lists the options, such as `--practice` for an offline match.
- New versions of Among Us, DroidBridge and this program are installed when you start it.
- `sh install.sh --uninstall` removes everything except your saves.
- Without internet you can still play locally and practise.
- In the game: T opens the chat, Escape closes it, WASD also works in vents.

## How it works

[DroidBridge](https://github.com/northloop-systems/droidbridge) runs Android apps and knows nothing about Among Us. Everything for the game is here:

| Place | Contents |
| --- | --- |
| `patch` | changes to the running game: keyboard controls, chat keys, interface size, map view, the mod stamp, practice and offline start |
| `patches` | changes to the game's files, if there are any |
| `src/bridge.rs` | how DroidBridge is started for the game: its signer, servers and patch |
| `src/google.rs` | the optional, unofficial Google sign-in |
| `src/game.rs`, `src/runtime.rs`, `src/update.rs` | downloads and updates of the game, DroidBridge and this program |

The downloaded game is never changed; file patches go into a copy. If an update does not start, the version before it is used.
Your saves are in `~/.local/share/amongusclip`; if the game stops, `last-crash.log` there says why.

## Build

    rustup target add aarch64-linux-android
    cargo build --release

`release.sh` publishes the version in `Cargo.toml`. It needs the release key in
`~/.config/amongusclip/release.pem`. Installed copies accept updates signed with
that key only, so keep a backup of it.

## License

[MIT](LICENSE). The program contains [other people's libraries](THIRD_PARTY.md) under
their own licenses; after changing them, run `UPDATE_LICENSES=1 cargo test licenses`.
None of this covers Among Us, which belongs to Innersloth.
