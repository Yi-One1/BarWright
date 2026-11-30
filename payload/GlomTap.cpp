//
// 栏匠 BarWright — 「隐藏任务栏标签」独立载荷（GlomTap）。
//
// ============================================================================
// 【已停用，勿再构建】2026-12-01
//
// 本文件不再编进任何二进制，「隐藏标签」已并入 payload/ShadeBarTap.cpp。
//
// 原因：同一 explorer 只允许一个实时视觉树消费者，后连接者独占增量 Add 事件流。
// GlomTap 与着色载荷各订阅一次时，先连的那个只剩连接瞬间的快照——真机日志是
// `hide labels ok=0 fail=0 known=0`，开关打开完全没有反应。这不是"重新连接
// 一下就好"的问题：谁抢到连接，另一个就废掉，只能合成一个载荷。
//
// 保留原因：这里的属性写入顺序、RunAsync 回 UI 线程、句柄失效处理是踩出来的，
// 合并后的实现（ShadeBarTap.cpp 的 ApplyLabels / SetEnumProp）与之一致，
// 读代码对不上时可以来这里对照。
// ============================================================================
//
// 职责：在 explorer 进程内通过 XAML 诊断接口，把任务栏按钮里的
//       LabelControl.Visibility 写成 Collapsed；开关关闭时写回 Visible。
//
// 与随影着色载荷完全独立：不同的 DLL、不同的连接、不同的失败域。
// 不 hook、不打补丁、不读 PDB —— 只写一个枚举型视觉属性。
//
// 铁律（全部来自随影载荷的真机验证，违反必崩）：
//   1. 只用 IXamlDiagnostics / IVisualTreeService3 官方接口
//   2. AdviseVisualTreeChange 必须在 XAML UI 线程调用，否则 E_UNEXPECTED
//   3. 属性读写必须经 ICoreDispatcher::RunAsync 回 UI 线程，否则 RPC_E_WRONG_THREAD
//   4. 回调用对象必须实现 IAgileObject，否则 RunAsync = E_INVALIDARG
//   5. 属性索引只能从 GetPropertyValuesChain 的 PropertyChainValue.Index 取
//   6. 元素句柄只当次有效；删除事件到达后必须丢弃对应句柄
//   7. 订阅失败立即停止一切树操作
//
// 控制通道：%LOCALAPPDATA%\BarWright\labels.state，内容 "hide" / "show"。
// 状态未知或文件不存在时按 "show"（显示标签）处理，保证异常时回到原生外观。
//
// 防重复注入：DllMain 里创建命名互斥体 Local\BarWright.GlomTap.Loaded，
// 宿主（Rust）注入前先探测它。

#define WIN32_LEAN_AND_MEAN
#define GLOM_PAYLOAD_BUILD __DATE__ " " __TIME__
#include <windows.h>
#include <xamlom.h>
#include <windows.foundation.h>
#include <windows.ui.core.h>
#include <stdio.h>
#include <string.h>
#include <new>
#include <vector>
#include <map>
#include <string>

#pragma comment(lib, "ole32.lib")
#pragma comment(lib, "oleaut32.lib")

#define GLOM_DATA_DIR   L"\\BarWright"
#define GLOM_LOG_NAME   L"glom-payload.log"
#define GLOM_STATE_NAME L"labels.state"
#define GLOM_MUTEX_NAME L"Local\\BarWright.GlomTap.Loaded.v1"

// ---------------------------------------------------------------- 日志

static wchar_t g_logPath[MAX_PATH] = L"";
static wchar_t g_localDir[MAX_PATH] = L"";
static CRITICAL_SECTION g_logCs;
static INIT_ONCE g_logOnce = INIT_ONCE_STATIC_INIT;
static LONG g_logBytes = 0;

static BOOL CALLBACK LogInit_(PINIT_ONCE, PVOID, PVOID*) {
    InitializeCriticalSection(&g_logCs);
    return TRUE;
}

