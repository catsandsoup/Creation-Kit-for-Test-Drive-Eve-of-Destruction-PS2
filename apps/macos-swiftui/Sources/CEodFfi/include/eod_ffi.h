#ifndef EOD_FFI_H
#define EOD_FFI_H

#ifdef __cplusplus
extern "C" {
#endif

typedef struct StudioHandle StudioHandle;

StudioHandle *eod_studio_new(void);
void eod_studio_free(StudioHandle *handle);
char *eod_studio_dispatch_json(StudioHandle *handle, const char *cmd_json);
char *eod_studio_query_json(StudioHandle *handle, const char *query_json);
char *eod_studio_live_json(StudioHandle *handle, const char *req_json);
char *eod_studio_overlay_json(StudioHandle *handle, const char *req_json);
char *eod_studio_canvas_json(StudioHandle *handle, const char *op_json);
char *eod_studio_agent_json(StudioHandle *handle, const char *op_json);
void eod_string_free(char *ptr);

#ifdef __cplusplus
}
#endif

#endif
