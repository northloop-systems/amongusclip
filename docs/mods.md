# Mods

A mod can change every part of the game, in two ways. It can use one or both:

| | `mod.so` | `NAME.ddbpatch` |
| --- | --- | --- |
| What it is | a library that is loaded into the running game | a [DroidBridge file patch](https://github.com/northloop-systems/droidbridge/blob/main/docs/patches.md) |
| What it changes | what the game does: it calls and hooks the game's C# methods and native functions, changes objects and sees keys | any file: Java code (`classes.dex`), native libraries (`.so`), assets, resources, the manifest |
| When | at any time, also while the game runs | when the game starts, on a copy; the downloaded game stays as it is |
| Fits | every version in which it finds what it needs | exactly the version it was made for |

**A mod can do everything that the game can, including reading your sign-in.
Only use mods from people you trust.** Use them where everyone knows about it,
such as with friends, and not to get an advantage in public lobbies. The game's
own notice that it is modified always shows.

## Using mods

Each mod is one file, such as `hello.clip`. Put it into `~/.local/share/amongusclip/mods`, and it is on. This also works while the game runs: a new mod
starts within a few seconds, a changed one is loaded again, and a removed one
stops. One that is off stays off when you replace its file with a newer one. Only one with a file patch needs a new start of the game, which then takes
about a minute longer once, to prepare the changed copy.

In the game's main menu, **Mods** next to Credits lists them all, with a switch for each. It
says why one cannot be used, or that it needs a new start of the game. Click one for all about it, with
its links and, if it has settings, **Config**. It also opens the folder with them. Every profile uses the same mods, so a switch counts for all of them.

**Zoom** comes with AmongUsClip. It is off until you turn it on. If you have a mod with the id `zoom`, that is used instead.

There are commands too, which take the mod's id:

| Command | |
| --- | --- |
| `amongusclip --mods` | list them, and say why one cannot be used |
| `amongusclip --mod-off hello` | turn one off, also while the game runs |
| `amongusclip --mod-on hello` | turn it on again |
| `amongusclip --no-mods` | play without any this time |

What mods say is in the terminal, and in `last.log` after the game.

## Writing one

A `.clip` file is a zip file with another name. In it are `mod.json`, a `mod.so` or any number of
`.ddbpatch` files or both, and the icon if there is one, not in a folder of their own:

```sh
zip hello.clip mod.json mod.so icon.png
```

While you write one, a folder in `mods` with the same files in it works too, without packing it each time.

### mod.json

It says what it is, much like the [`fabric.mod.json`](https://wiki.fabricmc.net/documentation:fabric_mod_json_spec)
of Fabric's mods for Minecraft. Only `id` and `version` are needed:

```json
{
    "id": "hello",
    "version": "1.0",
    "name": "Hello",
    "description": "Says hello in the main menu.",
    "authors": ["You", { "name": "A friend" }],
    "contact": {
        "homepage": "https://example.com",
        "sources": "https://github.com/you/hello",
        "issues": "https://github.com/you/hello/issues",
        "email": "you@example.com",
        "discord": "https://discord.gg/hello"
    },
    "license": "MIT",
    "icon": "icon.png",
    "environment": "client",
    "depends": {
        "amongus": ["2026.11.x", ">=2026.12.1"],
        "amongusclip": ">=0.5.13",
        "droidbridge": "~0.4.7",
        "another-mod": ">=2.1"
    },
    "breaks": { "goodbye": "<1.5" }
}
```

| Field | |
| --- | --- |
| `id` | what commands and other mods call it: a-z, 0-9, `-` and `_`, with a letter first and at most 64 |
| `version` | any text, but only numbers such as `1.2.3` can be compared |
| `name`, `description` | for people. The name should have only English letters, as it is in the log too |
| `authors` | names, or objects with a `name` |
| `contact` | `email`, `homepage`, `irc`, `issues`, `sources`, and anything else. The player can open addresses with `https://`, `http://`, `irc://` and `ircs://`, and the email; the rest is only shown. At most 8 show |
| `license` | such as `MIT`, or a list |
| `icon` | a PNG file in the mod, at most 1024 by 1024 dots and 512 KB. Square is best. Or several by their size, of which the largest is used: `{ "16": "small.png", "128": "large.png" }` |
| `environment` | who has to have it: `client` for only the player who wants it, `host` for the host of a lobby, or `everyone` in it. The player sees this. It changes nothing else |
| `api` | the version of the mod interface. It is 1, also if you leave this out |

A mistake in something that only people read does not stop the mod; the page for mods says what is wrong.

### Other mods and versions

Each of these is an object of ids with the versions that it is about. `amongus`, `amongusclip` and
`droidbridge` are for those, and everything else is a mod.

| Field | If it is not as it says |
| --- | --- |
| `depends` | the mod is not loaded. What it depends on is loaded first |
| `recommends` | the player sees that it works better with this |
| `suggests` | nothing. It is only for people who read the file |

| Field | If such a version is there |
| --- | --- |
| `breaks` | the mod is not loaded |
| `conflicts` | the player sees that there may be problems |

Mods that are off or cannot be used do not count as there. Versions are as in Fabric:

| Rule | Fits |
| --- | --- |
| `*` | every version |
| `1.2.3` or `=1.2.3` | only this one |
| `>=1.2.3`, `>1.2.3`, `<=1.2.3`, `<1.2.3` | this one or newer, newer, this one or older, older |
| `1.2.x` | every 1.2 |
| `~1.2.3` | 1.2.3 or newer, but older than 1.3 |
| `^1.2.3` | 1.2.3 or newer, but older than 2 |
| `>=1.2 <1.5` | both, with a space between them |
| `["1.2.3", ">=1.5"]` | one of the list is enough |

Before 0.5.15, mods were called plugins. Files with a `plugin.json` and `plugin.so` still work, and so do folders with a
`plugin.txt`, from before 0.5.13. AmongUsClip moves what is in the old folder `plugins` to `mods`.

### File patches

DroidBridge makes them. AmongUsClip has it in `~/.local/share/amongusclip/runtime/*/bin/droidbridge`,
and the official game in `~/.local/share/amongusclip/games/VERSIONCODE`:

```sh
droidbridge extract ~/.local/share/amongusclip/games/7794 work
# change, add or delete files in work, with any tool
droidbridge diff ~/.local/share/amongusclip/games/7794 work files.ddbpatch
```

It holds only the differences, so it can be shared without the game. A mod's
patches are applied in the order of their names, and mods in the order of
their ids, but after what they depend on. Two that change the same file only work together if the
second was made for that file as the first leaves it; otherwise the second mod is not used.

AmongUsClip starts the game's engine directly and does little through the game's
Java code, so a change to that has an effect only where it runs: DroidBridge stands in for most of Android's side.

### Libraries

`mod.so` is a library for ARM64 Android. [examples/hello](../examples/hello) is
a complete one in Rust, which needs no Android tools:

```sh
rustup target add aarch64-linux-android
rustc --edition=2021 --crate-type=cdylib --target=aarch64-linux-android -Copt-level=2 -Cpanic=abort -Clinker=rust-lld -Clinker-flavor=ld.lld -Cdefault-linker-libraries=no hello.rs -o mod.so
```

For C and C++ there is [clip_mod.h](../examples/clip_mod.h), with Android's NDK:
`aarch64-linux-android26-clang -shared -fPIC -O2 hello.c -o mod.so`.

### What the game calls

Only the first one is needed. All of them are called on the game's main thread, between frames.

| Function | When |
| --- | --- |
| `int clip_mod_start(const struct clip *)` | once. Return 0 to refuse; what was hooked is undone. The `clip` stays valid until the mod stops |
| `void clip_mod_frame(void)` | before each frame |
| `int clip_mod_key(int code, int meta, int typing)` | when a key goes down, with Android's key code and meta state. `typing` is 1 in a text box. Return 1 to hide the key from the game and from the mods after this one |
| `int clip_mod_config(int show)` | for the button **Config** on the page for mods. If `show` is 1, show your settings. Return 0 if there are none, 2 while they show, and otherwise 1. The page comes back after that |
| `void clip_mod_stop(void)` | when the mod is turned off or replaced. Undo what you changed in the game; hooks are removed for you |

Mods are started in the order of their ids, but after what they depend on. The code of
one that stopped stays in memory, so a new one starts with fresh variables.

### What a mod can call

Except for `log`, use these only in the functions above and in hooks that run on the main thread.
Names are those of the C# code. What is not found is null.

| Function | |
| --- | --- |
| `log(clip, text)` | say something |
| `find_class(assembly, namespace, name)` | a class, such as `find_class("Assembly-CSharp.dll", "", "PlayerControl")` |
| `method(class, name, arguments)` | a method with that many arguments, also of a parent class |
| `field(class, name)` | where a field is in an object, in bytes, or -1 |
| `call(method, object, arguments, &failed)` | call a method; `object` is null for a static one. Each argument is an object, or points to a number. A number that comes back is in an object: use `il2cpp_object_unbox`. `failed` is 1 if the method threw |
| `object(class)` | the first active Unity object of a class. This is slow, so not in each frame |
| `hook(clip, method, function, &original)` | run `function` instead of a method. Returns 1 if that worked, and otherwise says why not |
| `unhook(clip, method)` | undo that |
| `hook_code(clip, code, function, &original)`, `unhook_code(clip, code)` | the same for any native function, by its address, such as one from `symbol` |
| `symbol(library, name)` | a function of one of the game's libraries, such as the many of il2cpp in `libil2cpp.so`, or of Android's C library |

### Hooks

A hook gets what the method gets: the object unless the method is static, the arguments, and at the
end one more pointer, which you pass on. Call `original` to run the method itself, before, after or
not at all:

```c
static void (*original)(void *self, void *method);
static void start(void *self, void *method) {
    original(self, method);
    /* the menu shows its version now */
}
/* in clip_mod_start: */
clip->hook(clip, clip->method(klass, "Start", 0), start, (void **)&original);
```

- Several mods can hook the same method. The one that came last runs first, and its `original` is the one before.
- A mod can hook a method once. Up to 512 methods can be hooked.
- Methods that only return or do the same as others can share their code. A hook then sees all of them.
- The compiler puts some short methods into those that call them. A hook does not see those calls.
- A method that runs on another thread runs its hook there too.
- C# exceptions must not pass through a hook that has something to clean up.

## If the game crashes

A mod that crashes takes the game with it. AmongUsClip then says that there were mods; start it with
`--no-mods` to see whether it is one of them, and look into `last-crash.log`.
