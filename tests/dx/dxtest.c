/*
 * dxtest - DirectX test program for DBox (runs in Wine).
 *
 * Draws many rotating triangles, measures fps every second, writes a log, exits by itself after N seconds.
 *   dxtest.exe <d3d9|d3d11> [--mode window|fullscreen|borderless] [--seconds N]
 *              [--tris N] [--log Z:\tmp\dxtest.log] [--vsync]
 *
 * window     : normal 960x600 window.
 * fullscreen : exclusive fullscreen (D3D9 Windowed=FALSE, D3D11 SetFullscreenState).
 * borderless : WS_POPUP window covering the screen (like many modern games).
 *
 * Build (on Mac): see build.sh in the same directory.
 */
#define COBJMACROS
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <d3d9.h>
#include <d3d11.h>
#include <dxgi.h>
#include <d3dcompiler.h>
#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static FILE *g_log;
static int g_running = 1;

static void logf_(const char *fmt, ...)
{
    va_list ap;
    va_start(ap, fmt);
    if (g_log) { vfprintf(g_log, fmt, ap); fflush(g_log); }
    va_end(ap);
}

static LRESULT CALLBACK wndproc(HWND h, UINT m, WPARAM w, LPARAM l)
{
    if (m == WM_DESTROY || (m == WM_KEYDOWN && w == VK_ESCAPE)) { g_running = 0; PostQuitMessage(0); return 0; }
    return DefWindowProcA(h, m, w, l);
}

typedef struct { int mode; int seconds; int tris; int vsync; int w, h; } opts_t;
enum { M_WINDOW, M_FULLSCREEN, M_BORDERLESS };

static HWND make_window(const char *title, opts_t *o)
{
    WNDCLASSA wc = {0};
    wc.lpfnWndProc = wndproc;
    wc.hInstance = GetModuleHandleA(NULL);
    wc.hCursor = LoadCursor(NULL, IDC_ARROW);
    wc.lpszClassName = "dxtest";
    RegisterClassA(&wc);
    DWORD style = WS_OVERLAPPEDWINDOW;
    int x = CW_USEDEFAULT, y = CW_USEDEFAULT, w = o->w, h = o->h;
    if (o->mode != M_WINDOW) {
        style = WS_POPUP;
        x = 0; y = 0;
        w = o->w = GetSystemMetrics(SM_CXSCREEN);
        h = o->h = GetSystemMetrics(SM_CYSCREEN);
    } else {
        RECT r = {0, 0, w, h};
        AdjustWindowRect(&r, style, FALSE);
        w = r.right - r.left; h = r.bottom - r.top;
    }
    HWND hwnd = CreateWindowA("dxtest", title, style | WS_VISIBLE, x, y, w, h, NULL, NULL, wc.hInstance, NULL);
    return hwnd;
}

static int pump(void)
{
    MSG msg;
    while (PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE)) {
        if (msg.message == WM_QUIT) g_running = 0;
        TranslateMessage(&msg);
        DispatchMessageA(&msg);
    }
    return g_running;
}

/* Count fps; returns 0 when time is up. */
typedef struct { LARGE_INTEGER f, t0, last; long frames, total; double min_fps, max_fps; int sec; } fps_t;
static void fps_init(fps_t *p) { QueryPerformanceFrequency(&p->f); QueryPerformanceCounter(&p->t0); p->last = p->t0; p->frames = p->total = 0; p->min_fps = 1e9; p->max_fps = 0; p->sec = 0; }
static int fps_tick(fps_t *p, int seconds)
{
    LARGE_INTEGER now; QueryPerformanceCounter(&now);
    p->frames++; p->total++;
    double dt = (double)(now.QuadPart - p->last.QuadPart) / p->f.QuadPart;
    if (dt >= 1.0) {
        double fps = p->frames / dt;
        p->sec++;
        logf_("giay %d: %.1f fps\n", p->sec, fps);
        if (p->sec > 1) { /* skip the first second (initialization) */
            if (fps < p->min_fps) p->min_fps = fps;
            if (fps > p->max_fps) p->max_fps = fps;
        }
        p->frames = 0; p->last = now;
    }
    return (double)(now.QuadPart - p->t0.QuadPart) / p->f.QuadPart < seconds;
}
static void fps_done(fps_t *p)
{
    LARGE_INTEGER now; QueryPerformanceCounter(&now);
    double t = (double)(now.QuadPart - p->t0.QuadPart) / p->f.QuadPart;
    logf_("KET QUA: %ld khung / %.1f s = trung binh %.1f fps (min %.1f, max %.1f)\n",
          p->total, t, p->total / t, p->min_fps == 1e9 ? 0 : p->min_fps, p->max_fps);
}

