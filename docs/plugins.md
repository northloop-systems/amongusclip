# Plugins

A plugin can change every part of the game, in two ways. It can use one or both:

| | `plugin.so` | `NAME.ddbpatch` |
| --- | --- | --- |
| What it is | a library that is loaded into the running game | a [DroidBridge file patch](https://github.com/northloop-systems/droidbridge/blob/main/docs/patches.md) |
| What it changes | what the game does: it calls and hooks the game's C# methods and native functions, changes objects and sees keys | any file: Java code (`classes.dex`), native libraries (`.so`), assets, resources, the manifest |
| When | at any time, also while the game runs | when the game starts, on a copy; the downloaded game stays as it is |
| Fits | every version in which it finds what it needs | exactly the version it was made for |

**A plugin can do everything that the game can, including reading your sign-in.
Only use plugins from people you trust.** Use them where everyone knows about it,
such as with friends, and not to get an advantage in public lobbies. The game's
own notice that it is modified always shows.

## Using plugins

Each plugin is a folder in `~/.local/share/amongusclip/plugins`:

```
plugins/hello/plugin.txt
plugins/hello/plugin.so
plugins/hello/files.ddbpatch
```

Put it there, and it is on. This also works while the game runs: a new plugin
starts within a few seconds, a changed one is loaded again, and a removed one
stops. Only one with a file patch needs a new start of the game, which then takes
about a minute longer once, to prepare the changed copy.

| Command | |
| --- | --- |
| `amongusclip --plugins` | list them, and say why one cannot be used |
| `amongusclip --plugin-off hello` | turn one off, also while the game runs |
| `amongusclip --plugin-on hello` | turn it on again |
| `amongusclip --no-plugins` | play without any this time |

What plugins say is in the terminal, and in `last.log` after the game.

## Writing one

`plugin.txt` says what it is. Only `api` is needed:

```
name=Hello
version=1.0
author=You
api=1
game=2026.12.1
```

`game` lists the versions of Among Us that it works with, with commas between
them. Without it, the plugin is loaded into every version.

Next to it is a `plugin.so`, or any number of `.ddbpatch` files, or both.

### File patches

DroidBridge makes them. AmongUsClip has it in `~/.local/share/amongusclip/runtime/*/bin/droidbridge`,
and the official game in `~/.local/share/amongusclip/games/VERSIONCODE`:

```sh
droidbridge extract ~/.local/share/amongusclip/games/7794 work
# change, add or delete files in work, with any tool
droidbridge diff ~/.local/share/amongusclip/games/7794 work files.ddbpatch
```

It holds only the differences, so it can be shared without the game. A plugin's
patches are applied in the order of their names, and plugins in the order of
their folders' names. Two that change the same file only work together if the
second was made for that file as the first leaves it; otherwise the second plugin is not used.

AmongUsClip starts the game's engine directly and does little through the game's
Java code, so a change to that has an effect only where it runs: DroidBridge stands in for most of Android's side.

### Libraries

`plugin.so` is a library for ARM64 Android. [examples/hello](../examples/hello) is
a complete one in Rust, which needs no Android tools:

```sh
rustup target add aarch64-linux-android
rustc --edition=2021 --crate-type=cdylib --target=aarch64-linux-android -Copt-level=2 -Cpanic=abort -Clinker=rust-lld -Clinker-flavor=ld.lld -Cdefault-linker-libraries=no plugin.rs -o plugin.so
```

For C and C++ there is [clip_plugin.h](../examples/clip_plugin.h), with Android's NDK:
`aarch64-linux-android26-clang -shared -fPIC -O2 plugin.c -o plugin.so`.

### What the game calls

Only the first one is needed. All of them are called on the game's main thread, between frames.

| Function | When |
| --- | --- |
| `int clip_plugin_start(const struct clip *)` | once. Return 0 to refuse; what was hooked is undone. The `clip` stays valid until the plugin stops |
| `void clip_plugin_frame(void)` | before each frame |
| `int clip_plugin_key(int code, int meta, int typing)` | when a key goes down, with Android's key code and meta state. `typing` is 1 in a text box. Return 1 to hide the key from the game and from the plugins after this one |
| `void clip_plugin_stop(void)` | when the plugin is turned off or replaced. Undo what you changed in the game; hooks are removed for you |

Plugins are started and called in the order of their folders' names. The code of
one that stopped stays in memory, so a new one starts with fresh variables.

### What a plugin can call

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
/* in clip_plugin_start: */
clip->hook(clip, clip->method(klass, "Start", 0), start, (void **)&original);
```

- Several plugins can hook the same method. The one that came last runs first, and its `original` is the one before.
- A plugin can hook a method once. Up to 512 methods can be hooked.
- Methods that only return or do the same as others can share their code. A hook then sees all of them.
- The compiler puts some short methods into those that call them. A hook does not see those calls.
- A method that runs on another thread runs its hook there too.
- C# exceptions must not pass through a hook that has something to clean up.

## If the game crashes

A plugin that crashes takes the game with it. AmongUsClip then says that there were plugins; start it with
`--no-plugins` to see whether it is one of them, and look into `last-crash.log`.