static void LogW(const wchar_t* fmt, ...) {
    InitOnceExecuteOnce(&g_logOnce, LogInit_, nullptr, nullptr);
    if (!g_logPath[0]) return;

    wchar_t buf[2048];
    va_list ap;
    va_start(ap, fmt);
    _vsnwprintf_s(buf, _countof(buf), _TRUNCATE, fmt, ap);
    va_end(ap);

    wchar_t stamped[2160];
    SYSTEMTIME st{};
    GetLocalTime(&st);
    _snwprintf_s(stamped, _countof(stamped), _TRUNCATE,
                 L"[%02u:%02u:%02u.%03u] %s",
                 st.wHour, st.wMinute, st.wSecond, st.wMilliseconds, buf);

    char utf8[7168];
    int n = WideCharToMultiByte(CP_UTF8, 0, stamped, -1, utf8, sizeof(utf8) - 2, nullptr, nullptr);
    if (n <= 0) return;
    utf8[n - 1] = '\n';

    EnterCriticalSection(&g_logCs);
    if (g_logBytes > 262144) {
        FILE* t = _wfopen(g_logPath, L"wb");
        if (t) fclose(t);
        g_logBytes = 0;
    }
    FILE* f = _wfopen(g_logPath, L"ab");
    if (f) {
        fwrite(utf8, 1, (size_t)n, f);
        fclose(f);
        g_logBytes += n;
    }
    LeaveCriticalSection(&g_logCs);
}

// ---------------------------------------------------------------- 全局状态

static HMODULE g_self = nullptr;
static IXamlDiagnostics*    g_diag = nullptr;
static IVisualTreeService3* g_vts3 = nullptr;
static IVisualTreeService2* g_vts2 = nullptr;

static HANDLE g_advisedEvent = nullptr;
static HANDLE g_uiDoneEvent = nullptr;
static volatile LONG g_advised = 0;
static volatile LONG g_dirty = 1;
// 新连接首个 Add 到来时清空旧标签句柄（全量快照重建）。
static volatile LONG g_clearOnAdd = 0;

static CRITICAL_SECTION g_treeCs;
static INIT_ONCE g_treeOnce = INIT_ONCE_STATIC_INIT;

static BOOL CALLBACK TreeInit_(PINIT_ONCE, PVOID, PVOID*) {
    InitializeCriticalSection(&g_treeCs);
    return TRUE;
}

// 已发现的标签元素（回调线程写，UI 线程读）。
static std::vector<InstanceHandle> g_labelHandles;
// 已隐藏的标签（UI 线程独占）。
static std::map<InstanceHandle, unsigned char> g_hiddenLabels;
// 目标状态：1 = 隐藏标签，0 = 显示标签。
static volatile LONG g_wantHide = 0;
static volatile LONG g_connNo = 0;

static IVisualTreeService* VtsBase() {
    if (g_vts3) return static_cast<IVisualTreeService*>(static_cast<IVisualTreeService2*>(g_vts3));
    if (g_vts2) return static_cast<IVisualTreeService*>(g_vts2);
    return nullptr;
}

// ---------------------------------------------------------------- TAP 对象

class TapObject;

static TapObject* g_tap = nullptr;

class TapObject final : public IObjectWithSite, public IVisualTreeServiceCallback2 {
public:
    HRESULT STDMETHODCALLTYPE QueryInterface(REFIID riid, void** ppv) override {
        if (!ppv) return E_POINTER;
        if (riid == __uuidof(IUnknown) || riid == __uuidof(IObjectWithSite)) {
            *ppv = static_cast<IObjectWithSite*>(this); AddRef(); return S_OK;
        }
        if (riid == __uuidof(IVisualTreeServiceCallback2) || riid == __uuidof(IVisualTreeServiceCallback)) {
            *ppv = static_cast<IVisualTreeServiceCallback2*>(this); AddRef(); return S_OK;
        }
        *ppv = nullptr;
        return E_NOINTERFACE;
    }
    ULONG STDMETHODCALLTYPE AddRef() override { return InterlockedIncrement(&m_ref); }
    ULONG STDMETHODCALLTYPE Release() override {
        ULONG r = InterlockedDecrement(&m_ref);
        if (r == 0) delete this;
        return r;
    }