static float angle_at(fps_t *p)
{
    LARGE_INTEGER now; QueryPerformanceCounter(&now);
    return (float)((double)(now.QuadPart - p->t0.QuadPart) / p->f.QuadPart);
}

/* ------------------------------- D3D9 ---------------------------------- */
typedef struct { float x, y, z, rhw; DWORD c; } v9_t;

static int run_d3d9(opts_t *o)
{
    HWND hwnd = make_window("DXTest D3D9", o);
    IDirect3D9 *d3d = Direct3DCreate9(D3D_SDK_VERSION);
    if (!d3d) { logf_("LOI: Direct3DCreate9 that bai\n"); return 1; }
    D3DADAPTER_IDENTIFIER9 id;
    if (SUCCEEDED(IDirect3D9_GetAdapterIdentifier(d3d, D3DADAPTER_DEFAULT, 0, &id)))
        logf_("GPU: %s | driver %s | vendor 0x%04lx device 0x%04lx\n", id.Description, id.Driver, id.VendorId, id.DeviceId);
    D3DDISPLAYMODE dm; IDirect3D9_GetAdapterDisplayMode(d3d, D3DADAPTER_DEFAULT, &dm);
    logf_("Man hinh: %ux%u @%uHz\n", dm.Width, dm.Height, dm.RefreshRate);

    D3DPRESENT_PARAMETERS pp = {0};
    pp.Windowed = o->mode != M_FULLSCREEN;
    pp.SwapEffect = D3DSWAPEFFECT_DISCARD;
    pp.hDeviceWindow = hwnd;
    pp.BackBufferFormat = pp.Windowed ? D3DFMT_UNKNOWN : D3DFMT_X8R8G8B8;
    pp.BackBufferWidth = o->mode == M_FULLSCREEN ? dm.Width : 0;
    pp.BackBufferHeight = o->mode == M_FULLSCREEN ? dm.Height : 0;
    pp.FullScreen_RefreshRateInHz = o->mode == M_FULLSCREEN ? dm.RefreshRate : 0;
    pp.PresentationInterval = o->vsync ? D3DPRESENT_INTERVAL_ONE : D3DPRESENT_INTERVAL_IMMEDIATE;
    IDirect3DDevice9 *dev = NULL;
    HRESULT hr = IDirect3D9_CreateDevice(d3d, D3DADAPTER_DEFAULT, D3DDEVTYPE_HAL, hwnd,
                                         D3DCREATE_HARDWARE_VERTEXPROCESSING, &pp, &dev);
    if (FAILED(hr)) { logf_("LOI: CreateDevice hr=0x%08lx\n", hr); return 1; }
    logf_("D3D9 device OK, che do %s\n", o->mode == M_FULLSCREEN ? "fullscreen" : o->mode == M_BORDERLESS ? "borderless" : "window");

    int n = o->tris;
    v9_t *v = malloc(sizeof(v9_t) * 3 * n);
    fps_t f; fps_init(&f);
    while (pump() && fps_tick(&f, o->seconds)) {
        RECT rc; GetClientRect(hwnd, &rc);
        float W = (float)(rc.right ? rc.right : o->w), H = (float)(rc.bottom ? rc.bottom : o->h);
        float a = angle_at(&f);
        for (int i = 0; i < n; i++) {
            float cx = W * (0.1f + 0.8f * (float)((i * 7919) % 1000) / 1000.0f);
            float cy = H * (0.1f + 0.8f * (float)((i * 104729) % 1000) / 1000.0f);
            float r = 12.0f + (i % 5) * 4.0f, b = a * (1.0f + (i % 7) * 0.3f);
            for (int k = 0; k < 3; k++) {
                float t = b + k * 2.0944f;
                v9_t *p = &v[i * 3 + k];
                p->x = cx + r * cosf(t); p->y = cy + r * sinf(t); p->z = 0.5f; p->rhw = 1.0f;
                p->c = 0xff000000 | (k == 0 ? 0xff3030 : k == 1 ? 0x30ff30 : 0x3060ff);
            }
        }
        IDirect3DDevice9_Clear(dev, 0, NULL, D3DCLEAR_TARGET, D3DCOLOR_XRGB(20, 30, 60), 1.0f, 0);
        IDirect3DDevice9_BeginScene(dev);
        IDirect3DDevice9_SetFVF(dev, D3DFVF_XYZRHW | D3DFVF_DIFFUSE);
        IDirect3DDevice9_DrawPrimitiveUP(dev, D3DPT_TRIANGLELIST, n, v, sizeof(v9_t));
        IDirect3DDevice9_EndScene(dev);
        hr = IDirect3DDevice9_Present(dev, NULL, NULL, NULL, NULL);
        if (hr == D3DERR_DEVICELOST) { logf_("canh bao: device lost\n"); Sleep(50); }
    }
    fps_done(&f);
    IDirect3DDevice9_Release(dev);
    IDirect3D9_Release(d3d);
    free(v);
    DestroyWindow(hwnd);
    return 0;
}

