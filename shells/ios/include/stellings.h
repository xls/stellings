/*
 * Stellings iOS shell: C ABI of the Rust static library (shells/ios/src/lib.rs).
 * Hand-written. Keep it in step with lib.rs.
 *
 * Call every function on the main thread only.
 * Sizes, positions and insets are physical pixels (points times contentScaleFactor).
 */
#ifndef STELLINGS_H
#define STELLINGS_H

#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct StellingsGame StellingsGame;

/* Touch phases for stellings_touch. */
#define STELLINGS_TOUCH_BEGAN 0
#define STELLINGS_TOUCH_MOVED 1
#define STELLINGS_TOUCH_ENDED 2
#define STELLINGS_TOUCH_CANCELLED 3

/* Keys for stellings_key. Job n (0 to 15) is STELLINGS_KEY_JOB_0 + n. */
#define STELLINGS_KEY_PAUSE 0
#define STELLINGS_KEY_FAST_FORWARD 1
#define STELLINGS_KEY_RESTART 2
#define STELLINGS_KEY_NUKE 3
#define STELLINGS_KEY_NEXT_LEVEL 4
#define STELLINGS_KEY_PREV_LEVEL 5
#define STELLINGS_KEY_MENU 6
#define STELLINGS_KEY_JOB_0 0x10

/* Feedback codes: kind in bits 8 to 15, value in bits 0 to 7. */
#define STELLINGS_FEEDBACK_KIND_MASK 0xFF00u
#define STELLINGS_FEEDBACK_VALUE_MASK 0x00FFu
#define STELLINGS_FEEDBACK_HAPTIC 0x100u
#define STELLINGS_FEEDBACK_SOUND 0x200u
#define STELLINGS_FEEDBACK_MUSIC 0x300u

/* Haptic values. */
#define STELLINGS_HAPTIC_SELECTION 0
#define STELLINGS_HAPTIC_LIGHT 1
#define STELLINGS_HAPTIC_MEDIUM 2
#define STELLINGS_HAPTIC_HEAVY 3
#define STELLINGS_HAPTIC_SUCCESS 4
#define STELLINGS_HAPTIC_ERROR 5

/* Sound values (game::Cue in declaration order). */
#define STELLINGS_SOUND_SPAWN 0
#define STELLINGS_SOUND_SELECT 1
#define STELLINGS_SOUND_ASSIGN 2
#define STELLINGS_SOUND_DENIED 3
#define STELLINGS_SOUND_DIG 4
#define STELLINGS_SOUND_TUNNEL 5
#define STELLINGS_SOUND_PLANK 6
#define STELLINGS_SOUND_SPRING_PLACE 7
#define STELLINGS_SOUND_SPRING_LAUNCH 8
#define STELLINGS_SOUND_STOP 9
#define STELLINGS_SOUND_RELEASE 10
#define STELLINGS_SOUND_FREEZE 11
#define STELLINGS_SOUND_SPLAT 12
#define STELLINGS_SOUND_DROWN 13
#define STELLINGS_SOUND_SAVED 14
#define STELLINGS_SOUND_SHRUG 15
#define STELLINGS_SOUND_GLIDE_OPEN 16
#define STELLINGS_SOUND_CLIMB_OVER 17
#define STELLINGS_SOUND_CLICK 18
#define STELLINGS_SOUND_EXPLODE 19
#define STELLINGS_SOUND_COUNTDOWN 20
#define STELLINGS_SOUND_NUKE 21

/* Music values. Level loop n (0 to 3) is STELLINGS_MUSIC_LEVEL_0 + n. */
#define STELLINGS_MUSIC_TITLE 0
#define STELLINGS_MUSIC_WIN 1
#define STELLINGS_MUSIC_LOSE 2
#define STELLINGS_MUSIC_LEVEL_0 0x10

/*
 * Creates the game. metal_layer is a CAMetalLayer * (wgpu retains it).
 * width and height are the drawable size, scale is contentScaleFactor.
 * asset_dir is a UTF-8 path with fonts/, full/ and levels/ inside, or NULL.
 * Returns NULL on failure.
 */
StellingsGame *stellings_create(void *metal_layer, uint32_t width, uint32_t height, float scale, const char *asset_dir);

/* Destroys the game. NULL is ignored. */
void stellings_destroy(StellingsGame *game);

/* New drawable size. Zero and unchanged sizes are ignored. */
void stellings_resize(StellingsGame *game, uint32_t width, uint32_t height);

/* New contentScaleFactor. */
void stellings_set_scale(StellingsGame *game, float scale);

/* Safe area insets. */
void stellings_set_safe_area(StellingsGame *game, float left, float top, float right, float bottom);

/* Advances by dt seconds and draws one frame. No effect while paused. */
void stellings_frame(StellingsGame *game, double dt);

/* Copies up to capacity queued feedback codes into out. Returns the count. The rest stays queued. */
uint32_t stellings_poll_feedback(StellingsGame *game, uint32_t *out, uint32_t capacity);

/* Touch input. id is stable for one touch from began to ended or cancelled. */
void stellings_touch(StellingsGame *game, uint64_t id, int32_t phase, float x, float y);

/* Hardware keyboard command. */
void stellings_key(StellingsGame *game, int32_t key);

/* Folder for saved progress and settings (UTF-8 path, for example Application Support).
   Created on the first save. Call once after stellings_create. Without it, progress lives in memory. */
void stellings_set_data_dir(StellingsGame *game, const char *dir);

/* App lifecycle. Pause stops all frames and GPU work. After resume, pass a small dt to the next frame. */
void stellings_pause(StellingsGame *game);
void stellings_resume(StellingsGame *game);

#ifdef __cplusplus
}
#endif

#endif /* STELLINGS_H */