    HRESULT STDMETHODCALLTYPE SetSite(IUnknown* site) override {
        if (!site) return S_OK;
        const long conn = InterlockedIncrement(&g_connNo);

        IXamlDiagnostics* d = nullptr;
        if (FAILED(site->QueryInterface(__uuidof(IXamlDiagnostics), (void**)&d))) d = nullptr;

        IVisualTreeService3* v3 = nullptr;
        if (FAILED(site->QueryInterface(__uuidof(IVisualTreeService3), (void**)&v3))) v3 = nullptr;

        IVisualTreeService2* v2 = nullptr;
        if (FAILED(site->QueryInterface(__uuidof(IVisualTreeService2), (void**)&v2))) v2 = nullptr;

        if (!v3 && !v2) {
            LogW(L"[Glom] FATAL: site 无 IVisualTreeService");
            if (d) d->Release();
            return S_OK;
        }

        // 同一个 site 重复回调：已订阅就沿用，未订阅（上次 Advise 失败）才重试。
        if (d == g_diag && v3 == g_vts3 && v2 == g_vts2) {
            if (!g_advised) {
                HRESULT hr = v3 ? v3->AdviseVisualTreeChange(this)
                                : v2->AdviseVisualTreeChange(this);
                LogW(L"[Glom] Advise hr=0x%08X", (unsigned)hr);
                if (SUCCEEDED(hr)) {
                    InterlockedExchange(&g_advised, 1);
                    if (g_advisedEvent) SetEvent(g_advisedEvent);
                } else {
                    LogW(L"[Glom] 订阅失败，本进程不再改标签");
                }
            }
            if (d) d->Release();
            if (v3) v3->Release();
            if (v2) v2->Release();
            return S_OK;
        }

        // 新连接：先在新服务上订阅成功，再提交全局指针；失败完全沿用旧连接。
        // 旧连接不 Unadvise（实测退订/重订会弄坏整条诊断链路）。
        const LONG prevClear = InterlockedExchange(&g_clearOnAdd, 1);
        HRESULT hr = v3 ? v3->AdviseVisualTreeChange(this)
                        : v2->AdviseVisualTreeChange(this);
        LogW(L"[Glom] Advise hr=0x%08X", (unsigned)hr);
        if (FAILED(hr)) {
            InterlockedExchange(&g_clearOnAdd, prevClear);
            LogW(L"[Glom] 新连接 #%ld 订阅失败，保留旧连接", conn);
            if (d) d->Release();
            if (v3) v3->Release();
            if (v2) v2->Release();
            return S_OK;
        }

        g_diag = d; g_vts3 = v3; g_vts2 = v2;
        InterlockedExchange(&g_advised, 1);
        InterlockedExchange(&g_dirty, 1);
        if (g_advisedEvent) SetEvent(g_advisedEvent);
        LogW(L"[Glom] 新连接 #%ld 已接管", conn);
        return S_OK;
    }

    HRESULT STDMETHODCALLTYPE GetSite(REFIID, void** ppv) override {
        if (ppv) *ppv = nullptr;
        return E_NOTIMPL;
    }

    HRESULT STDMETHODCALLTYPE OnVisualTreeChange(
        ParentChildRelation relation, VisualElement element, VisualMutationType type) override {
        InitOnceExecuteOnce(&g_treeOnce, TreeInit_, nullptr, nullptr);
        EnterCriticalSection(&g_treeCs);
        if (type == Add) {
            if (InterlockedExchange(&g_clearOnAdd, 0)) {
                g_labelHandles.clear();
                g_hiddenLabels.clear();
                LogW(L"[Glom] 全量快照重建开始（新连接首个 Add）");
            }
            const std::wstring name = element.Name ? element.Name : L"";
            if (name == L"LabelControl") {
                bool dup = false;
                for (InstanceHandle lh : g_labelHandles) {
                    if (lh == element.Handle) { dup = true; break; }
                }
                if (!dup) g_labelHandles.push_back(element.Handle);
                static LONG logged = 0;
                if (InterlockedIncrement(&logged) <= 5) {
                    LogW(L"[Glom] label type=%s handle=%llu",
                         element.Type ? element.Type : L"?",
                         (unsigned long long)element.Handle);
                }
                if (g_wantHide) InterlockedExchange(&g_dirty, 1);
            }
            (void)relation;
        } else {
            for (auto it = g_labelHandles.begin(); it != g_labelHandles.end(); ++it) {
                if (*it == element.Handle) { g_labelHandles.erase(it); break; }
            }
            g_hiddenLabels.erase(element.Handle);
        }
        LeaveCriticalSection(&g_treeCs);
        return S_OK;
    }

