// El paso entre Swift y Rust (`rust/src/plat/nix/apple.rs`): lo que hace cada uno por el otro.
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

typedef struct {
    void (*ask)(int32_t what, int32_t n, const uint8_t *text, size_t len);
    void (*show)(const uint32_t *px, int32_t w, int32_t h, int32_t x, int32_t y, int32_t wide, int32_t high);
    int32_t (*main)(void);
    int32_t (*open)(const uint8_t *ip, size_t len, int32_t port, const uint8_t *host, size_t host_len, int32_t ms);
    int32_t (*read)(int32_t line, uint8_t *to, size_t room, int32_t ms);
    int32_t (*write)(int32_t line, const uint8_t *from, size_t len);
    void (*cut)(int32_t line);
} Calls;

void plume_nido(int n, const char *const *args, Calls c);
void plume_empieza(const char *dir, const char *tongue, const char *open, bool is_private, bool touch, Calls c);
void plume_avisa(int32_t what, int32_t a, int32_t b, int32_t c, float d, const uint8_t *text, size_t len);
size_t plume_dice(const char *s, uint8_t *to, size_t room);
