/*
 * crashtest - produce chosen failures to test DBox's log capture / failure detection.
 *   crashtest.exe ok        : open a window for 2 seconds, then exit with code 0
 *   crashtest.exe exit N    : open a window for 1 second, then exit with code N
 *   crashtest.exe segv      : open a window, then access address NULL (crash)
 *   crashtest.exe unimpl    : call a Windows function Wine lacks (Wine stops the program)
 *   crashtest.exe hang      : open a window, then hang the UI thread (no message processing)
 *   crashtest.exe nowindow  : run forever, never open a window
 * Build: tests/crash/build.sh
 */
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <stdlib.h>
#include <string.h>

static LRESULT CALLBACK wndproc(HWND h, UINT m, WPARAM w, LPARAM l)
{
    if (m == WM_DESTROY) { PostQuitMessage(0); return 0; }
    return DefWindowProcA(h, m, w, l);
}

static HWND show_window(const char *title)
{
    WNDCLASSA wc = {0};
    wc.lpfnWndProc = wndproc;
    wc.hInstance = GetModuleHandleA(NULL);
    wc.hCursor = LoadCursor(NULL, IDC_ARROW);
    wc.hbrBackground = (HBRUSH)(COLOR_WINDOW + 1);
    wc.lpszClassName = "crashtest";
    RegisterClassA(&wc);
    HWND h = CreateWindowA("crashtest", title, WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                           CW_USEDEFAULT, CW_USEDEFAULT, 480, 300, NULL, NULL, wc.hInstance, NULL);
    return h;
}

/* Process messages for ms milliseconds. */
static void pump_for(DWORD ms)
{
    DWORD end = GetTickCount() + ms;
    MSG msg;
    while (GetTickCount() < end) {
        while (PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE)) { TranslateMessage(&msg); DispatchMessageA(&msg); }
        Sleep(10);
    }
}

int main(int argc, char **argv)
{
    const char *mode = argc > 1 ? argv[1] : "ok";
    if (!strcmp(mode, "nowindow")) {
        for (;;) Sleep(1000);
    }
    show_window(mode);
    pump_for(1000);
    if (!strcmp(mode, "ok")) { pump_for(1000); return 0; }
    if (!strcmp(mode, "exit")) return argc > 2 ? atoi(argv[2]) : 3;
    if (!strcmp(mode, "segv")) { volatile int *p = NULL; *p = 42; return 0; }
    if (!strcmp(mode, "unimpl")) {
        /* BaseDumpAppcompatCache is only a "stub" in Wine's kernel32 (dlls/kernel32/
           kernel32.spec): calling it makes Wine report "unimplemented function" and stop the program,
           the same kind of failure seen when installing Firefox. */
        HMODULE m = GetModuleHandleA("kernel32.dll");
        FARPROC f = m ? GetProcAddress(m, "BaseDumpAppcompatCache") : NULL;
        if (!m) return 11;
        if (!f) return 12;
        ((void (WINAPI *)(void))f)();
        return 13;           /* callable: the function really exists */
    }
    if (!strcmp(mode, "hang")) { for (;;) Sleep(1000); }
    return 0;
}