    HRESULT STDMETHODCALLTYPE OnElementStateChanged(InstanceHandle, VisualElementState, LPCWSTR) override {
        return S_OK;
    }

private:
    LONG m_ref = 1;
};

class TapFactory final : public IClassFactory {
public:
    HRESULT STDMETHODCALLTYPE QueryInterface(REFIID riid, void** ppv) override {
        if (!ppv) return E_POINTER;
        if (riid == __uuidof(IUnknown) || riid == __uuidof(IClassFactory)) {
            *ppv = static_cast<IClassFactory*>(this); AddRef(); return S_OK;
        }
        *ppv = nullptr;
        return E_NOINTERFACE;
    }
    ULONG STDMETHODCALLTYPE AddRef() override { return 2; }
    ULONG STDMETHODCALLTYPE Release() override { return 1; }
    HRESULT STDMETHODCALLTYPE CreateInstance(IUnknown* outer, REFIID riid, void** ppv) override {
        if (!ppv) return E_POINTER;
        if (outer) return CLASS_E_NOAGGREGATION;
        if (!g_tap) g_tap = new (std::nothrow) TapObject();
        if (!g_tap) return E_OUTOFMEMORY;
        return g_tap->QueryInterface(riid, ppv);
    }
    HRESULT STDMETHODCALLTYPE LockServer(BOOL) override { return S_OK; }
};

// ---------------------------------------------------------------- 元素操作

static bool IndexFromChain(InstanceHandle h, const wchar_t* propName, unsigned int* outIdx) {
    IVisualTreeService* svc = VtsBase();
    if (!svc) return false;
    unsigned int srcCount = 0, propCount = 0;
    PropertyChainSource* sources = nullptr;
    PropertyChainValue* props = nullptr;
    HRESULT hr = svc->GetPropertyValuesChain(h, &srcCount, &sources, &propCount, &props);
    bool ok = false;
    if (SUCCEEDED(hr)) {
        for (unsigned int i = 0; i < propCount; ++i) {
            if (props[i].PropertyName && wcscmp(props[i].PropertyName, propName) == 0) {
                *outIdx = props[i].Index;
                ok = true;
                break;
            }
        }
        for (unsigned int i = 0; i < propCount; ++i) {
            SysFreeString(props[i].Type); SysFreeString(props[i].DeclaringType);
            SysFreeString(props[i].ValueType); SysFreeString(props[i].ItemType);
            SysFreeString(props[i].Value); SysFreeString(props[i].PropertyName);
        }
        for (unsigned int i = 0; i < srcCount; ++i) {
            SysFreeString(sources[i].TargetType); SysFreeString(sources[i].Name);
        }
        if (props) CoTaskMemFree(props);
        if (sources) CoTaskMemFree(sources);
    }
    return ok;
}

// 写枚举属性 Visibility（"Collapsed" / "Visible"）。必须在 UI 线程调用。
static bool SetVisibility(InstanceHandle h, const wchar_t* valueName) {
    IVisualTreeService* svc = VtsBase();
    if (!svc || !h) return false;
    unsigned int idx = 0;
    if (!IndexFromChain(h, L"Visibility", &idx)) return false;

    InstanceHandle val = 0;
    BSTR tn = SysAllocString(L"Windows.UI.Xaml.Visibility");
    BSTR v = SysAllocString(valueName);
    HRESULT hr = svc->CreateInstance(tn, v, &val);
    SysFreeString(tn); SysFreeString(v);
    if (FAILED(hr) || !val) {
        LogW(L"[Glom] CreateInstance Visibility=%s hr=0x%08X", valueName, (unsigned)hr);
        return false;
    }
    hr = svc->SetProperty(h, val, idx);
    if (FAILED(hr)) LogW(L"[Glom] SetProperty Visibility=%s hr=0x%08X", valueName, (unsigned)hr);
    return SUCCEEDED(hr);
}

// ---------------------------------------------------------------- UI 线程工作

