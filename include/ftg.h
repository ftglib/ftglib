#ifndef FTG_H
#define FTG_H

#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef void (*pc_progress_callback)(void *context, const char *event_json);

uint32_t pc_api_version(void);
uint32_t pc_transfer_version(void);

/* Blocking operation: call from a worker thread. Input is borrowed until return.
 * Callback JSON is borrowed only for the callback duration and must not be freed.
 * Calls use independent state. A callback must not throw or unwind across this ABI.
 * Results are library-owned UTF-8 JSON and must be released exactly once with pc_free.
 * Input must be valid NUL-terminated UTF-8; null input returns an error response.
 */
char *pc_call(const char *request_json, pc_progress_callback progress, void *context);
void pc_free(char *result_json);

#ifdef __cplusplus
}
#endif

#endif
