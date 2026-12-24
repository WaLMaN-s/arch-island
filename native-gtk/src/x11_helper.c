#include <stdio.h>
#include <stdlib.h>
#include <unistd.h>
#include <stdint.h>
#include <strings.h>
#include <xcb/xcb.h>
#include <xcb/xcb_ewmh.h>
#include <xcb/xcb_icccm.h>
#include <xcb/dpms.h>

static int g_saved_awake_valid = 0;
static int16_t g_saved_ss_timeout = 600;
static int16_t g_saved_ss_interval = 600;
static uint8_t g_saved_ss_blanking = XCB_BLANKING_PREFERRED;
static uint8_t g_saved_ss_exposures = XCB_EXPOSURES_ALLOWED;
static uint8_t g_saved_dpms_state = 1;
static uint16_t g_saved_dpms_standby = 600;
static uint16_t g_saved_dpms_suspend = 600;
static uint16_t g_saved_dpms_off = 600;

static void apply_awake_state(xcb_connection_t *conn) {
    // Re-assert ALL X11 keep-awake knobs so no resume/app can re-arm blanking or DPMS.
    xcb_set_screen_saver(conn, 0, 0, XCB_BLANKING_NOT_PREFERRED, XCB_EXPOSURES_ALLOWED);
    xcb_dpms_set_timeouts(conn, 0, 0, 0);
    xcb_dpms_disable(conn);
    xcb_dpms_force_level(conn, XCB_DPMS_DPMS_MODE_ON);
    xcb_force_screen_saver(conn, XCB_SCREEN_SAVER_RESET);
}

void arch_island_set_skip_taskbar(uint32_t target_pid) {
    if (target_pid == 0) {
        target_pid = (uint32_t)getpid();
    }

    const char *dpy = getenv("DISPLAY");
    if (!dpy || dpy[0] == '\0') {
        dpy = ":0";
    }

    xcb_connection_t *conn = xcb_connect(dpy, NULL);
    if (!conn || xcb_connection_has_error(conn)) return;

    xcb_ewmh_connection_t ewmh;
    xcb_intern_atom_cookie_t *cookie = xcb_ewmh_init_atoms(conn, &ewmh);
    if (!xcb_ewmh_init_atoms_replies(&ewmh, cookie, NULL)) {
        xcb_disconnect(conn);
        return;
    }

    xcb_get_property_cookie_t cl_cookie = xcb_ewmh_get_client_list(&ewmh, 0);
    xcb_ewmh_get_windows_reply_t clients;
    if (xcb_ewmh_get_client_list_reply(&ewmh, cl_cookie, &clients, NULL)) {
        for (unsigned int i = 0; i < clients.windows_len; i++) {
            xcb_window_t win = clients.windows[i];
            uint32_t pid = 0;
            xcb_get_property_cookie_t pid_cookie = xcb_ewmh_get_wm_pid(&ewmh, win);
            int match = 0;
            if (xcb_ewmh_get_wm_pid_reply(&ewmh, pid_cookie, &pid, NULL)) {
                if (pid == target_pid) {
                    match = 1;
                }
            }

            if (!match) {
                xcb_get_property_cookie_t cky = xcb_icccm_get_wm_class(conn, win);
                xcb_icccm_get_wm_class_reply_t wcr;
                if (xcb_icccm_get_wm_class_reply(conn, cky, &wcr, NULL)) {
                    if ((wcr.class_name && strcasecmp(wcr.class_name, "arch-island") == 0) ||
                        (wcr.instance_name && strcasecmp(wcr.instance_name, "arch-island") == 0)) {
                        match = 1;
                    }
                    xcb_icccm_get_wm_class_reply_wipe(&wcr);
                }
            }

            if (match) {
                xcb_atom_t states[] = {
                    ewmh._NET_WM_STATE_STICKY,
                    ewmh._NET_WM_STATE_SKIP_TASKBAR,
                    ewmh._NET_WM_STATE_SKIP_PAGER
                };
                xcb_ewmh_set_wm_state(&ewmh, win, 3, states);
            }
        }
        xcb_ewmh_get_windows_reply_wipe(&clients);
    }
    xcb_flush(conn);
    xcb_ewmh_connection_wipe(&ewmh);
    xcb_disconnect(conn);
}

void arch_island_set_keep_awake(int enable) {
    const char *dpy = getenv("DISPLAY");
    if (!dpy || dpy[0] == '\0') {
        dpy = ":0";
    }
    xcb_connection_t *conn = xcb_connect(dpy, NULL);
    if (!conn || xcb_connection_has_error(conn)) return;

    if (enable) {
        if (!g_saved_awake_valid) {
            xcb_get_screen_saver_cookie_t ss_ck = xcb_get_screen_saver(conn);
            xcb_get_screen_saver_reply_t *ss_rep = xcb_get_screen_saver_reply(conn, ss_ck, NULL);
            if (ss_rep) {
                g_saved_ss_timeout = (int16_t)ss_rep->timeout;
                g_saved_ss_interval = (int16_t)ss_rep->interval;
                g_saved_ss_blanking = ss_rep->prefer_blanking;
                g_saved_ss_exposures = ss_rep->allow_exposures;
                free(ss_rep);
            }
            xcb_dpms_info_cookie_t dp_ck = xcb_dpms_info(conn);
            xcb_dpms_info_reply_t *dp_rep = xcb_dpms_info_reply(conn, dp_ck, NULL);
            if (dp_rep) {
                g_saved_dpms_state = dp_rep->state;
                free(dp_rep);
            }
            xcb_dpms_get_timeouts_cookie_t dt_ck = xcb_dpms_get_timeouts(conn);
            xcb_dpms_get_timeouts_reply_t *dt_rep = xcb_dpms_get_timeouts_reply(conn, dt_ck, NULL);
            if (dt_rep) {
                g_saved_dpms_standby = dt_rep->standby_timeout;
                g_saved_dpms_suspend = dt_rep->suspend_timeout;
                g_saved_dpms_off = dt_rep->off_timeout;
                free(dt_rep);
            }
            g_saved_awake_valid = 1;
        }
        apply_awake_state(conn);
    } else if (g_saved_awake_valid) {
        xcb_set_screen_saver(
            conn,
            g_saved_ss_timeout,
            g_saved_ss_interval,
            g_saved_ss_blanking,
            g_saved_ss_exposures
        );
        xcb_dpms_set_timeouts(
            conn,
            g_saved_dpms_standby,
            g_saved_dpms_suspend,
            g_saved_dpms_off
        );
        if (g_saved_dpms_state) {
            xcb_dpms_enable(conn);
        }
        g_saved_awake_valid = 0;
    }

    xcb_flush(conn);
    xcb_disconnect(conn);
}

void arch_island_reset_screensaver(void) {
    const char *dpy = getenv("DISPLAY");
    if (!dpy || dpy[0] == '\0') {
        dpy = ":0";
    }
    xcb_connection_t *conn = xcb_connect(dpy, NULL);
    if (!conn || xcb_connection_has_error(conn)) return;
    apply_awake_state(conn);
    xcb_flush(conn);
    xcb_disconnect(conn);
}