/* ------------------------------- D3D11 --------------------------------- */
static const char *HLSL =
    "cbuffer C : register(b0) { float t; float aspect; float2 pad; };\n"
    "struct VO { float4 p : SV_Position; float4 c : COLOR; };\n"
    "VO vs(uint vid : SV_VertexID, uint iid : SV_InstanceID) {\n"
    "  VO o; uint k = vid % 3;\n"
    "  float cx = -0.9 + 1.8 * frac(iid * 0.7919);\n"
    "  float cy = -0.9 + 1.8 * frac(iid * 0.104729);\n"
    "  float r = 0.02 + (iid % 5) * 0.006;\n"
    "  float a = t * (1.0 + (iid % 7) * 0.3) + k * 2.0944;\n"
    "  o.p = float4(cx + r * cos(a) / aspect, cy + r * sin(a), 0.5, 1);\n"
    "  o.c = k == 0 ? float4(1,0.2,0.2,1) : (k == 1 ? float4(0.2,1,0.2,1) : float4(0.2,0.4,1,1));\n"
    "  return o; }\n"
    "float4 ps(VO i) : SV_Target { return i.c; }\n";

static int run_d3d11(opts_t *o)
{
    HWND hwnd = make_window("DXTest D3D11", o);
    RECT rc; GetClientRect(hwnd, &rc);
    DXGI_SWAP_CHAIN_DESC sd = {0};
    sd.BufferCount = 2;
    sd.BufferDesc.Width = rc.right; sd.BufferDesc.Height = rc.bottom;
    sd.BufferDesc.Format = DXGI_FORMAT_R8G8B8A8_UNORM;
    sd.BufferUsage = DXGI_USAGE_RENDER_TARGET_OUTPUT;
    sd.OutputWindow = hwnd;
    sd.SampleDesc.Count = 1;
    sd.Windowed = TRUE;
    sd.SwapEffect = DXGI_SWAP_EFFECT_DISCARD;
    sd.Flags = DXGI_SWAP_CHAIN_FLAG_ALLOW_MODE_SWITCH;
    IDXGISwapChain *sc = NULL; ID3D11Device *dev = NULL; ID3D11DeviceContext *ctx = NULL;
    D3D_FEATURE_LEVEL fl;
    HRESULT hr = D3D11CreateDeviceAndSwapChain(NULL, D3D_DRIVER_TYPE_HARDWARE, NULL, 0, NULL, 0,
                                               D3D11_SDK_VERSION, &sd, &sc, &dev, &fl, &ctx);
    if (FAILED(hr)) { logf_("LOI: D3D11CreateDeviceAndSwapChain hr=0x%08lx\n", hr); return 1; }
    IDXGIDevice *xd; IDXGIAdapter *ad; DXGI_ADAPTER_DESC adesc;
    if (SUCCEEDED(ID3D11Device_QueryInterface(dev, &IID_IDXGIDevice, (void **)&xd)) &&
        SUCCEEDED(IDXGIDevice_GetAdapter(xd, &ad)) && SUCCEEDED(IDXGIAdapter_GetDesc(ad, &adesc))) {
        char name[128]; WideCharToMultiByte(CP_UTF8, 0, adesc.Description, -1, name, sizeof name, NULL, NULL);
        logf_("GPU: %s | vendor 0x%04x device 0x%04x | VRAM %u MB\n", name, adesc.VendorId, adesc.DeviceId,
              (unsigned)(adesc.DedicatedVideoMemory >> 20));
    }
    logf_("D3D11 device OK, feature level 0x%x, che do %s\n", fl,
          o->mode == M_FULLSCREEN ? "fullscreen" : o->mode == M_BORDERLESS ? "borderless" : "window");

    if (o->mode == M_FULLSCREEN) {
        hr = IDXGISwapChain_SetFullscreenState(sc, TRUE, NULL);
        logf_("SetFullscreenState(TRUE): hr=0x%08lx\n", hr);
        GetClientRect(hwnd, &rc);
        IDXGISwapChain_ResizeBuffers(sc, 0, 0, 0, DXGI_FORMAT_UNKNOWN, DXGI_SWAP_CHAIN_FLAG_ALLOW_MODE_SWITCH);
    }

    ID3DBlob *vsb = NULL, *psb = NULL, *err = NULL;
    hr = D3DCompile(HLSL, strlen(HLSL), "dxtest", NULL, NULL, "vs", "vs_4_0", 0, 0, &vsb, &err);
    if (FAILED(hr)) { logf_("LOI: compile VS: %s\n", err ? (char *)ID3D10Blob_GetBufferPointer(err) : "?"); return 1; }
    hr = D3DCompile(HLSL, strlen(HLSL), "dxtest", NULL, NULL, "ps", "ps_4_0", 0, 0, &psb, &err);
    if (FAILED(hr)) { logf_("LOI: compile PS\n"); return 1; }
    ID3D11VertexShader *vs; ID3D11PixelShader *ps;
    ID3D11Device_CreateVertexShader(dev, ID3D10Blob_GetBufferPointer(vsb), ID3D10Blob_GetBufferSize(vsb), NULL, &vs);
    ID3D11Device_CreatePixelShader(dev, ID3D10Blob_GetBufferPointer(psb), ID3D10Blob_GetBufferSize(psb), NULL, &ps);

    D3D11_BUFFER_DESC bd = {0};
    bd.ByteWidth = 16; bd.Usage = D3D11_USAGE_DYNAMIC; bd.BindFlags = D3D11_BIND_CONSTANT_BUFFER; bd.CPUAccessFlags = D3D11_CPU_ACCESS_WRITE;
    ID3D11Buffer *cb; ID3D11Device_CreateBuffer(dev, &bd, NULL, &cb);

    ID3D11Texture2D *bb; ID3D11RenderTargetView *rtv = NULL;
    IDXGISwapChain_GetBuffer(sc, 0, &IID_ID3D11Texture2D, (void **)&bb);
    ID3D11Device_CreateRenderTargetView(dev, (ID3D11Resource *)bb, NULL, &rtv);
    ID3D11Texture2D_Release(bb);
    D3D11_TEXTURE2D_DESC td; {
        ID3D11Texture2D *b2; IDXGISwapChain_GetBuffer(sc, 0, &IID_ID3D11Texture2D, (void **)&b2);
        ID3D11Texture2D_GetDesc(b2, &td); ID3D11Texture2D_Release(b2);
    }
    logf_("Back buffer: %ux%u\n", td.Width, td.Height);

    fps_t f; fps_init(&f);
    float clear[4] = {0.08f, 0.12f, 0.24f, 1};
    while (pump() && fps_tick(&f, o->seconds)) {
        D3D11_MAPPED_SUBRESOURCE m;
        if (SUCCEEDED(ID3D11DeviceContext_Map(ctx, (ID3D11Resource *)cb, 0, D3D11_MAP_WRITE_DISCARD, 0, &m))) {
            float *c = m.pData; c[0] = angle_at(&f); c[1] = (float)td.Width / td.Height; c[2] = c[3] = 0;
            ID3D11DeviceContext_Unmap(ctx, (ID3D11Resource *)cb, 0);
        }
        D3D11_VIEWPORT vp = {0, 0, (float)td.Width, (float)td.Height, 0, 1};
        ID3D11DeviceContext_RSSetViewports(ctx, 1, &vp);
        ID3D11DeviceContext_OMSetRenderTargets(ctx, 1, &rtv, NULL);
        ID3D11DeviceContext_ClearRenderTargetView(ctx, rtv, clear);
        ID3D11DeviceContext_IASetPrimitiveTopology(ctx, D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
        ID3D11DeviceContext_VSSetShader(ctx, vs, NULL, 0);
        ID3D11DeviceContext_VSSetConstantBuffers(ctx, 0, 1, &cb);
        ID3D11DeviceContext_PSSetShader(ctx, ps, NULL, 0);
        ID3D11DeviceContext_DrawInstanced(ctx, 3, o->tris, 0, 0);
        IDXGISwapChain_Present(sc, o->vsync ? 1 : 0, 0);
    }
    fps_done(&f);
    if (o->mode == M_FULLSCREEN) IDXGISwapChain_SetFullscreenState(sc, FALSE, NULL);
    DestroyWindow(hwnd);
    return 0;
}

int main(int argc, char **argv)
{
    opts_t o = {M_WINDOW, 10, 20000, 0, 960, 600};
    const char *api = argc > 1 ? argv[1] : "d3d9";
    const char *logpath = "dxtest.log";
    for (int i = 2; i < argc; i++) {
        if (!strcmp(argv[i], "--mode") && i + 1 < argc) {
            i++;
            o.mode = !strcmp(argv[i], "fullscreen") ? M_FULLSCREEN : !strcmp(argv[i], "borderless") ? M_BORDERLESS : M_WINDOW;
        } else if (!strcmp(argv[i], "--seconds") && i + 1 < argc) o.seconds = atoi(argv[++i]);
        else if (!strcmp(argv[i], "--tris") && i + 1 < argc) o.tris = atoi(argv[++i]);
        else if (!strcmp(argv[i], "--log") && i + 1 < argc) logpath = argv[++i];
        else if (!strcmp(argv[i], "--vsync")) o.vsync = 1;
    }
    g_log = fopen(logpath, "w");
    logf_("dxtest %s, %d tam giac, %d giay, vsync %s\n", api, o.tris, o.seconds, o.vsync ? "bat" : "tat");
    int r = !strcmp(api, "d3d11") ? run_d3d11(&o) : run_d3d9(&o);
    logf_("THOAT ma %d\n", r);
    if (g_log) fclose(g_log);
    return r;
}
