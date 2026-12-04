/*
 * crashtest - tạo lỗi theo ý muốn để kiểm thử việc bắt log/phát hiện lỗi của DBox.
 *   crashtest.exe ok        : mở cửa sổ 2 giây rồi thoát mã 0
 *   crashtest.exe exit N    : mở cửa sổ 1 giây rồi thoát mã N
 *   crashtest.exe segv      : mở cửa sổ rồi truy cập địa chỉ NULL (crash)
 *   crashtest.exe unimpl    : gọi một hàm Windows mà Wine chưa có (Wine dừng chương trình)
 *   crashtest.exe hang      : mở cửa sổ rồi treo luồng giao diện (không xử lý thông điệp)
 *   crashtest.exe nowindow  : chạy mãi, không bao giờ mở cửa sổ
 * Biên dịch: tests/crash/build.sh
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

/* Xử lý thông điệp trong ms mili giây. */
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
        /* BaseDumpAppcompatCache chỉ là "stub" trong kernel32 của Wine (dlls/kernel32/
           kernel32.spec): gọi vào là Wine báo "unimplemented function" và dừng chương trình,
           cùng loại lỗi đã gặp khi cài Firefox. */
        HMODULE m = GetModuleHandleA("kernel32.dll");
        FARPROC f = m ? GetProcAddress(m, "BaseDumpAppcompatCache") : NULL;
        if (!m) return 11;
        if (!f) return 12;
        ((void (WINAPI *)(void))f)();
        return 13;           /* gọi được: hàm đã có thật */
    }
    if (!strcmp(mode, "hang")) { for (;;) Sleep(1000); }
    return 0;
}