// 把当前目标状态应用到所有已知标签。UI 线程独占 g_hiddenLabels。
static void ApplyLabels() {
    if (!g_advised) return;

    std::vector<InstanceHandle> labels;
    EnterCriticalSection(&g_treeCs);
    labels = g_labelHandles;
    LeaveCriticalSection(&g_treeCs);

    if (g_wantHide) {
        int okN = 0, failN = 0;
        for (InstanceHandle lh : labels) {
            // 每次都重写：任务栏的视觉状态/布局 pass 可能把 Visibility 刷回去，
            // 只写一次会出现"日志成功、屏幕没变"。每 2 秒重写一次（见 Worker）。
            const bool ok = SetVisibility(lh, L"Collapsed");
            g_hiddenLabels[lh] = ok ? 1 : 0;
            if (ok) ++okN; else ++failN;
        }
        // 重写是常态，只在数量/失败数变化时打日志，避免每秒刷屏。
        static size_t lastKnown = (size_t)-1;
        static int lastFail = -1;
        if (g_hiddenLabels.size() != lastKnown || failN != lastFail) {
            lastKnown = g_hiddenLabels.size();
            lastFail = failN;
            LogW(L"[Glom] hide labels ok=%d fail=%d known=%zu", okN, failN, g_hiddenLabels.size());
        }
    } else if (!g_hiddenLabels.empty()) {
        int okN = 0, failN = 0;
        for (auto& kv : g_hiddenLabels) {
            if (!kv.second) continue;
            if (SetVisibility(kv.first, L"Visible")) ++okN; else ++failN;
        }
        LogW(L"[Glom] restore labels ok=%d fail=%d", okN, failN);
        g_hiddenLabels.clear();
    }
}

class DispatchedHandler final : public ABI::Windows::UI::Core::IDispatchedHandler {
public:
    HRESULT STDMETHODCALLTYPE QueryInterface(REFIID riid, void** ppv) override {
        if (!ppv) return E_POINTER;
        if (riid == __uuidof(IUnknown) ||
            riid == __uuidof(ABI::Windows::UI::Core::IDispatchedHandler) ||
            riid == __uuidof(IAgileObject)) {
            *ppv = static_cast<ABI::Windows::UI::Core::IDispatchedHandler*>(this);
            AddRef();
            return S_OK;
        }
        *ppv = nullptr;
        return E_NOINTERFACE;
    }
    ULONG STDMETHODCALLTYPE AddRef() override { return InterlockedIncrement(&m_ref); }
    ULONG STDMETHODCALLTYPE Release() override {
        ULONG r = InterlockedDecrement(&m_ref);
        if (r == 0) delete this;
        return r;
    }
    HRESULT STDMETHODCALLTYPE Invoke() override {
        ApplyLabels();
        if (g_uiDoneEvent) SetEvent(g_uiDoneEvent);
        Release();
        return S_OK;
    }
private:
    LONG m_ref = 1;
};

static HRESULT PostApplyToUi() {
    if (!g_diag) return E_FAIL;
    if (g_uiDoneEvent) ResetEvent(g_uiDoneEvent);
    IInspectable* dispInsp = nullptr;
    HRESULT hr = g_diag->GetDispatcher(&dispInsp);
    if (FAILED(hr) || !dispInsp) return hr;

    ABI::Windows::UI::Core::ICoreDispatcher* cd = nullptr;
    hr = dispInsp->QueryInterface(__uuidof(ABI::Windows::UI::Core::ICoreDispatcher), (void**)&cd);
    if (FAILED(hr) || !cd) { dispInsp->Release(); return hr; }

    DispatchedHandler* h = new (std::nothrow) DispatchedHandler();
    if (!h) { cd->Release(); dispInsp->Release(); return E_OUTOFMEMORY; }

    ABI::Windows::Foundation::IAsyncAction* act = nullptr;
    hr = cd->RunAsync((ABI::Windows::UI::Core::CoreDispatcherPriority)0, h, &act);
    if (act) act->Release();
    if (FAILED(hr)) h->Release();
    cd->Release();
    dispInsp->Release();
    return hr;
}

// ---------------------------------------------------------------- 会话初始化

typedef HRESULT(WINAPI* PFN_InitXamlDiag)(LPCWSTR, DWORD, LPCWSTR, LPCWSTR, CLSID, LPCWSTR);

