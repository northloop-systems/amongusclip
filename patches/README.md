# File patches

Changes to the game's files, made with `droidbridge diff` as described in
[DroidBridge's guide](https://github.com/northloop-systems/droidbridge/blob/main/docs/patches.md).
They hold only what is different, so nothing of the game is in them.

Put them here as `VERSIONCODE-NAME.ddbpatch`, such as `7794-bots.ddbpatch`, and
build. They are applied in the order of their names. Each fits one version of the
game; other versions are played without it. Keep changes to the running game,
such as keys, in `../patch`, which works with more than one version.
