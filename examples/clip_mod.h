/* The mod interface of AmongUsClip, version 1. docs/mods.md explains it. */
#ifndef CLIP_MOD_H
#define CLIP_MOD_H
#include <stdint.h>

struct clip {
    int32_t version;  /* 1 */
    int32_t number;
    const char *name;
    void (*log)(const struct clip *, const char *text);
    void *(*symbol)(const char *library, const char *name);
    void *(*find_class)(const char *assembly, const char *name_space, const char *name);
    void *(*method)(void *klass, const char *name, int32_t arguments);
    int64_t (*field)(void *klass, const char *name);
    void *(*call)(void *method, void *object, void *const *arguments, int32_t *failed);
    void *(*object)(void *klass);
    int32_t (*hook)(const struct clip *, void *method, void *function, void **original);
    int32_t (*unhook)(const struct clip *, void *method);
    int32_t (*hook_code)(const struct clip *, void *code, void *function, void **original);
    int32_t (*unhook_code)(const struct clip *, void *code);
};

/* Write these yourself. Only the first one is needed. */
__attribute__((visibility("default"))) int32_t clip_mod_start(const struct clip *);
__attribute__((visibility("default"))) void clip_mod_frame(void);
__attribute__((visibility("default"))) int32_t clip_mod_key(int32_t code, int32_t meta, int32_t typing);
__attribute__((visibility("default"))) int32_t clip_mod_config(int32_t show);
__attribute__((visibility("default"))) void clip_mod_stop(void);
#endif