struct InitAttemptCtx {
    PFN_InitXamlDiag fn;
    wchar_t name[64];
    DWORD pid;
    const wchar_t* tapDll;
    CLSID clsid;
    HRESULT hr;
};

// 每次 InitializeXamlDiagnosticsEx 尝试都必须在新线程里：XAML 诊断的初始化
// 绑定线程，失败过的线程再试也不会成功。
static DWORD WINAPI InitAttemptThread(LPVOID param) {
    InitAttemptCtx* c = static_cast<InitAttemptCtx*>(param);
    c->hr = c->fn(c->name, c->pid, L"Windows.UI.Xaml.dll", c->tapDll, c->clsid, L"");
    return 0;
}

static bool InitTap() {
    HMODULE xaml = GetModuleHandleW(L"Windows.UI.Xaml.dll");
    if (!xaml) xaml = LoadLibraryW(L"Windows.UI.Xaml.dll");
    if (!xaml) { LogW(L"[Init] 无 Windows.UI.Xaml.dll"); return false; }

    PFN_InitXamlDiag init = (PFN_InitXamlDiag)GetProcAddress(xaml, "InitializeXamlDiagnosticsEx");
    if (!init) { LogW(L"[Init] 无 InitializeXamlDiagnosticsEx"); return false; }

    wchar_t self[MAX_PATH] = L"";
    GetModuleFileNameW(g_self, self, MAX_PATH);

    // 固定 CLSID：与随影载荷不同，便于在日志里区分连接来源。
    static const GUID kGuid =
        {0x8f4c2a17, 0x3d95, 0x4e2b, {0x9a, 0x61, 0x2f, 0x7c, 0x18, 0xb0, 0x45, 0xd3}};
    CLSID clsid;
    memcpy(&clsid, &kGuid, sizeof(GUID));

    if (g_advisedEvent) ResetEvent(g_advisedEvent);
    const DWORD pid = GetCurrentProcessId();
    bool connected = false;
    for (int slot = 1; slot <= 60; ++slot) {
        InitAttemptCtx ctx{};
        ctx.fn = init;
        ctx.pid = pid;
        ctx.tapDll = self;
        ctx.clsid = clsid;
        ctx.hr = E_FAIL;
        swprintf_s(ctx.name, L"VisualDiagConnection%d", slot);

        HANDLE th = CreateThread(nullptr, 0, InitAttemptThread, &ctx, 0, nullptr);
        if (!th) { LogW(L"[Init] 建线程失败 err=%lu", GetLastError()); return false; }
        WaitForSingleObject(th, INFINITE);
        CloseHandle(th);
        if (SUCCEEDED(ctx.hr)) {
            LogW(L"[Init] 席位 %s ok", ctx.name);
            connected = true;
            break;
        }
        if (slot == 1 || slot == 60) {
            LogW(L"[Init] 端点 %s hr=0x%08X", ctx.name, (unsigned)ctx.hr);
        }
        if (ctx.hr == E_ACCESSDENIED) { LogW(L"[Init] 席位被拒 (E_ACCESSDENIED)"); return false; }
        Sleep(500);
    }
    if (!connected) { LogW(L"[Init] 60 次尝试均失败"); return false; }

    if (g_advisedEvent) WaitForSingleObject(g_advisedEvent, 5000);
    if (!g_advised) { LogW(L"[Init] 未订阅成功"); return false; }
    LogW(L"[Init] 就绪 diag=%p vts3=%p", (void*)g_diag, (void*)g_vts3);
    return true;
}

// ---------------------------------------------------------------- 状态文件

// 读 labels.state：返回 1（隐藏）/ 0（显示）。文件不存在或内容未知一律按显示。
// 共享读：宿主用改名方式原子替换，必须允许 DELETE 共享，否则替换会失败。
static int ReadStateFile() {
    if (!g_localDir[0]) return 0;
    wchar_t path[MAX_PATH];
    swprintf_s(path, L"%s\\" GLOM_STATE_NAME, g_localDir);

    HANDLE f = CreateFileW(path, GENERIC_READ,
                           FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                           nullptr, OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL, nullptr);
    if (f == INVALID_HANDLE_VALUE) return 0;

    char buf[32] = {};
    DWORD got = 0;
    ReadFile(f, buf, sizeof(buf) - 1, &got, nullptr);
    CloseHandle(f);
    buf[got] = '\0';
    return strncmp(buf, "hide", 4) == 0 ? 1 : 0;
}

// ---------------------------------------------------------------- 工作线程

static DWORD WINAPI Worker(LPVOID) {
    // 日志与状态目录：%LOCALAPPDATA%\BarWright
    wchar_t dir[MAX_PATH] = L"";
    DWORD n = GetEnvironmentVariableW(L"LOCALAPPDATA", dir, MAX_PATH);
    if (n > 0 && n < MAX_PATH) {
        wcscat_s(dir, GLOM_DATA_DIR);
        CreateDirectoryW(dir, nullptr);
        swprintf_s(g_logPath, L"%s\\" GLOM_LOG_NAME, dir);
        wcscpy_s(g_localDir, dir);
    }

    // 防重复注入标记：只要有本载荷活着，宿主就不会再注入第二份。
    // 句柄故意不关闭：进程退出（explorer 重启）时随对象一起消失。
    CreateMutexW(nullptr, FALSE, GLOM_MUTEX_NAME);

    LogW(L"==== GlomTap 载荷启动 build=" L"" GLOM_PAYLOAD_BUILD L" pid=%lu ====",
         GetCurrentProcessId());

    // 初始状态：以状态文件为准（宿主在注入前写好）。
    g_wantHide = ReadStateFile();
    LogW(L"[Glom] 初始目标=%s", g_wantHide ? L"hide" : L"show");

    bool connecting = false;
    ULONGLONG lastInit = 0;
    ULONGLONG lastApply = 0;

    for (;;) {
        const ULONGLONG now = GetTickCount64();

        if (!g_advised && !connecting && now - lastInit > 3000) {
            connecting = true;
            lastInit = now;
            LogW(L"[Init] 尝试建立 XAML 诊断连接");
            const bool ok = InitTap();
            connecting = false;
            LogW(L"[Init] 连接%s", ok ? L"成功" : L"失败，稍后重试");
            InterlockedExchange(&g_dirty, 1);
        }

        // 隐藏期间每 2 秒重写一次 Visibility：任务栏的视觉状态可能把它刷回去，
        // 单次写入会出现"日志成功、屏幕不变"。
        if (g_advised && g_wantHide && now - lastApply >= 2000) {
            lastApply = now;
            InterlockedExchange(&g_dirty, 1);
        }

        // 每 500 ms 读一次状态文件；状态变化才投递到 UI 线程。
        static ULONGLONG lastPoll = 0;
        if (now - lastPoll >= 500) {
            lastPoll = now;
            const LONG want = ReadStateFile();
            if (want != g_wantHide) {
                InterlockedExchange(&g_wantHide, want);
                InterlockedExchange(&g_dirty, 1);
                LogW(L"[Glom] 状态切换 → %s", want ? L"hide" : L"show");
            }
        }

        if (g_advised && InterlockedExchange(&g_dirty, 0)) {
            if (SUCCEEDED(PostApplyToUi()) && g_uiDoneEvent) {
                WaitForSingleObject(g_uiDoneEvent, 3000);
            }
        }

        Sleep(100);
    }
}

// ---------------------------------------------------------------- DLL 入口

BOOL APIENTRY DllMain(HMODULE hModule, DWORD reason, LPVOID) {
    if (reason == DLL_PROCESS_ATTACH) {
        g_self = hModule;
        DisableThreadLibraryCalls(hModule);
        g_advisedEvent = CreateEventW(nullptr, TRUE, FALSE, nullptr);
        g_uiDoneEvent = CreateEventW(nullptr, TRUE, FALSE, nullptr);
        HANDLE th = CreateThread(nullptr, 0, Worker, nullptr, 0, nullptr);
        if (th) CloseHandle(th);
    }
    return TRUE;
}

STDAPI DllGetClassObject(REFCLSID rclsid, REFIID riid, LPVOID* ppv) {
    if (!ppv) return E_POINTER;
    TapFactory* f = new (std::nothrow) TapFactory();
    if (!f) return E_OUTOFMEMORY;
    return f->QueryInterface(riid, ppv);
}

STDAPI DllCanUnloadNow() { return S_FALSE; }
