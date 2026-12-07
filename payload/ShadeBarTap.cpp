// 随影 ShadeBar — 注入载荷 ShadeBarTap.dll
//
// 职责：在 explorer 进程内通过 XAML 诊断接口，按宿主下发的配色指令
//       修改任务栏「时间 / 日期 / 托盘系统字形图标 / 图标状态条」的前景色。
//
// 铁律（全部来自真机验证，违反必崩）：
//   1. 只用 IXamlDiagnostics / IVisualTreeService3 官方接口，禁止任何机器码补丁 / inline hook
//   2. AdviseVisualTreeChange 必须在 XAML UI 线程调用，否则 E_UNEXPECTED
//   3. 一切属性读写必须经 ICoreDispatcher::RunAsync 回 UI 线程，否则 RPC_E_WRONG_THREAD
//   4. 回调用对象必须实现 IAgileObject，否则 RunAsync = E_INVALIDARG
//   5. 属性索引只能从 GetPropertyValuesChain 的 PropertyChainValue.Index 取
//   6. 元素句柄只当次有效；每次应用前重新按 Name 扫描，禁止跨时点持有
//   7. 订阅失败立即停止一切树操作
//   8. 退出时 ClearProperty 还原，并 UnadviseVisualTreeChange

#define WIN32_LEAN_AND_MEAN
#define SHADEBAR_PAYLOAD_BUILD __DATE__ " " __TIME__
#include <windows.h>
#include <xamlom.h>
#include <UIAutomationClient.h>
#include <windows.foundation.h>
#include <windows.ui.core.h>
#include <windows.ui.xaml.h>
#include <windows.ui.xaml.controls.h>
#include <windows.ui.xaml.input.h>
#include <windows.ui.xaml.media.h>
#include <windows.ui.xaml.media.animation.h>
#include <windows.foundation.collections.h>
#include <winstring.h>
#include <roapi.h>
#include <wrl.h>
#include <wrl/wrappers/corewrappers.h>
#include <tlhelp32.h>
#include <stdio.h>
#include <vector>
#include <string>
#include <map>
#include <set>
#include <cmath>

#include "ShadeBarIpc.h"

#pragma comment(lib, "ole32.lib")
#pragma comment(lib, "oleaut32.lib")

// ---------------------------------------------------------------- 取证构建开关
//
// 1 = 只读取证：不写任何图标背景 / 图标边框，只把元素树、属性链、四态画刷
//     颜色写进 payload.log，用于确认真实属性名与系统原生各态 alpha。
// 0 = 正常行为。取证结束后必须改回 0，否则功能不生效。
#define SHADEBAR_DIAG_BUILD 0

#if SHADEBAR_DIAG_BUILD
// OnElementStateChanged 取证计数（限流，防止动画把日志刷爆）。
static volatile LONG g_diagElemStateCount = 0;
#endif

// ---------------------------------------------------------------- 日志

static wchar_t g_logPath[MAX_PATH] = L"";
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

    // 时间戳：开机故障排查时，没有时间就无法把载荷日志与宿主日志对齐。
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
#if SHADEBAR_DIAG_BUILD
    // 取证构建放大轮转阈值：正常 256 KB 会把启动时的元素/属性链转储冲掉。
    const LONG kLogLimit = 8 * 1024 * 1024;
#else
    const LONG kLogLimit = 262144;
#endif
    if (g_logBytes > kLogLimit) {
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
static IXamlDiagnostics*   g_diag = nullptr;
static IVisualTreeService3* g_vts3 = nullptr;
// 探针线程亲和取证：记录 SetSite 建立订阅的线程，探针里与当前线程对比（只记录，不改调用线程）。
static DWORD g_setSiteTid = 0;
static IVisualTreeService2* g_vts2 = nullptr;

static HANDLE g_advisedEvent = nullptr;
static HANDLE g_uiDoneEvent = nullptr;
static volatile LONG g_advised = 0;
static volatile LONG g_dirty = 1;
static volatile LONG g_applied = 0;

struct VisEntry {
    InstanceHandle handle;
    InstanceHandle parent;
    std::wstring   type;
    std::wstring   name;
};
static std::vector<VisEntry> g_tree;
// 句柄 → 类型。用来判断某个 TextBlock 的父级是不是 SystemTray.TextIconContent
// （托盘系统字形），仅靠名字无法区分它和应用图标的文字层。
static std::map<InstanceHandle, std::wstring> g_typeMap;
// 句柄 → 名字。托盘字形只取 AdaptiveTextBlock 里名为 Base 的那一层
// （Underlay/AccentOverlay 是透明/强调覆盖层，宽 0，不该染色）。
static std::map<InstanceHandle, std::wstring> g_nameMap;
// 句柄 → 父句柄（所有元素）。用于判断某个 BackgroundElement 是否属于
// Taskbar.TaskListButton（任务栏应用按钮）——托盘图标也有同名/同型的悬停元素，
// 不能只按名字染。
static std::map<InstanceHandle, InstanceHandle> g_parentMap;
// "显示隐藏的图标"箭头控件（SystemTray.ChevronIconView）。它没有 XAML 子元素，
// 只能直接给控件本身写 Foreground，保留最近一次句柄用于属性诊断。
static InstanceHandle g_chevronHandle = 0;
static volatile LONG  g_chevronDumped = 0;
// v1.5.5 取证：chevron 的完整生命周期事件（不受诊断预算限制，事件本身极少）。
// 冷开机箭头不着色的根因未明：既可能是 Add 事件没到（没进树），也可能是
// 写进了 Foreground 但 WinComp 内部绘制不读它。下面两个计数 + 回读日志用于区分。
static volatile LONG  g_chevronAdds = 0;
static volatile LONG  g_chevronRemoves = 0;
static CRITICAL_SECTION      g_treeCs;
static INIT_ONCE             g_treeOnce = INIT_ONCE_STATIC_INIT;

static BOOL CALLBACK TreeInit_(PINIT_ONCE, PVOID, PVOID*) {
    InitializeCriticalSection(&g_treeCs);
    return TRUE;
}

static ShadeBarIpc* g_ipc = nullptr;
// 扩展映射：四态图标背景与图标边框。旧宿主不创建它，这里为 nullptr。
static ShadeBarIpcExt* g_ipcExt = nullptr;

/// 扩展数据是否可用：宿主写了协议标记且扩展映射魔数正确。
static bool ExtReady() {
    return g_ipc && g_ipcExt && g_ipcExt->magic == SHADEBAR_IPC_EXT_MAGIC
        && g_ipc->reserved[5] == SHADEBAR_IPC_PROTOCOL_V2;
}

// SetSite 连接序号：冷开机后其他工具可能后连接并抢走增量 Add 事件流，
// 随影需要建立"新连接"夺回席位。序号只用于日志与取证。
static volatile LONG g_connNo = 0;
// 重连串行化：自动触发与手动哨兵可能同时发生，同一时刻只允许一个重连线程。
static volatile LONG g_reconnecting = 0;
// %LOCALAPPDATA%\ShadeBar：哨兵文件目录（Worker 启动时填充）。
static wchar_t g_localDir[MAX_PATH] = L"";

// 微秒级计时：GetTickCount64 分辨率约 15.6 ms，重放明明很快也会显示 0/16。
static ULONGLONG NowUs() {
    static LARGE_INTEGER freq{};
    if (freq.QuadPart == 0) QueryPerformanceFrequency(&freq);
    LARGE_INTEGER c{};
    QueryPerformanceCounter(&c);
    return (ULONGLONG)(c.QuadPart * 1000000ULL / freq.QuadPart);
}

// 最近 15 s 内是否有键盘/鼠标输入。用来给"树重放"定节奏：
// 有新窗口 = 用户正在操作；空闲时没必要每 5 s 扫一遍整棵树。
static bool UserActiveRecently() {
    LASTINPUTINFO li{};
    li.cbSize = sizeof(li);
    if (!GetLastInputInfo(&li)) return true;
    return (GetTickCount() - li.dwTime) < 15000;
}
// 进程是否在运行（按 exe 名，忽略大小写）。
// 用于感知 TranslucentTB 的**每次启动**：它的 ExplorerTAP 一旦在随影之后连接，
// 就会独占 XAML 增量事件流，必须重新建立连接夺回。
static bool ProcessRunning(const wchar_t* exeName) {
    HANDLE snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
    if (snap == INVALID_HANDLE_VALUE) return false;
    PROCESSENTRY32W pe{};
    pe.dwSize = sizeof(pe);
    bool found = false;
    if (Process32FirstW(snap, &pe)) {
        do {
            if (_wcsicmp(pe.szExeFile, exeName) == 0) { found = true; break; }
        } while (Process32NextW(snap, &pe));
    }
    CloseHandle(snap);
    return found;
}

/* 代际令牌：同一 explorer 里可能同时驻留多个版本的载荷（升级、重复注入）。
 * 它们共享同一块 IPC，谁都能写 —— 旧副本会用旧逻辑持续覆盖新副本的结果，
 * 现象就是"改了没反应"。约定：最后注入的实例把 reserved[1] 递增并记为自己的
 * 代际；其余实例发现代际不匹配就彻底停手，且**不做还原**（还原会抹掉新副本）。 */
static unsigned g_generation = 0;
// 是否真的向任务栏写过颜色。未写过时禁止执行还原：
// RunningIndicator 的 Fill 一旦被 ClearProperty 会变全透明（v1.1 生产事故）。
static volatile LONG g_touched = 0;

/* 元素来源（订阅 + 新连接重连）
 *
 * XAML 诊断接口提供两条途径：订阅时的**一次全量投递**，以及之后的 Add/Remove
 * 增量事件；没有"遍历整棵树"的接口。
 *
 * v1.3.1 曾用 Unadvise + Advise 重放来补新窗口的元素，但 v1.5.2 实测：
 * 同一条连接退订后再 Advise 会 E_UNEXPECTED，频繁重放还会弄坏整条诊断链路，
 * 连时间/日期都不再着色。所以**绝不重订同一连接**，只依赖 Add/Remove 增量。
 *
 * 唯一的例外是 v1.5.5 的"新连接重连"：冷开机时后连接的工具会独占实时事件流，
 * 先连接者只剩连接瞬间的快照。此时由哨兵触发一次全新的
 * InitializeXamlDiagnosticsEx 会话（必须新线程），把事件流夺回来。
 */
static volatile LONG g_clearOnAdd = 0;   // 新连接首个 Add 到来时清空旧树
// 指示条选中态缓存（UI 线程独占）。实测 OnElementStateChanged 对指示条的
// "选中 ↔ 正常"切换**根本不触发**，g_dirty 没机会置位，只能等宿主下一条指令
// （约 2 s）才改色。这里由 UI 线程定时只读 ActualWidth，发现变化就置脏。
static std::map<InstanceHandle, bool> g_indSelState;
static volatile LONG g_urgent = 0;       // 1 = 绕过 250 ms 限流，立即应用
static int g_addLogBudget = 200;         // Add 事件诊断日志预算（防刷屏）
// 只读树转储：dump-tree.flag 存在时，把全量 Add 事件写入 payload-dump.log（上限 8000 条）。
// 只记录句柄/父句柄/类型/名字，不读写任何属性，用于调研任务栏元素结构。
static volatile LONG g_dumpAll = 0;
static volatile LONG g_dumpSeen = 0;
static FILE* g_dumpFile = nullptr;
static void OpenDumpFile() {
    if (g_dumpFile || !g_localDir[0]) return;
    wchar_t p[MAX_PATH];
    swprintf_s(p, L"%s\\payload-dump.log", g_localDir);
    if (_wfopen_s(&g_dumpFile, p, L"w, ccs=UTF-8") != 0) g_dumpFile = nullptr;
}

// 隐藏任务栏标签（栏匠的「隐藏标签」开关）。
//
// 为什么住在着色载荷里而不是单独一个 DLL：同一 explorer 只允许**一个**实时视觉树
// 消费者，后连接者接管增量 Add 事件流（见下方"新连接/自动夺回"）。两个 DLL 各订阅
// 一次的结果是：先连的那个只剩连接瞬间的快照，之后新建的按钮一个都收不到——实测
// 表现为 `hide labels known=0`，开关打开毫无反应。所以两个功能共用一条连接。
//
// 状态来自宿主 IPC 的 reserved[3]，不再走哨兵文件。
static volatile LONG g_hideLabels = 0;
static std::vector<InstanceHandle> g_labelHandles;             // 受 g_treeCs 保护
static std::map<InstanceHandle, unsigned char> g_hiddenLabels; // UI 线程独占
// 冷开机取证：Add 事件全局计数（不受日志预算限制）。200 条日志不代表只有 200 个
// Add——必须区分"新窗口的 Add 根本没来"和"来了但被日志预算截断没打出来"。
static volatile LONG g_addTotal = 0;
static volatile LONG g_addIndTotal = 0;  // 其中 name=RunningIndicator 的个数
// 关键事件每 N 个打一行摘要，既能看总量又能看新元素是否持续到达。
static volatile LONG g_addTicker = 0;
static int g_trayExtraLogBudget = 60;    // 托盘扩展元素（箭头）命中日志预算
static int g_indFailBudget = 30;         // 指示条写入失败日志预算

// 定义在下方（共享画刷一节）；重放/还原后必须丢弃句柄，这里先声明。
static void ResetSharedBrush();
static void ResetTreeHandles();
static bool SetBrushColorDirect(InstanceHandle brushH, unsigned argb);
// 悬停属性监听（定义在下方）：Add/Remove 回调里要清理，先声明。
static void DropBackgroundWatcher(InstanceHandle h);
static void DropAllBackgroundWatchers();
// 图标底色自有图层（定义在下方）：诊断会话重建/退出时要先摘掉，先声明。
static void RemoveAllPlates();
// 事件回调里立即重绘单个按钮（定义在图层代码之后），先声明。
static void UpdateButtonNow(InstanceHandle btn);

static std::wstring GuidToStr(REFIID r) {
    wchar_t b[64];
    StringFromGUID2(r, b, 64);
    return b;
}

static IVisualTreeService* VtsBase() {
    if (g_vts3) return static_cast<IVisualTreeService*>(static_cast<IVisualTreeService2*>(g_vts3));
    if (g_vts2) return static_cast<IVisualTreeService*>(g_vts2);
    return nullptr;
}

// ---------------------------------------------------------------- TAP 对象

class TapObject;

// 当前订阅使用的回调对象。XAML 每次新连接都会通过 IClassFactory 取到它并调用
// SetSite，因此不能只由工厂持有。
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
        g_setSiteTid = GetCurrentThreadId();
        const long conn = InterlockedIncrement(&g_connNo);
        LogW(L"[Tap] SetSite #%ld tid=%lu", conn, g_setSiteTid);

        IXamlDiagnostics* d = nullptr;
        if (FAILED(site->QueryInterface(__uuidof(IXamlDiagnostics), (void**)&d))) d = nullptr;

        IVisualTreeService3* v3 = nullptr;
        if (FAILED(site->QueryInterface(__uuidof(IVisualTreeService3), (void**)&v3))) v3 = nullptr;

        IVisualTreeService2* v2 = nullptr;
        if (FAILED(site->QueryInterface(__uuidof(IVisualTreeService2), (void**)&v2))) v2 = nullptr;

        if (!v3 && !v2) {
            LogW(L"[Tap] FATAL: site 无 IVisualTreeService");
            if (d) d->Release();
            return S_OK;
        }

        // 同一个 site 重复回调：已订阅就沿用，未订阅（上次 Advise 失败）才重试。
        // COM 允许对同一对象多次 SetSite，此时不应重复 Advise（会 E_UNEXPECTED）。
        if (d == g_diag && v3 == g_vts3 && v2 == g_vts2) {
            if (!g_advised) {
                HRESULT hr = v3 ? v3->AdviseVisualTreeChange(this)
                                : v2->AdviseVisualTreeChange(this);
                LogW(L"[Tap] Advise hr=0x%08X", (unsigned)hr);
                if (SUCCEEDED(hr)) {
                    InterlockedExchange(&g_advised, 1);
                    if (g_advisedEvent) SetEvent(g_advisedEvent);
                } else {
                    LogW(L"[Tap] 订阅失败，本进程放弃改色");
                }
            } else {
                LogW(L"[Tap] 同一 site 重复 SetSite，沿用现有订阅");
            }
            if (d) d->Release();
            if (v3) v3->Release();
            if (v2) v2->Release();
            return S_OK;
        }

        // 新连接：冷开机时"最后连接"的工具会独占实时 Add 事件流，先连接者只剩
        // 连接瞬间的快照。随影靠主动建立新连接夺回席位（不改旧连接的订阅状态）。
        //
        // 顺序很重要：先在**新服务**上订阅成功，再提交全局指针。失败则完全沿用旧连接，
        // 避免"新连接不可用、旧连接又被丢弃"的双输。
        // 旧连接不 Unadvise：v1.5.2 实测退订/重订会损坏诊断连接；旧接口引用也不再
        // Release（XAML 侧仍持有，且可能还有在途回调），每次重连泄漏一次可接受。
        // 关键顺序：全量快照是在 AdviseVisualTreeChange 内**同步**投递的，
        // 因此"清树"标志必须在 Advise 之前置位，否则快照会把旧树填满、
        // 然后把标志留给下一个无关 Add，把整棵任务栏树误清掉（实测踩坑）。
        // 订阅失败时恢复原值，避免旧连接被误清。
        const LONG prevClear = InterlockedExchange(&g_clearOnAdd, 1);
        HRESULT hr = v3 ? v3->AdviseVisualTreeChange(this)
                        : v2->AdviseVisualTreeChange(this);
        LogW(L"[Tap] Advise hr=0x%08X", (unsigned)hr);
        if (FAILED(hr)) {
            InterlockedExchange(&g_clearOnAdd, prevClear);
            LogW(L"[Tap] 新连接 #%ld 订阅失败，保留旧连接", conn);
            if (d) d->Release();
            if (v3) v3->Release();
            if (v2) v2->Release();
            return S_OK;
        }

        g_diag = d; g_vts3 = v3; g_vts2 = v2;
        InterlockedExchange(&g_advised, 1);
        // g_dirty 保证快照重建后的一拍重新着色。
        InterlockedExchange(&g_dirty, 1);
        if (g_advisedEvent) SetEvent(g_advisedEvent);
        LogW(L"[Tap] 新连接 #%ld 已接管（旧连接保持订阅不动）", conn);
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE GetSite(REFIID, void** ppv) override {
        if (ppv) *ppv = nullptr;
        return E_NOTIMPL;
    }

    HRESULT STDMETHODCALLTYPE OnVisualTreeChange(
        ParentChildRelation relation, VisualElement element, VisualMutationType type) override {
        InitOnceExecuteOnce(&g_treeOnce, TreeInit_, nullptr, nullptr);
        InstanceHandle removed = 0;
        bool cleared = false;
        EnterCriticalSection(&g_treeCs);
        if (type == Add) {
            // 新连接/重放开始：第一个 Add 到达时清掉旧树与失效句柄，之后重新累积。
            if (InterlockedExchange(&g_clearOnAdd, 0)) {
                g_tree.clear(); g_typeMap.clear(); g_nameMap.clear(); g_parentMap.clear();
                g_labelHandles.clear(); g_hiddenLabels.clear();
                ResetTreeHandles();
                cleared = true;
                LogW(L"[Tap] 全量快照重建开始（新连接首个 Add）");
            }

            VisEntry e;
            e.handle = element.Handle;
            e.parent = relation.Parent;
            e.type = element.Type ? element.Type : L"";
            e.name = element.Name ? element.Name : L"";
            const std::wstring& N = e.name;
            const std::wstring& T = e.type;
            g_typeMap[e.handle] = T;
            g_nameMap[e.handle] = N;
            g_parentMap[e.handle] = relation.Parent;

            // 只读树转储：仅记录，不写属性。
            if (g_dumpAll) {
                const long seen = InterlockedIncrement(&g_dumpSeen);
                if (!g_dumpFile) OpenDumpFile();
                if (g_dumpFile && seen <= 8000) {
                    fwprintf(g_dumpFile,
                             L"[Dump] h=0x%llX parent=0x%llX children=%u type=\"%s\" name=\"%s\"\n",
                             (unsigned long long)element.Handle,
                             (unsigned long long)relation.Parent,
                             element.NumChildren, T.c_str(), N.c_str());
                    if ((seen % 256) == 0) fflush(g_dumpFile);
#if SHADEBAR_DIAG_BUILD
                    // 取证构建：逐条落盘，避免进程常驻时文件一直为空。
                    fflush(g_dumpFile);
#endif
                    if (seen == 8000) {
                        fflush(g_dumpFile);
                        fclose(g_dumpFile);
                        g_dumpFile = nullptr;
                        LogW(L"[Dump] 上限 8000 条已到，停止");
                    }
                }
            }


            // 标签元素：记下句柄，供"隐藏标签"实验使用（只读收集）。
            if (N == L"LabelControl") {
                bool dup = false;
                for (InstanceHandle lh : g_labelHandles) { if (lh == e.handle) { dup = true; break; } }
                if (!dup) g_labelHandles.push_back(e.handle);
                if (g_hideLabels) InterlockedExchange(&g_dirty, 1);
            }

            // 取证：先无条件计数，再决定是否打日志。RunningIndicator 是本次要查的
            // 目标元素，每次都打（不受 200 条预算限制）；其余走原预算 + 定期摘要。
            const long addN = InterlockedIncrement(&g_addTotal);
            const bool isInd = (N == L"RunningIndicator");
            if (isInd) InterlockedIncrement(&g_addIndTotal);
            if (isInd || g_addLogBudget > 0) {
                if (!isInd) --g_addLogBudget;
                LogW(L"[Add] name=\"%s\" type=\"%s\" parent=0x%llX%s",
                     N.c_str(), T.c_str(), (unsigned long long)relation.Parent,
                     isInd ? L" <<IND>>" : L"");
            }
            const long tick = InterlockedIncrement(&g_addTicker);
            if ((tick % 100) == 0) {
                size_t inTreeInd = 0;
                for (const auto& it : g_tree) if (it.name == L"RunningIndicator") ++inTreeInd;
                LogW(L"[Diag] ADD total=%ld ind=%ld(inTree=%zu)",
                     addN, (long)g_addIndTotal, inTreeInd);
            }

            bool want = (N == L"TimeInnerTextBlock" || N == L"DateInnerTextBlock" ||
                         N == L"RunningIndicator" || N == L"BackgroundElement");
            if (!want && N == L"InnerTextBlock") {
                // 托盘字形：只收 AdaptiveTextBlock 的 Base 层子 TextBlock。
                auto pn = g_nameMap.find(relation.Parent);
                want = (pn != g_nameMap.end() && pn->second == L"Base");
            }
            // "显示隐藏的图标"箭头：实测 SystemTray.ChevronIconView **没有任何 XAML 子元素**
            // （字形由 WinComp 内部绘制），因此不能靠子 TextBlock 染色，只能直接给这个
            // 控件本身写 Foreground。归入 InnerTextBlock 通道，复用托盘的着色 / 还原逻辑。
            if (!want && T == L"SystemTray.ChevronIconView") {
                want = true;
                e.name = L"InnerTextBlock";
                g_chevronHandle = element.Handle;
                const long adds = InterlockedIncrement(&g_chevronAdds);
                LogW(L"[Diag] chevron ADD #%ld h=0x%llX parent=0x%llX",
                     adds, (unsigned long long)element.Handle,
                     (unsigned long long)relation.Parent);
                if (g_trayExtraLogBudget > 0) {
                    --g_trayExtraLogBudget;
                    LogW(L"[Tray+] chevron handle=0x%llX parent=0x%llX",
                         (unsigned long long)element.Handle,
                         (unsigned long long)relation.Parent);
                }
            }
            if (want) {
                // 重放时同一个句柄可能被再发一次，去重，避免 g_tree 无限增长。
                bool dup = false;
                for (auto& it : g_tree) {
                    if (it.handle == e.handle) { it = e; dup = true; break; }
                }
                if (!dup) g_tree.push_back(e);
                InterlockedExchange(&g_dirty, 1);
            }
        } else {
            removed = element.Handle;
            g_typeMap.erase(element.Handle);
            g_nameMap.erase(element.Handle);
            g_parentMap.erase(element.Handle);
            if (element.Handle == g_chevronHandle) {
                const long rems = InterlockedIncrement(&g_chevronRemoves);
                LogW(L"[Diag] chevron REMOVE #%ld h=0x%llX",
                     rems, (unsigned long long)element.Handle);
                g_chevronHandle = 0;
            }
            for (auto it = g_tree.begin(); it != g_tree.end(); ++it) {
                if (it->handle == element.Handle) { g_tree.erase(it); break; }
            }
            for (auto it = g_labelHandles.begin(); it != g_labelHandles.end(); ++it) {
                if (*it == element.Handle) { g_labelHandles.erase(it); break; }
            }
            g_hiddenLabels.erase(element.Handle);
        }
        LeaveCriticalSection(&g_treeCs);
        // WinRT 注销放在锁外：重连清树时旧元素可能已失效，注销失败也无害。
        if (cleared) DropAllBackgroundWatchers();
        else if (removed) DropBackgroundWatcher(removed);
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE OnElementStateChanged(InstanceHandle element, VisualElementState state, LPCWSTR context) override {
#if SHADEBAR_DIAG_BUILD
        // 取证：这个回调到底会不会报"悬停 / 选中 / 通知"，以及报在哪个元素上。
        if (InterlockedIncrement(&g_diagElemStateCount) <= 500) {
            InitOnceExecuteOnce(&g_treeOnce, TreeInit_, nullptr, nullptr);
            EnterCriticalSection(&g_treeCs);
            auto t = g_typeMap.find(element);
            auto n = g_nameMap.find(element);
            LogW(L"[ElemState] h=0x%llX type=\"%s\" name=\"%s\" state=%d ctx=\"%s\"",
                 (unsigned long long)element,
                 t != g_typeMap.end() ? t->second.c_str() : L"?",
                 n != g_nameMap.end() ? n->second.c_str() : L"?",
                 (int)state, context ? context : L"");
            LeaveCriticalSection(&g_treeCs);
        }
#endif
        // 正常态 ↔ 选中态 的切换**不产生 Add 事件**，只会走到这里。
        // 不置脏的话载荷永远不会重扫，表现就是"切到选中后指示条退回系统色"。
        InterlockedExchange(&g_dirty, 1);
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

static std::vector<VisEntry> Snapshot() {
    EnterCriticalSection(&g_treeCs);
    std::vector<VisEntry> c = g_tree;
    LeaveCriticalSection(&g_treeCs);
    return c;
}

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

// 读一个 double 数值属性（用于判断状态条正常/选中）
static bool ReadNumber(InstanceHandle h, const wchar_t* propName, double* out) {
    IVisualTreeService* svc = VtsBase();
    if (!svc) return false;
    unsigned int srcCount = 0, propCount = 0;
    PropertyChainSource* sources = nullptr;
    PropertyChainValue* props = nullptr;
    HRESULT hr = svc->GetPropertyValuesChain(h, &srcCount, &sources, &propCount, &props);
    bool ok = false;
    if (SUCCEEDED(hr)) {
        for (unsigned int i = 0; i < propCount; ++i) {
            if (props[i].PropertyName && wcscmp(props[i].PropertyName, propName) == 0 && props[i].Value) {
                *out = _wtof(props[i].Value);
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

// 解析 "#AARRGGBB"
static bool ParseColorStr(const wchar_t* v, unsigned* out) {
    if (!v || v[0] != L'#') return false;
    wchar_t* end = nullptr;
    unsigned long val = wcstoul(v + 1, &end, 16);
    if (!end || *end != L'\0') return false;
    *out = (unsigned)val;
    return true;
}

// 读取元素某画刷属性的「当前有效颜色」（用于还原，绝不能只靠 ClearProperty：
// RunningIndicator 的 Fill 由视觉状态驱动，清空后会变成透明）
static bool ReadBrushColor(InstanceHandle elem, const wchar_t* propName, unsigned* outArgb) {
    IVisualTreeService* svc = VtsBase();
    if (!svc || !elem || !outArgb) return false;

    InstanceHandle brushH = 0;
    {
        unsigned int sc = 0, pc = 0;
        PropertyChainSource* src = nullptr;
        PropertyChainValue* pr = nullptr;
        HRESULT hr = svc->GetPropertyValuesChain(elem, &sc, &src, &pc, &pr);
        if (FAILED(hr)) return false;
        for (unsigned int i = 0; i < pc; ++i) {
            if (pr[i].PropertyName && wcscmp(pr[i].PropertyName, propName) == 0 &&
                pr[i].Value && brushH == 0) {
                InstanceHandle cand = (InstanceHandle)_wtoi64(pr[i].Value);
                if (cand) brushH = cand;
            }
        }
        for (unsigned int i = 0; i < pc; ++i) {
            SysFreeString(pr[i].Type); SysFreeString(pr[i].DeclaringType);
            SysFreeString(pr[i].ValueType); SysFreeString(pr[i].ItemType);
            SysFreeString(pr[i].Value); SysFreeString(pr[i].PropertyName);
        }
        for (unsigned int i = 0; i < sc; ++i) { SysFreeString(src[i].TargetType); SysFreeString(src[i].Name); }
        if (pr) CoTaskMemFree(pr);
        if (src) CoTaskMemFree(src);
    }
    if (!brushH) return false;

    bool ok = false;
    unsigned int sc2 = 0, pc2 = 0;
    PropertyChainSource* src2 = nullptr;
    PropertyChainValue* pr2 = nullptr;
    HRESULT hr2 = svc->GetPropertyValuesChain(brushH, &sc2, &src2, &pc2, &pr2);
    if (SUCCEEDED(hr2)) {
        for (unsigned int i = 0; i < pc2; ++i) {
            if (pr2[i].PropertyName && wcscmp(pr2[i].PropertyName, L"Color") == 0 && pr2[i].Value) {
                unsigned argb = 0;
                if (ParseColorStr(pr2[i].Value, &argb)) {
                    // 跳过全透明项，取第一个有 alpha 的颜色
                    if (((argb >> 24) & 0xFF) != 0 || !ok) { *outArgb = argb; ok = true; }
                    if (ok && ((argb >> 24) & 0xFF) != 0) break;
                }
            }
        }
        for (unsigned int i = 0; i < pc2; ++i) {
            SysFreeString(pr2[i].Type); SysFreeString(pr2[i].DeclaringType);
            SysFreeString(pr2[i].ValueType); SysFreeString(pr2[i].ItemType);
            SysFreeString(pr2[i].Value); SysFreeString(pr2[i].PropertyName);
        }
        for (unsigned int i = 0; i < sc2; ++i) { SysFreeString(src2[i].TargetType); SysFreeString(src2[i].Name); }
        if (pr2) CoTaskMemFree(pr2);
        if (src2) CoTaskMemFree(src2);
    }
    return ok;
}

// 原始颜色缓存（首次应用前抓取，退出时写回）
struct RestoreColors {
    unsigned time = 0;
    unsigned date = 0;
    unsigned tray = 0;
    unsigned indNormal = 0;
    // 第一个不透明层的原色（首层常是透明覆盖层，不能取它）。
    unsigned indSelected = 0;
};
static RestoreColors g_restore;

// 指示条染色层 → 首次染色前的原色（UI 线程独占）。
//
// 为什么必须同时保留句柄表：选中态的画刷一旦染过，即使元素后来变回正常态，
// 视觉树/合成层仍可能继续使用那个画刷对象，而它已经从当前属性链里消失——
// 这时按元素遍历根本摸不到它（实测退出时 `选中层=0 正常层=0`，屏幕仍是白色）。
// 只有记住画刷句柄、退出时直接写回原色才能收回。
//
// 重连时刻**不清空**这张表：句柄也许还有效（explorer 是同一个进程），清空就
// 等于放弃还原（第一轮就栽在这里）。写入失败时无害。
static std::map<InstanceHandle, unsigned> g_indBrushOrig;
// 上一拍下发过的目标色，用来识别"读取原色时读到的是我们染过的色"。
static unsigned g_lastIndNormal = 0;
static unsigned g_lastIndSelected = 0;

/* 元素掩码位，必须与宿主 recolor::elem_mask 一致 */
static const unsigned kMaskTime = 1u << 0;
static const unsigned kMaskDate = 1u << 1;
static const unsigned kMaskTray = 1u << 2;
static const unsigned kMaskIndicator = 1u << 3;
static const unsigned kMaskHover = 1u << 4;
static const unsigned kMaskBorder = 1u << 5;

// ---------------------------------------------------------------- 图标背景·悬停
//
// 任务栏应用按钮（Taskbar.TaskListButton）的模板里有一个 Border「BackgroundElement」，
// 悬停/按下时由 VisualState 给它换上一个非全透明的背景画刷；正常态通常是全透明。
// 我们只改「当前实际生效（alpha != 0）」的那个画刷的颜色：
//   * 不去写元素 Background（会压住 VisualState，高亮块变成常亮）；
//   * 不碰全透明画刷（把 alpha 写进去同样会常亮）；
//   * 离开悬停后按记录的原色写回，避免把系统主题画刷永久改掉。
static std::map<InstanceHandle, unsigned> g_hoverBrushOrig;   // 画刷 → 原色（UI 线程独占）
static std::map<InstanceHandle, bool> g_hoverActiveCache;     // 元素 → 当前是否悬停
// 元素 → 四态位（bit0 悬停 / bit1 选中 / bit2 通知 / bit3 属性可读）。
// 用于在"背景画刷没换、颜色也没变"时也能发现状态切换（例如默认态自建画刷
// 压住 VisualState 的场合），保证 250ms 内能纠正。
static std::map<InstanceHandle, unsigned> g_bgStateCache;
static unsigned g_lastHover = 0;                              // 上一拍下发的悬停色
static int g_hoverLogBudget = 60;                             // 悬停诊断日志预算

// 四态背景与图标边框（追加能力）。
//   * g_bgTarget  ：元素 → 本拍目标背景色（0 = 不染），轮询据此判断"颜色被系统改回去了"；
//   * g_ownBg     ：元素 → 我们自己新建的背景画刷（系统没有可见层时用，绝不改共享透明画刷）；
//   * g_ownBorder ：元素 → 我们自己新建的边框画刷；
//   * g_borderOrig：系统原有边框画刷 → 原色，退出/关开关时写回。
static std::map<InstanceHandle, unsigned> g_bgTarget;
static std::map<InstanceHandle, InstanceHandle> g_ownBg;
static std::map<InstanceHandle, InstanceHandle> g_ownBorder;
static std::map<InstanceHandle, unsigned> g_borderOrig;
// 「选中背景」在 Windows 里没有系统画刷，只能由我们自绘。
// IconPanel（Grid）是 BackgroundElement 的父级，没有 VisualState，写背景最稳。
static std::map<InstanceHandle, InstanceHandle> g_ownPanelBg;   // IconPanel → 自建画刷
// 系统画刷句柄分类：第一次见到时按原始颜色记下，之后即使被改成配置色，
// 也能仅凭句柄认出它是"悬停画刷"还是"通知画刷"，不会认错状态。
static std::set<InstanceHandle> g_hoverBrushSet;

static std::set<InstanceHandle> g_attentionBrushSet;
// 悬停/通知检测改用"真实对象"：悬停靠按钮的 PointerEntered/Exited，
// 通知靠 BackgroundElement 当前生效画刷的颜色分类（按对象地址记类别）。
static std::map<InstanceHandle, bool> g_hoverButtons;      // TaskListButton → 指针是否在按钮上
// 通知态缓存：分类要读系统画刷（多次 COM），指针事件里每次都读就是 1~3 ms 的固定开销。
// 全量扫描负责刷新；事件路径直接读缓存。
static std::map<InstanceHandle, bool> g_atCache;
// 上一个悬停的背景元素：抢占用它定位，O(1)。
static InstanceHandle g_lastHoverBg = 0;
// 事件驱动重绘所需索引（全量扫描时刷新，指针/尺寸事件到来时立即使用）。
static std::map<InstanceHandle, InstanceHandle> g_btnBg;   // TaskListButton → BackgroundElement
static std::set<InstanceHandle> g_appButtons;              // TaskbarFrameRepeater 下的应用按钮
static std::set<InstanceHandle> g_selButtons;              // 当前选中按钮（指示条宽度 >= 10）
static std::set<InstanceHandle> g_pulsing;                 // 正在按通知节奏闪烁的底色层
// 闪烁图层数：主循环跨线程读它，决定要不要投递"收尾帧"。集合一变就同步。
static volatile LONG g_pulseN = 0;
// 最近一次看到"通知暖红底色"的时间：系统换画刷的短暂空档里继续算通知。
static std::map<InstanceHandle, ULONGLONG> g_attnSeenTick;

// ---------------------------------------------------------------- 悬停属性监听
//
// 轮询最快也要 100+ ms，用户会先看到系统色再变色。这里用**官方 WinRT 接口**在
// explorer 进程内给 BackgroundElement 注册依赖属性变更回调：VisualState 一改
// Background，回调就在同一帧内把新画刷染成配置色，无需等待下一拍。
//
// 不写机器码、不做 inline hook；回调在 XAML UI 线程触发，只做一次 Brush.Color 写入。
static Microsoft::WRL::ComPtr<ABI::Windows::UI::Xaml::IDependencyProperty> g_bgDp;
static std::map<InstanceHandle, Microsoft::WRL::ComPtr<
    ABI::Windows::UI::Xaml::IDependencyObject2>> g_bgWatchObj;
static std::map<InstanceHandle, INT64> g_bgWatchToken;

// 前向声明：监听回调在定义处之前就要用这几个工具函数。
static bool ReadColorOfBrush(InstanceHandle brushH, unsigned* outArgb);
static bool TaskButtonState(InstanceHandle bg, bool* hover, bool* active, bool* attention);
static InstanceHandle TaskButtonOf(InstanceHandle h);
static void YieldPrevHover(InstanceHandle newBg);
static void BrushHandlesOfProp(InstanceHandle elem, const wchar_t* propName,
                               std::vector<InstanceHandle>* out);
static unsigned DesiredIconBg(InstanceHandle h, bool* haveState);
static void TintVisibleBgBrushes(InstanceHandle h, unsigned want,
                                 std::set<InstanceHandle>* seen, int* wrote);
// 防止回调 -> 写背景属性 -> 再次触发回调 的递归。
static thread_local bool g_inBgCallback = false;

/// 依赖属性变更回调：元素 Background 一变就按**当前四态**重染。
///
/// 注意：这里不能用"上一拍的悬停色"一把梭——进入选中/通知/默认态时，
/// VisualState 换上的是另一支画刷，涂悬停色会留下错误颜色且无法还原。
class HoverBackgroundWatcher final
    : public Microsoft::WRL::RuntimeClass<
          Microsoft::WRL::RuntimeClassFlags<Microsoft::WRL::Delegate>,
          ABI::Windows::UI::Xaml::IDependencyPropertyChangedCallback> {
public:
    explicit HoverBackgroundWatcher(InstanceHandle h) : h_(h) {}
    HRESULT STDMETHODCALLTYPE Invoke(
        ABI::Windows::UI::Xaml::IDependencyObject* sender,
        ABI::Windows::UI::Xaml::IDependencyProperty* dp) override;

private:
    InstanceHandle h_;
};

static std::map<InstanceHandle, Microsoft::WRL::ComPtr<
    HoverBackgroundWatcher>> g_bgWatchDel;

/// 取 `Border.BackgroundProperty`（只取一次）。
static ABI::Windows::UI::Xaml::IDependencyProperty* BackgroundDp() {
    if (g_bgDp) return g_bgDp.Get();
    Microsoft::WRL::ComPtr<ABI::Windows::UI::Xaml::Controls::IBorderStatics> statics;
    Microsoft::WRL::Wrappers::HStringReference cls(L"Windows.UI.Xaml.Controls.Border");
    if (FAILED(RoGetActivationFactory(cls.Get(), IID_PPV_ARGS(&statics))) || !statics) {
        LogW(L"[HoverWatch] 取 Border 静态接口失败");
        return nullptr;
    }
    Microsoft::WRL::ComPtr<ABI::Windows::UI::Xaml::IDependencyProperty> dp;
    if (FAILED(statics->get_BackgroundProperty(&dp)) || !dp) {
        LogW(L"[HoverWatch] 取 BackgroundProperty 失败");
        return nullptr;
    }
    g_bgDp = dp;
    return g_bgDp.Get();
}

HRESULT STDMETHODCALLTYPE HoverBackgroundWatcher::Invoke(
    ABI::Windows::UI::Xaml::IDependencyObject* sender,
    ABI::Windows::UI::Xaml::IDependencyProperty*) {
    if (!sender || !g_ipc) return S_OK;
    if (!(g_ipc->reserved[0] & (kMaskHover | kMaskBorder))) return S_OK;
    // 全量扫描仍置脏；同时立刻重绘这个按钮（通知态就是靠 Background 换画刷触发的）。
    InstanceHandle btn = TaskButtonOf(h_);
    if (btn) UpdateButtonNow(btn);
    InterlockedExchange(&g_dirty, 1);
    return S_OK;
}

/// 给一个 BackgroundElement 注册属性监听（幂等；失败时保留轮询兜底）。
static void EnsureBackgroundWatcher(InstanceHandle h) {
    if (!h || !g_diag || g_bgWatchObj.count(h)) return;
    auto dp = BackgroundDp();
    if (!dp) return;
    Microsoft::WRL::ComPtr<IInspectable> insp;
    if (FAILED(g_diag->GetIInspectableFromHandle(h, &insp)) || !insp) return;
    Microsoft::WRL::ComPtr<ABI::Windows::UI::Xaml::IDependencyObject2> obj;
    if (FAILED(insp.As(&obj)) || !obj) return;
    auto del = Microsoft::WRL::Make<HoverBackgroundWatcher>(h);
    if (!del) return;
    INT64 token = 0;
    if (FAILED(obj->RegisterPropertyChangedCallback(dp, del.Get(), &token))) {
        LogW(L"[HoverWatch] Register 失败 el=0x%llX", (unsigned long long)h);
        return;
    }
    g_bgWatchObj.emplace(h, obj);
    g_bgWatchToken.emplace(h, token);
    g_bgWatchDel.emplace(h, del);
    if (g_hoverLogBudget > 0) {
        --g_hoverLogBudget;
        LogW(L"[HoverWatch] 已监听 el=0x%llX", (unsigned long long)h);
    }
}

/// 注销单个监听（元素移除时调用，避免持有已失效元素）。
static void DropBackgroundWatcher(InstanceHandle h) {
    auto it = g_bgWatchObj.find(h);
    if (it == g_bgWatchObj.end()) return;
    if (g_bgDp && it->second) {
        it->second->UnregisterPropertyChangedCallback(g_bgDp.Get(), g_bgWatchToken[h]);
    }
    g_bgWatchObj.erase(it);
    g_bgWatchToken.erase(h);
    g_bgWatchDel.erase(h);
}

/// 注销全部监听（重连清树 / 退出时调用）。
static void DropAllBackgroundWatchers() {
    if (g_bgDp) {
        for (auto& kv : g_bgWatchObj) {
            if (kv.second) {
                kv.second->UnregisterPropertyChangedCallback(g_bgDp.Get(), g_bgWatchToken[kv.first]);
            }
        }
    }
    g_bgWatchObj.clear();
    g_bgWatchToken.clear();
    g_bgWatchDel.clear();
}

// ---------------------------------------------------------------- 按钮悬停事件
//
// 悬停高亮块由 Storyboard 驱动，属性链里读不到（真机扫描：hv 永远为 0）。
// 这里直接监听 `Taskbar.TaskListButton` 的 PointerEntered / PointerExited，
// 用真实指针事件判定悬停，和系统用哪支画刷、怎么做动画完全解耦。

class HoverButtonHandler final
    : public Microsoft::WRL::RuntimeClass<
          Microsoft::WRL::RuntimeClassFlags<Microsoft::WRL::Delegate>,
          ABI::Windows::UI::Xaml::Input::IPointerEventHandler,
          IAgileObject> {
public:
    HoverButtonHandler(InstanceHandle btn, bool enter) : btn_(btn), enter_(enter) {}
    HRESULT STDMETHODCALLTYPE Invoke(
        IInspectable*, ABI::Windows::UI::Xaml::Input::IPointerRoutedEventArgs*) override {
        if (enter_) {
            // 单指针不变量：任务栏同一时刻只可能有一个悬停块。
            // 快速扫过时 PointerExited 可能晚于下一个 PointerEntered 到达，那一小段
            // 里就会有两个图标同时亮着。这里以"最后进入的为准"，旧记录当场作废并立即
            // 收回，不等 250 ms 的全量扫描。
            if (!g_hoverButtons.empty()) {
                std::vector<InstanceHandle> stale;
                stale.reserve(g_hoverButtons.size());
                for (const auto& kv : g_hoverButtons) {
                    if (kv.first != btn_) stale.push_back(kv.first);
                }
                for (InstanceHandle old : stale) {
                    g_hoverButtons.erase(old);
                    UpdateButtonNow(old);
                }
            }
            g_hoverButtons[btn_] = true;
            // 快速扫过时只留这一个：别的图层还在淡出的一律 25 ms 收干净。
            auto bit = g_btnBg.find(btn_);
            YieldPrevHover(bit == g_btnBg.end() ? 0 : bit->second);
        } else {
            g_hoverButtons.erase(btn_);
        }
        // 指针事件在 UI 线程上，直接重绘这个按钮：悬停要像系统一样跟手。
        // 顺手量一次耗时：这条路径现在只有一次 put_Color，若哪天又变慢，
        // 日志会直接指出是"重绘本身"而不是"过渡参数"。
        LARGE_INTEGER q0{}, q1{}, qf{};
        static LONGLONG qpcFreq = 0;
        if (!qpcFreq) {
            QueryPerformanceFrequency(&qf);
            qpcFreq = qf.QuadPart ? qf.QuadPart : 1;
        }
        QueryPerformanceCounter(&q0);
        UpdateButtonNow(btn_);
        QueryPerformanceCounter(&q1);
        const int us = (int)((q1.QuadPart - q0.QuadPart) * 1000000 / qpcFreq);
        if (us >= 3000) {
            static int slowLog = 20;
            if (slowLog > 0) {
                --slowLog;
                LogW(L"[Hover] 重绘耗时 %d us（>=3000 us 会看得出延迟）", us);
            }
        }
        // 不置 g_dirty：主循环看到 dirty 会在 250 ms 内补一次全量扫描，
        // 而一次全扫光"指示条"就要 30 ms 以上，悬停/通知的帧会被整段挤掉。
        // 事件路径已经把该按钮重绘完了，不需要再扫。
        return S_OK;
    }
private:
    InstanceHandle btn_;
    bool enter_;
};

struct ButtonWatch {
    Microsoft::WRL::ComPtr<ABI::Windows::UI::Xaml::IUIElement> ui;
    EventRegistrationToken enter{};
    EventRegistrationToken exit{};
    Microsoft::WRL::ComPtr<HoverButtonHandler> enterDel;
    Microsoft::WRL::ComPtr<HoverButtonHandler> exitDel;
};
static std::map<InstanceHandle, ButtonWatch> g_btnWatch;

static void EnsureButtonWatch(InstanceHandle btn) {
    if (!btn || !g_diag || g_btnWatch.count(btn)) return;
    // 只监听真正的应用按钮；托盘/^/开始等一律不挂，避免误染。
    if (!g_appButtons.count(btn)) return;
    Microsoft::WRL::ComPtr<IInspectable> insp;
    if (FAILED(g_diag->GetIInspectableFromHandle(btn, &insp)) || !insp) return;
    ButtonWatch w;
    if (FAILED(insp.As(&w.ui)) || !w.ui) return;
    w.enterDel = Microsoft::WRL::Make<HoverButtonHandler>(btn, true);
    w.exitDel = Microsoft::WRL::Make<HoverButtonHandler>(btn, false);
    if (!w.enterDel || !w.exitDel) return;
    if (FAILED(w.ui->add_PointerEntered(w.enterDel.Get(), &w.enter))) return;
    if (FAILED(w.ui->add_PointerExited(w.exitDel.Get(), &w.exit))) {
        w.ui->remove_PointerEntered(w.enter);
        return;
    }
    g_btnWatch.emplace(btn, std::move(w));
}

static void DropButtonWatch(InstanceHandle btn) {
    auto it = g_btnWatch.find(btn);
    if (it == g_btnWatch.end()) return;
    if (it->second.ui) {
        it->second.ui->remove_PointerEntered(it->second.enter);
        it->second.ui->remove_PointerExited(it->second.exit);
    }
    g_btnWatch.erase(it);
    g_hoverButtons.erase(btn);
}

static void DropAllButtonWatches() {
    for (auto& kv : g_btnWatch) {
        if (kv.second.ui) {
            kv.second.ui->remove_PointerEntered(kv.second.enter);
            kv.second.ui->remove_PointerExited(kv.second.exit);
        }
    }
    g_btnWatch.clear();
    g_hoverButtons.clear();
}

// ---------------------------------------------------------------- 选中态尺寸事件
//
// RunningIndicator 的宽度从 4 动画到 16；轮询 250 ms 会明显慢半拍。
// 直接监听 SizeChanged，在宽度越过阈值的那一帧立即重绘。

class IndicatorSizeHandler final
    : public Microsoft::WRL::RuntimeClass<
          Microsoft::WRL::RuntimeClassFlags<Microsoft::WRL::Delegate>,
          ABI::Windows::UI::Xaml::ISizeChangedEventHandler,
          IAgileObject> {
public:
    IndicatorSizeHandler(InstanceHandle btn) : btn_(btn) {}
    HRESULT STDMETHODCALLTYPE Invoke(
        IInspectable* sender, ABI::Windows::UI::Xaml::ISizeChangedEventArgs*) override {
        Microsoft::WRL::ComPtr<ABI::Windows::UI::Xaml::IFrameworkElement> fe;
        double w = 0.0;
        if (sender) {
            sender->QueryInterface(IID_PPV_ARGS(&fe));
            if (fe) fe->get_ActualWidth(&w);
        }
        if (w >= 10.0) g_selButtons.insert(btn_);
        else g_selButtons.erase(btn_);
        UpdateButtonNow(btn_);
        InterlockedExchange(&g_dirty, 1);
        return S_OK;
    }
private:
    InstanceHandle btn_;
};

struct IndicatorWatch {
    Microsoft::WRL::ComPtr<ABI::Windows::UI::Xaml::IFrameworkElement> fe;
    EventRegistrationToken token{};
    Microsoft::WRL::ComPtr<IndicatorSizeHandler> handler;
};
static std::map<InstanceHandle, IndicatorWatch> g_indWatch;

static void EnsureIndicatorWatch(InstanceHandle ind, InstanceHandle btn) {
    if (!ind || !btn || !g_diag || g_indWatch.count(ind)) return;
    Microsoft::WRL::ComPtr<IInspectable> insp;
    if (FAILED(g_diag->GetIInspectableFromHandle(ind, &insp)) || !insp) return;
    IndicatorWatch w;
    if (FAILED(insp.As(&w.fe)) || !w.fe) return;
    w.handler = Microsoft::WRL::Make<IndicatorSizeHandler>(btn);
    if (!w.handler) return;
    if (FAILED(w.fe->add_SizeChanged(w.handler.Get(), &w.token))) return;
    g_indWatch.emplace(ind, std::move(w));
}

static void DropIndicatorWatch(InstanceHandle ind) {
    auto it = g_indWatch.find(ind);
    if (it == g_indWatch.end()) return;
    if (it->second.fe) it->second.fe->remove_SizeChanged(it->second.token);
    g_indWatch.erase(it);
}

static void DropAllIndicatorWatches() {
    for (auto& kv : g_indWatch) {
        if (kv.second.fe) kv.second.fe->remove_SizeChanged(kv.second.token);
    }
    g_indWatch.clear();
}

/// 还原所有被改过的悬停画刷；返回成功条数。
static int RestoreHoverBrushes() {
    int n = 0;
    for (const auto& kv : g_hoverBrushOrig) {
        if (SetBrushColorDirect(kv.first, kv.second)) ++n;
    }
    g_hoverBrushOrig.clear();
    return n;
}

/// 丢弃所有"句柄型"缓存。元素/画刷句柄只在建立连接的那套诊断会话里有效，
/// 新连接重建快照后旧句柄全部作废，继续使用只会静默写失败。
static void ResetTreeHandles() {
    ResetSharedBrush();
    // 诊断会话重建：先摘掉我们插入的图层、还原系统高亮块，再丢句柄缓存。
    RemoveAllPlates();
    DropAllButtonWatches();
    DropAllIndicatorWatches();
    g_pulsing.clear();
    InterlockedExchange(&g_pulseN, 0);
    g_btnBg.clear();
    g_appButtons.clear();
    g_selButtons.clear();
    g_attnSeenTick.clear();
    g_atCache.clear();
    g_lastHoverBg = 0;
    g_chevronHandle = 0;
    g_indSelState.clear();
    g_hoverActiveCache.clear();
    g_bgStateCache.clear();
    g_hoverBrushSet.clear();
    g_attentionBrushSet.clear();
    InterlockedExchange(&g_chevronDumped, 0);
}

static bool SetColorProp(InstanceHandle h, const wchar_t* propName, unsigned argb) {
    IVisualTreeService* svc = VtsBase();
    if (!svc || !h) return false;
    unsigned int idx = 0;
    if (!IndexFromChain(h, propName, &idx)) return false;

    wchar_t colorStr[16];
    swprintf_s(colorStr, L"#%08X", argb);

    InstanceHandle brush = 0;
    BSTR tn = SysAllocString(L"Windows.UI.Xaml.Media.SolidColorBrush");
    BSTR val = SysAllocString(colorStr);
    HRESULT hr = svc->CreateInstance(tn, val, &brush);
    SysFreeString(tn); SysFreeString(val);
    if (FAILED(hr) || !brush) return false;

    hr = svc->SetProperty(h, brush, idx);
    return SUCCEEDED(hr);
}

// 写枚举属性（本实验只用于 Visibility）。valueName 取 "Collapsed" / "Visible"。
static bool SetEnumProp(InstanceHandle h, const wchar_t* propName, const wchar_t* valueName) {
    IVisualTreeService* svc = VtsBase();
    if (!svc || !h) return false;
    unsigned int idx = 0;
    if (!IndexFromChain(h, propName, &idx)) return false;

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

// ---------------------------------------------------------------- 共享指示条画刷
//
// 用户选定方案 B：所有"正常态"指示条指向**同一个** SolidColorBrush，
// 之后只改这一个对象的 Color，全部指示条就在同一刻变色，不会出现"改了一半"。
//
// 三条约束（都来自现有机制）：
//   * 画刷句柄在树重放 / 还原后可能失效 → 一律丢弃重建（ResetSharedBrush）；
//   * 选中态会被 VisualState 换成它自己的画刷，仍走原有的逐条写入；
//   * 还原时逐条写回原色（会替换掉共享画刷），所以还原后也要丢弃句柄。
static InstanceHandle g_sharedIndBrush = 0;
static unsigned       g_sharedIndColor = 0;

static void ResetSharedBrush() {
    g_sharedIndBrush = 0;
    g_sharedIndColor = 0;
}

static InstanceHandle NewSolidBrush(unsigned argb) {
    IVisualTreeService* svc = VtsBase();
    if (!svc) return 0;
    wchar_t colorStr[16];
    swprintf_s(colorStr, L"#%08X", argb);
    InstanceHandle brush = 0;
    BSTR tn = SysAllocString(L"Windows.UI.Xaml.Media.SolidColorBrush");
    BSTR val = SysAllocString(colorStr);
    HRESULT hr = svc->CreateInstance(tn, val, &brush);
    SysFreeString(tn); SysFreeString(val);
    return SUCCEEDED(hr) ? brush : 0;
}

/// 把已有画刷对象赋给元素的画刷属性（不新建画刷）。
static bool SetBrushProp(InstanceHandle elem, const wchar_t* propName, InstanceHandle brush) {
    IVisualTreeService* svc = VtsBase();
    if (!svc || !elem || !brush) return false;
    unsigned int idx = 0;
    if (!IndexFromChain(elem, propName, &idx)) return false;
    return SUCCEEDED(svc->SetProperty(elem, brush, idx));
}

/// 取共享画刷并保证它的颜色是 argb；返回句柄（0 = 失败）。
static InstanceHandle EnsureSharedBrush(unsigned argb) {
    if (g_sharedIndBrush && g_sharedIndColor == argb) return g_sharedIndBrush;
    if (g_sharedIndBrush && SetBrushColorDirect(g_sharedIndBrush, argb)) {
        // 只改这一个对象：所有指向它的指示条同刻变色
        g_sharedIndColor = argb;
        return g_sharedIndBrush;
    }
    InstanceHandle b = NewSolidBrush(argb);
    if (!b) { ResetSharedBrush(); return 0; }
    g_sharedIndBrush = b;
    g_sharedIndColor = argb;
    return b;
}

static bool ClearColorProp(InstanceHandle h, const wchar_t* propName) {
    IVisualTreeService* svc = VtsBase();
    if (!svc || !h) return false;
    unsigned int idx = 0;
    if (!IndexFromChain(h, propName, &idx)) return false;
    return SUCCEEDED(svc->ClearProperty(h, idx));
}

/// 只清除"值等于指定画刷句柄"的那一条属性记录。
///
/// `ClearProperty` 按属性索引清除；`IndexFromChain` 取的是第一条（通常是
/// VisualState 写入的系统值）。撤掉自建画刷时若误清系统值，通知闪烁会直接消失，
/// 所以必须精确匹配值再清。
static bool ClearPropByBrushHandle(InstanceHandle h, const wchar_t* propName,
                                   InstanceHandle brush) {
    IVisualTreeService* svc = VtsBase();
    if (!svc || !h || !brush) return false;
    unsigned int sc = 0, pc = 0;
    PropertyChainSource* src = nullptr;
    PropertyChainValue* pr = nullptr;
    bool ok = false;
    if (SUCCEEDED(svc->GetPropertyValuesChain(h, &sc, &src, &pc, &pr))) {
        for (unsigned int i = 0; i < pc; ++i) {
            if (!pr[i].PropertyName || wcscmp(pr[i].PropertyName, propName) != 0 || !pr[i].Value) continue;
            if ((InstanceHandle)_wtoi64(pr[i].Value) != brush) continue;
            ok = SUCCEEDED(svc->ClearProperty(h, pr[i].Index));
            break;
        }
        for (unsigned int i = 0; i < pc; ++i) {
            SysFreeString(pr[i].Type); SysFreeString(pr[i].DeclaringType);
            SysFreeString(pr[i].ValueType); SysFreeString(pr[i].ItemType);
            SysFreeString(pr[i].Value); SysFreeString(pr[i].PropertyName);
        }
        for (unsigned int i = 0; i < sc; ++i) { SysFreeString(src[i].TargetType); SysFreeString(src[i].Name); }
        if (pr) CoTaskMemFree(pr);
        if (src) CoTaskMemFree(src);
    }
    return ok;
}

// 取某属性链里第一个非空的画刷句柄。
// 选中态的 Fill 有两个 Local 槽：VisualState 写的那个排在前面（优先级更高），
// 因此这里取到的就是系统强调色画刷，而不是我们自己写进去的那个。
static InstanceHandle BrushHandleOfProp(InstanceHandle elem, const wchar_t* propName) {
    IVisualTreeService* svc = VtsBase();
    if (!svc || !elem) return 0;
    unsigned int sc = 0, pc = 0;
    PropertyChainSource* src = nullptr;
    PropertyChainValue* pr = nullptr;
    InstanceHandle out = 0;
    if (SUCCEEDED(svc->GetPropertyValuesChain(elem, &sc, &src, &pc, &pr))) {
        for (unsigned int i = 0; i < pc; ++i) {
            if (pr[i].PropertyName && wcscmp(pr[i].PropertyName, propName) == 0 && pr[i].Value) {
                InstanceHandle cand = (InstanceHandle)_wtoi64(pr[i].Value);
                if (cand) { out = cand; break; }
            }
        }
        for (unsigned int i = 0; i < pc; ++i) {
            SysFreeString(pr[i].Type); SysFreeString(pr[i].DeclaringType);
            SysFreeString(pr[i].ValueType); SysFreeString(pr[i].ItemType);
            SysFreeString(pr[i].Value); SysFreeString(pr[i].PropertyName);
        }
        for (unsigned int i = 0; i < sc; ++i) { SysFreeString(src[i].TargetType); SysFreeString(src[i].Name); }
        if (pr) CoTaskMemFree(pr);
        if (src) CoTaskMemFree(src);
    }
    return out;
}

// 读画刷对象自身的 Color（不是从元素属性链绕）。
static bool ReadColorOfBrush(InstanceHandle brushH, unsigned* outArgb) {
    IVisualTreeService* svc = VtsBase();
    if (!svc || !brushH || !outArgb) return false;
    unsigned int sc = 0, pc = 0;
    PropertyChainSource* src = nullptr;
    PropertyChainValue* pr = nullptr;
    bool ok = false;
    if (SUCCEEDED(svc->GetPropertyValuesChain(brushH, &sc, &src, &pc, &pr))) {
        for (unsigned int i = 0; i < pc; ++i) {
            if (pr[i].PropertyName && wcscmp(pr[i].PropertyName, L"Color") == 0 && pr[i].Value) {
                unsigned a = 0;
                if (ParseColorStr(pr[i].Value, &a)) { *outArgb = a; ok = true; break; }
            }
        }
        for (unsigned int i = 0; i < pc; ++i) {
            SysFreeString(pr[i].Type); SysFreeString(pr[i].DeclaringType);
            SysFreeString(pr[i].ValueType); SysFreeString(pr[i].ItemType);
            SysFreeString(pr[i].Value); SysFreeString(pr[i].PropertyName);
        }
        for (unsigned int i = 0; i < sc; ++i) { SysFreeString(src[i].TargetType); SysFreeString(src[i].Name); }
        if (pr) CoTaskMemFree(pr);
        if (src) CoTaskMemFree(src);
    }
    return ok;
}

// 直接改画刷对象的 Color。
// 为什么必须这么做：选中态下 VisualState 会往 Local 层插一个更高优先级的 Fill 槽，
// SetProperty 写元素的 Fill 永远排在它后面 —— 真机实测 6 条正常态全部生效、
// 唯独 ActualWidth=16 的选中态那条纹丝不动（读回有值、视觉不变）。
// 而画刷对象是共用的，改它自身的 Color 不经过属性优先级，可以穿透。
static bool SetBrushColorDirect(InstanceHandle brushH, unsigned argb) {
    IVisualTreeService* svc = VtsBase();
    if (!svc || !brushH) return false;
    unsigned int idx = 0;
    if (!IndexFromChain(brushH, L"Color", &idx)) return false;
    wchar_t s[16];
    swprintf_s(s, L"#%08X", argb);
    InstanceHandle colorObj = 0;
    BSTR tn = SysAllocString(L"Windows.UI.Color");
    BSTR v = SysAllocString(s);
    HRESULT hr = svc->CreateInstance(tn, v, &colorObj);
    SysFreeString(tn); SysFreeString(v);
    if (FAILED(hr) || !colorObj) return false;
    return SUCCEEDED(svc->SetProperty(brushH, colorObj, idx));
}

static bool SetBrushColorOfProp(InstanceHandle elem, const wchar_t* propName, unsigned argb) {
    InstanceHandle bh = BrushHandleOfProp(elem, propName);
    return bh ? SetBrushColorDirect(bh, argb) : false;
}

// 把某一属性**所有层**引用的画刷都染成同一色。
// 只在"选中态"用：选中态 Fill 有 3 层，属性链首层未必是渲染实际取用的那一层；
// 选中态画刷引用计数为 1，逐层染色无副作用。正常态画刷被数十处共享，禁止用本函数。
static int SetAllBrushColorsOfProp(InstanceHandle elem, const wchar_t* propName, unsigned argb) {
    IVisualTreeService* svc = VtsBase();
    if (!svc) return 0;
    unsigned int sc = 0, pc = 0;
    PropertyChainSource* src = nullptr;
    PropertyChainValue* pr = nullptr;
    int n = 0;
    if (SUCCEEDED(svc->GetPropertyValuesChain(elem, &sc, &src, &pc, &pr))) {
        for (unsigned int i = 0; i < pc; ++i) {
            if (pr[i].PropertyName && wcscmp(pr[i].PropertyName, propName) == 0 && pr[i].Value) {
                InstanceHandle cand = (InstanceHandle)_wtoi64(pr[i].Value);
                if (cand && SetBrushColorDirect(cand, argb)) ++n;
            }
        }
        for (unsigned int i = 0; i < pc; ++i) {
            SysFreeString(pr[i].Type); SysFreeString(pr[i].DeclaringType);
            SysFreeString(pr[i].ValueType); SysFreeString(pr[i].ItemType);
            SysFreeString(pr[i].Value); SysFreeString(pr[i].PropertyName);
        }
        for (unsigned int i = 0; i < sc; ++i) { SysFreeString(src[i].TargetType); SysFreeString(src[i].Name); }
        if (pr) CoTaskMemFree(pr);
        if (src) CoTaskMemFree(src);
    }
    return n;
}

/// 记录某属性链上**每一层**画刷的原始颜色（每个画刷只在第一次见到时记录）。
///
/// 必须在染色写入之前调用。若读到的颜色正好是上一拍我们下发的目标色，
/// 说明这是升级/重连遗留的残留色，绝不能把它当成"原色"记下来——改记系统原色。
static int RecordBrushOrigins(InstanceHandle elem, const wchar_t* propName) {
    IVisualTreeService* svc = VtsBase();
    if (!svc || !elem) return 0;
    unsigned int sc = 0, pc = 0;
    PropertyChainSource* src = nullptr;
    PropertyChainValue* pr = nullptr;
    int n = 0;
    if (SUCCEEDED(svc->GetPropertyValuesChain(elem, &sc, &src, &pc, &pr))) {
        for (unsigned int i = 0; i < pc; ++i) {
            if (pr[i].PropertyName && wcscmp(pr[i].PropertyName, propName) == 0 && pr[i].Value) {
                InstanceHandle cand = (InstanceHandle)_wtoi64(pr[i].Value);
                if (!cand || g_indBrushOrig.count(cand)) continue;
                unsigned c = 0;
                if (!ReadColorOfBrush(cand, &c)) continue;
                if (g_lastIndSelected && c == g_lastIndSelected && g_restore.indSelected)
                    c = g_restore.indSelected;
                else if (g_lastIndNormal && c == g_lastIndNormal && g_restore.indNormal)
                    c = g_restore.indNormal;
                g_indBrushOrig[cand] = c;
                ++n;
            }
        }
        for (unsigned int i = 0; i < pc; ++i) {
            SysFreeString(pr[i].Type); SysFreeString(pr[i].DeclaringType);
            SysFreeString(pr[i].ValueType); SysFreeString(pr[i].ItemType);
            SysFreeString(pr[i].Value); SysFreeString(pr[i].PropertyName);
        }
        for (unsigned int i = 0; i < sc; ++i) { SysFreeString(src[i].TargetType); SysFreeString(src[i].Name); }
        if (pr) CoTaskMemFree(pr);
        if (src) CoTaskMemFree(src);
    }
    return n;
}

/// 把该元素某属性链上**颜色仍是本次下发目标色**的画刷，按"它是哪种染色"写回对应原色。
///
/// 只改颜色命中我们下发色值的层，正常态共享的系统画刷不会被误伤。
static int RestoreTintedLayersOf(InstanceHandle elem, const wchar_t* propName,
                                 unsigned tintNormal, unsigned tintSelected,
                                 unsigned origNormal, unsigned origSelected,
                                 int* outFail = nullptr) {
    IVisualTreeService* svc = VtsBase();
    if (!svc || !elem || (!origNormal && !origSelected)) return 0;
    unsigned int sc = 0, pc = 0;
    PropertyChainSource* src = nullptr;
    PropertyChainValue* pr = nullptr;
    int n = 0;
    if (SUCCEEDED(svc->GetPropertyValuesChain(elem, &sc, &src, &pc, &pr))) {
        for (unsigned int i = 0; i < pc; ++i) {
            if (pr[i].PropertyName && wcscmp(pr[i].PropertyName, propName) == 0 && pr[i].Value) {
                InstanceHandle cand = (InstanceHandle)_wtoi64(pr[i].Value);
                if (!cand) continue;
                unsigned c = 0;
                if (!ReadColorOfBrush(cand, &c)) continue;
                unsigned target = 0;
                if (tintSelected && c == tintSelected) target = origSelected;
                else if (tintNormal && c == tintNormal) target = origNormal;
                if (!target || c == target) continue;
                if (SetBrushColorDirect(cand, target)) ++n;
                else if (outFail) ++*outFail;
            }
        }
        for (unsigned int i = 0; i < pc; ++i) {
            SysFreeString(pr[i].Type); SysFreeString(pr[i].DeclaringType);
            SysFreeString(pr[i].ValueType); SysFreeString(pr[i].ItemType);
            SysFreeString(pr[i].Value); SysFreeString(pr[i].PropertyName);
        }
        for (unsigned int i = 0; i < sc; ++i) { SysFreeString(src[i].TargetType); SysFreeString(src[i].Name); }
        if (pr) CoTaskMemFree(pr);
        if (src) CoTaskMemFree(src);
    }
    return n;
}

// ---------------------------------------------------------------- UI 线程工作

 
 
 
 
 
 
 
 

/// 某元素是否在任务栏应用按钮（`Taskbar.TaskListButton`）的子树里。
///
/// 托盘图标也有自己的悬停背景元素，只按名字染会误伤。祖先表由 Add 事件累积；
/// 调用点（Add 回调与 ApplyColors/Poll）都在 XAML UI 线程，无需额外加锁。
static bool IsTaskListButtonDescendant(InstanceHandle h) {
    for (int depth = 0; depth < 32 && h; ++depth) {
        auto t = g_typeMap.find(h);
        if (t != g_typeMap.end() && t->second == L"Taskbar.TaskListButton") return true;
        auto p = g_parentMap.find(h);
        if (p == g_parentMap.end()) return false;
        h = p->second;
    }
    return false;
}

/// 从任意元素往上找任务栏应用按钮（`Taskbar.TaskListButton`），找不到返回 0。
static InstanceHandle TaskButtonOf(InstanceHandle h) {
    for (int depth = 0; depth < 32 && h; ++depth) {
        auto t = g_typeMap.find(h);
        if (t != g_typeMap.end() && t->second == L"Taskbar.TaskListButton") return h;
        auto p = g_parentMap.find(h);
        if (p == g_parentMap.end()) return 0;
        h = p->second;
    }
    return 0;
}

/// 读一个属性在诊断链里的字符串值（布尔属性形如 "True"/"False"）。
static bool ReadPropText(InstanceHandle h, const wchar_t* propName, std::wstring* out) {
    IVisualTreeService* svc = VtsBase();
    if (!svc || !out) return false;
    unsigned int sc = 0, pc = 0;
    PropertyChainSource* src = nullptr;
    PropertyChainValue* pr = nullptr;
    bool ok = false;
    if (SUCCEEDED(svc->GetPropertyValuesChain(h, &sc, &src, &pc, &pr))) {
        for (unsigned int i = 0; i < pc; ++i) {
            if (pr[i].PropertyName && wcscmp(pr[i].PropertyName, propName) == 0 && pr[i].Value) {
                *out = pr[i].Value;
                ok = true;
                break;
            }
        }
        for (unsigned int i = 0; i < pc; ++i) {
            SysFreeString(pr[i].Type); SysFreeString(pr[i].DeclaringType);
            SysFreeString(pr[i].ValueType); SysFreeString(pr[i].ItemType);
            SysFreeString(pr[i].Value); SysFreeString(pr[i].PropertyName);
        }
        for (unsigned int i = 0; i < sc; ++i) { SysFreeString(src[i].TargetType); SysFreeString(src[i].Name); }
        if (pr) CoTaskMemFree(pr);
        if (src) CoTaskMemFree(src);
    }
    return ok;
}

/// 读一个布尔属性。读不到（属性不在链上）时返回 false。
static bool ReadBoolProp(InstanceHandle h, const wchar_t* propName, bool* out) {
    std::wstring text;
    if (!ReadPropText(h, propName, &text) || text.empty()) return false;
    if (_wcsicmp(text.c_str(), L"True") == 0 || text == L"1") { *out = true; return true; }
    if (_wcsicmp(text.c_str(), L"False") == 0 || text == L"0") { *out = false; return true; }
    return false;
}

/// 从 BackgroundElement 往上找任务栏应用按钮，读它的三种视觉状态。
///
/// `Taskbar.TaskListButton` 暴露 `IsPointerOver` / `IsActive` /
/// `IsRequestingAttention`，分别对应 CTM 的「背景热点 / 背景选中 / 背景通知」。
/// 三个都读不到时返回 false，调用方退回旧的"画刷 alpha 判悬停"逻辑。
static bool TaskButtonState(InstanceHandle bg, bool* hover, bool* active, bool* attention) {
    InstanceHandle btn = 0;
    for (int depth = 0; depth < 32 && bg; ++depth) {
        auto t = g_typeMap.find(bg);
        if (t != g_typeMap.end() && t->second == L"Taskbar.TaskListButton") { btn = bg; break; }
        auto p = g_parentMap.find(bg);
        if (p == g_parentMap.end()) break;
        bg = p->second;
    }
    if (!btn) return false;
    bool h = false, a = false, r = false;
    const bool okH = ReadBoolProp(btn, L"IsPointerOver", &h);
    const bool okA = ReadBoolProp(btn, L"IsActive", &a);
    const bool okR = ReadBoolProp(btn, L"IsRequestingAttention", &r);
    if (!okH && !okA && !okR) return false;
    *hover = h;
    *active = a;
    *attention = r;
    return true;
}

/// 取某属性链上所有画刷句柄（去重）。
static void BrushHandlesOfProp(InstanceHandle elem, const wchar_t* propName,
                               std::vector<InstanceHandle>* out) {
    IVisualTreeService* svc = VtsBase();
    if (!svc || !elem || !out) return;
    unsigned int sc = 0, pc = 0;
    PropertyChainSource* src = nullptr;
    PropertyChainValue* pr = nullptr;
    if (SUCCEEDED(svc->GetPropertyValuesChain(elem, &sc, &src, &pc, &pr))) {
        for (unsigned int i = 0; i < pc; ++i) {
            if (!pr[i].PropertyName || wcscmp(pr[i].PropertyName, propName) != 0 || !pr[i].Value) continue;
            InstanceHandle cand = (InstanceHandle)_wtoi64(pr[i].Value);
            if (!cand) continue;
            bool dup = false;
            for (InstanceHandle x : *out) if (x == cand) { dup = true; break; }
            if (!dup) out->push_back(cand);
        }
        for (unsigned int i = 0; i < pc; ++i) {
            SysFreeString(pr[i].Type); SysFreeString(pr[i].DeclaringType);
            SysFreeString(pr[i].ValueType); SysFreeString(pr[i].ItemType);
            SysFreeString(pr[i].Value); SysFreeString(pr[i].PropertyName);
        }
        for (unsigned int i = 0; i < sc; ++i) { SysFreeString(src[i].TargetType); SysFreeString(src[i].Name); }
        if (pr) CoTaskMemFree(pr);
        if (src) CoTaskMemFree(src);
    }
}

/// 判定一个任务栏按钮背景元素当前处于"悬停"还是"通知"。
///
/// 系统并没有可读的 `IsPointerOver` / `IsRequestingAttention` 属性（真机取证确认），
/// 但它在进入状态时会给 `Background` 换上一支临时画刷，且画刷颜色可读：
///   - 悬停 / 按下：灰度（纯白或纯黑），如 #80FFFFFF、#B3FFFFFF
///   - 通知闪烁：带强调色，RGB 三分量不相等，如 #FFE9AFAA
/// 元素自己的画刷（`g_ownBg`）必须排除，否则会把自己当成系统状态。
/// 任务栏"请求关注"的闪烁底色是琥珀/橙色；悬停、选中、按下都是中性灰或浅色。
/// 只按颜色本身判断，绝不按画刷对象缓存——系统会在不同状态间复用同一支画刷，
/// 按对象缓存会把"选中/按下"永久误记成"通知"（验收第 2、3 条）。
static bool LooksLikeAttentionColor(const ABI::Windows::UI::Color& c) {
    // 暖红/橙（Win11 请求关注的红底）且红色明显压过绿蓝；中性灰、强调蓝都不满足。
    return c.R >= 120 && (int)c.R > (int)c.G + 30 && (int)c.R > (int)c.B + 30;
}

/// 刚看到通知色的元素，在随后极短时间里继续算通知：
/// 系统换画刷/动画过零的那一两帧不会掉回"选中"色（验收第 1 条）。
static void ClassifyIconBg(InstanceHandle h, bool* hover, bool* attention) {
    if (hover) *hover = false;
    if (attention) *attention = false;
    if (!g_diag) return;
    // 悬停/通知高亮是 Storyboard 驱动的，属性链里读不到；
    // 这里读元素**当前生效**的 Background 画刷（真实 WinRT 对象）。
    Microsoft::WRL::ComPtr<IInspectable> insp;
    if (FAILED(g_diag->GetIInspectableFromHandle(h, &insp)) || !insp) return;
    Microsoft::WRL::ComPtr<ABI::Windows::UI::Xaml::Controls::IBorder> border;
    if (FAILED(insp.As(&border)) || !border) return;
    Microsoft::WRL::ComPtr<ABI::Windows::UI::Xaml::Media::IBrush> bg;
    if (FAILED(border->get_Background(&bg)) || !bg) return;
    Microsoft::WRL::ComPtr<ABI::Windows::UI::Xaml::Media::ISolidColorBrush> brush;
    if (FAILED(bg.As(&brush)) || !brush) return;
    ABI::Windows::UI::Color c{};
    if (FAILED(brush->get_Color(&c))) return;

    const ULONGLONG now = GetTickCount64();
    const bool orange = (c.A != 0) && LooksLikeAttentionColor(c);

    // 取证辅助：系统画刷的 RGB（忽略 alpha，避免闪烁时每帧刷屏）变化时记一行。
    static std::map<InstanceHandle, unsigned> lastRgb;
    static int colorLogBudget = 160;
    const unsigned rgb = ((unsigned)c.R << 16) | ((unsigned)c.G << 8) | c.B;
    auto lr = lastRgb.find(h);
    if (lr == lastRgb.end() || lr->second != rgb) {
        lastRgb[h] = rgb;
        if (colorLogBudget > 0) {
            --colorLogBudget;
            LogW(L"[BgColor] h=0x%llX argb=%08X at=%d",
                 (unsigned long long)h,
                 ((unsigned)c.A << 24) | rgb, (int)orange);
        }
    }

    if (orange) g_attnSeenTick[h] = now;

    // 取证辅助：记录系统"选中"底色画刷的 ARGB（静态，不随通知闪烁变化），
    // 以及"通知"静态红底达到的最高 alpha，用来把默认透明度对齐系统原生值。
    InstanceHandle btn = TaskButtonOf(h);
    const bool selNow = btn && g_selButtons.count(btn) > 0;
    const bool hvNow = btn && g_hoverButtons.count(btn) > 0;
    const unsigned argb = ((unsigned)c.A << 24) | rgb;
    if (selNow && !orange) {
        static std::map<InstanceHandle, unsigned> lastSelArgb;
        static int selLogBudget = 40;
        auto it = lastSelArgb.find(h);
        if ((it == lastSelArgb.end() || it->second != argb) && selLogBudget > 0) {
            --selLogBudget;
            lastSelArgb[h] = argb;
            LogW(L"[BgAlpha] h=0x%llX argb=%08X sel=1 hv=%d at=0",
                 (unsigned long long)h, argb, (int)hvNow);
        }
    }
    if (orange) {
        static std::map<InstanceHandle, unsigned> attnMax;
        static int attnLogBudget = 20;
        auto it = attnMax.find(h);
        if ((it == attnMax.end() || c.A > it->second) && c.A >= 0xF0 &&
            attnLogBudget > 0) {
            --attnLogBudget;
            attnMax[h] = c.A;
            LogW(L"[BgAlpha] h=0x%llX argb=%08X sel=%d hv=%d at=1",
                 (unsigned long long)h, argb, (int)selNow, (int)hvNow);
        }
    }

    if (orange) {
        if (attention) *attention = true;
        return;
    }
    // 全透明或刚切换到别的画刷：沿用极短的通知余温，避免闪烁节奏中断。
    auto seen = g_attnSeenTick.find(h);
    if (seen != g_attnSeenTick.end() && now - seen->second < 300) {
        if (attention) *attention = true;
        return;
    }
    if (c.A == 0) return;
    if (c.R == c.G && c.G == c.B) {
        if (hover) *hover = true;
    }
    // 非橙色、非中性（选中的强调色/按下态）只可能是选中或按下，绝不当作通知。
}

/// 当前元素应使用的背景色（alpha 已由宿主算好）。0 = 这一态不染。
///
/// **旧回退实现，当前没有调用点**；四态优先级以 `ComputePlateTargets` 为准。
/// 保留它只是为了记住"读不到扩展四色时只补悬停色"的兜底思路，不要把它接回主路径。
///
/// 读不到四态属性时返回悬停色：调用方必须退回旧行为（只补系统已点亮的画刷），
/// 绝不能新建画刷，否则所有按钮会常亮。
static unsigned DesiredIconBg(InstanceHandle h, bool* haveState) {
    if (haveState) *haveState = false;
    if (!g_ipc) return 0;
    const unsigned hover = g_ipc->reserved[4];
    if (!ExtReady()) return hover;
    bool hv = false, ac = false, at = false;
    if (!TaskButtonState(h, &hv, &ac, &at)) return hover;
    if (haveState) *haveState = true;
    const ShadeBarIpcExt ext = *g_ipcExt;
    return at ? ext.attentionBg : ac ? ext.selectedBg : hv ? hover : ext.defaultBg;
}

/// 只给系统当前实际显示（alpha != 0）的背景画刷补色，并记录原色。
///
/// 这是"读不到状态"时的安全回退：不新建画刷、不碰全透明共享画刷。
static void TintVisibleBgBrushes(InstanceHandle h, unsigned want,
                                 std::set<InstanceHandle>* seen, int* wrote) {
    if (!want || (want >> 24) == 0) return;
    std::vector<InstanceHandle> brushes;
    BrushHandlesOfProp(h, L"Background", &brushes);
    for (InstanceHandle bh : brushes) {
        unsigned c = 0;
        if (!ReadColorOfBrush(bh, &c)) continue;
        if ((c >> 24) == 0) continue;          // 全透明 = 当前不是这一态的可见层
        if (g_hoverLogBudget > 0) {
            --g_hoverLogBudget;
            LogW(L"[BgDiag] el=0x%llX brush=0x%llX color=%08X want=%08X",
                 (unsigned long long)h, (unsigned long long)bh, c, want);
        }
        if (!g_hoverBrushOrig.count(bh)) g_hoverBrushOrig[bh] = c;
        if (seen) seen->insert(bh);
        if (c != want && SetBrushColorDirect(bh, want)) {
            if (wrote) ++*wrote;
        }
    }
}

// ---------------------------------------------------------------- 图标底色自有图层
//
// 为什么不再改系统元素：悬停/通知高亮由 Storyboard 持续写 BackgroundElement，
// 优先级高于普通属性写入，改系统画刷也会被动画覆盖。实测只有"默认"能稳定生效。
// 因此把系统高亮块整体隐藏，在它下面插一个有圆角的 Border 作为我们自己的底色层，
// 四态颜色、边框、0% 透明都由这一层负责，系统动画再也盖不住。

struct IconPlate {
    InstanceHandle parent = 0;
    Microsoft::WRL::ComPtr<ABI::Windows::UI::Xaml::Controls::IBorder> border;
    Microsoft::WRL::ComPtr<ABI::Windows::UI::Xaml::IUIElement> ui;
    Microsoft::WRL::ComPtr<ABI::Windows::UI::Xaml::IUIElement> sysUi;
    Microsoft::WRL::ComPtr<ABI::Windows::UI::Xaml::Media::ISolidColorBrush> bg;
    Microsoft::WRL::ComPtr<ABI::Windows::UI::Xaml::Media::ISolidColorBrush> stroke;
    Microsoft::WRL::ComPtr<ABI::Windows::UI::Xaml::Media::ISolidColorBrush> sysBrush;
    unsigned sysOrig = 0;
    // 屏幕上"现在"是什么颜色（含 alpha）。用它判断"目标有没有变"。
    unsigned shownBg = 0;
    unsigned shownStroke = 0;
    // 悬停/选中的过渡：颜色一次设好，只动 Opacity（XAML 独立动画，动画线程插值）。
    Microsoft::WRL::ComPtr<ABI::Windows::UI::Xaml::Media::Animation::IStoryboard> fadeSb;
    Microsoft::WRL::ComPtr<ABI::Windows::UI::Xaml::Media::Animation::IDoubleAnimation> fadeAnim;
    Microsoft::WRL::ComPtr<ABI::Windows::UI::Xaml::Media::Animation::ITimeline> fadeTimeline;
    // 已经下达的 Opacity 目标；-1 表示"没在过渡"（刚被通知脉动接管或刚停）。
    double targetOp = 0.0;
    // 上次校验"图层还在不在面板里"的时间：这个校验要遍历 children，不能每次悬停都做。
    ULONGLONG checkedAt = 0;
    // 已下发的动画时长（100ns）：相同就不重复写属性。
    INT64 lastDurTicks = -1;
    // 这轮闪烁的起始时刻（0 = 没在闪）。用来在"闪够次数"后收尾。
    ULONGLONG pulseStart = 0;
    // 布局取证（见 LogPlateGeom）：系统块的矩形必须在折叠它之前量，我们层的矩形
    // 只能等布局跑完再量，所以分两处填、最后一次性打出来。
    bool geomLogged = false;
    bool geomValid = false;
    int  geomTries = 0;
    double geomSysX = 0, geomSysY = 0, geomSysW = 0, geomSysH = 0;   // 相对父容器
    double geomParentW = 0, geomParentH = 0;
    double geomSysMargin[4] = {0, 0, 0, 0};   // 左 上 右 下
    double geomSysPad[4] = {0, 0, 0, 0};
    double geomCorner = 0;
    int    geomSysAlignH = -1, geomSysAlignV = -1;
    // 布局盒：系统块的原始外边距与边框厚度。边框开 / 关时外层差 1px：
    //   - 关：外层缩进系统边框厚度，背景可见面积 = 系统 38×38；
    //   - 开：外层回到系统布局盒 40×40，1px 边框占外侧，背景仍是 38×38。
    ABI::Windows::UI::Xaml::Thickness baseMargin{};
    ABI::Windows::UI::Xaml::Thickness systemStroke{};
    int appliedBorderOn = -1;   // 上次按哪种边框状态算过 margin（-1 = 还没算）
};
static std::map<InstanceHandle, IconPlate> g_plates;

static ABI::Windows::UI::Color ToWinrtColor(unsigned argb) {
    ABI::Windows::UI::Color c{};
    c.A = (BYTE)(argb >> 24);
    c.R = (BYTE)(argb >> 16);
    c.G = (BYTE)(argb >> 8);
    c.B = (BYTE)argb;
    return c;
}

static bool NewWinrtBrush(unsigned argb,
                          ABI::Windows::UI::Xaml::Media::ISolidColorBrush** out) {
    Microsoft::WRL::ComPtr<IInspectable> insp;
    Microsoft::WRL::Wrappers::HStringReference cls(L"Windows.UI.Xaml.Media.SolidColorBrush");
    if (FAILED(RoActivateInstance(cls.Get(), &insp)) || !insp) return false;
    Microsoft::WRL::ComPtr<ABI::Windows::UI::Xaml::Media::ISolidColorBrush> brush;
    if (FAILED(insp.As(&brush)) || !brush) return false;
    if (FAILED(brush->put_Color(ToWinrtColor(argb)))) return false;
    *out = brush.Detach();
    return true;
}

// ---------------------------------------------------------------- 悬停过渡（XAML 原生动效）
//
// 走过两条弯路，都记在这里，别再回头：
//   ① 软件补间 110/140 ms —— 验收"太慢"；
//   ② 软件补间 70/55 ms + 抢占 + 可唤醒等待 —— 验收"还是卡顿"。
// 根因不是参数：每帧一次跨 ABI 的 `put_Color` 会触发依赖属性变更与重绘，帧还要走
// "主循环线程 → PostToUi → UI 线程"两跳，任务栏一忙就掉帧；explorer 按 vsync 出帧，
// 手写补间也对不齐。系统原版顺滑，是因为它的过渡由 XAML 动画线程插值。
//
// 现在的做法与系统同源：**颜色一次设到位，过渡只动 `Opacity`**。
// `DoubleAnimation` 动 Opacity 属于**独立动画**，在动画线程上插值，不占 UI 线程、
// 不产生逐帧属性写。UI 线程只在状态变化时 `Begin()` 一次。
//
// 与通知脉动的分工：两者都写 Opacity，不能同时动。进通知先 `Stop()` 交出控制权，
// 退出通知后由过渡从"当前值"接着走（`From` 传 null，故中途反向也不会跳）。
static const INT64 kFadeInTicks = 70 * 10000;   // 70 ms：进入
static const INT64 kFadeOutTicks = 50 * 10000;  // 50 ms：离开（比进入快，扫过不拖尾）
static const INT64 kFadeYieldTicks = 25 * 10000; // 25 ms：被新图标抢占时的收尾

/// 写一层颜色，并记住"屏幕上现在是什么颜色"（下一拍比较是否需要重写）。
static void ApplyPlateColors(IconPlate& p, unsigned bg, unsigned stroke) {
    if (p.bg) p.bg->put_Color(ToWinrtColor(bg));
    if (p.stroke) p.stroke->put_Color(ToWinrtColor(stroke));
    p.shownBg = bg;
    p.shownStroke = stroke;
}

/// double → IReference<double>：WinRT 的 DoubleAnimation.From/To 只收引用类型。
static ABI::Windows::Foundation::IReference<double>* DoubleRef(double v) {
    static Microsoft::WRL::ComPtr<ABI::Windows::Foundation::IPropertyValueStatics> pv;
    static Microsoft::WRL::ComPtr<ABI::Windows::Foundation::IReference<double>> ref0, refLow, ref1;
    if (!pv) {
        if (FAILED(RoGetActivationFactory(
                Microsoft::WRL::Wrappers::HStringReference(
                    L"Windows.Foundation.PropertyValue").Get(),
                IID_PPV_ARGS(&pv))) ||
            !pv) {
            return nullptr;
        }
        // 这个 SDK 的 CreateDouble 出参是 IInspectable**，再 QI 成 IReference<double>。
        // 过渡只用 0/1；通知闪烁的低端用 0.3。三个值预建，事件路径上不再创建对象。
        Microsoft::WRL::ComPtr<IInspectable> i0, iLow, i1;
        if (FAILED(pv->CreateDouble(0.0, &i0)) || FAILED(pv->CreateDouble(0.3, &iLow)) ||
            FAILED(pv->CreateDouble(1.0, &i1))) {
            return nullptr;
        }
        if (FAILED(i0.As(&ref0)) || FAILED(iLow.As(&refLow)) || FAILED(i1.As(&ref1))) {
            return nullptr;
        }
    }
    if (v >= 1.0) return ref1.Get();
    if (v <= 0.0) return ref0.Get();
    return refLow.Get();
}

/// 懒创建"只动 Opacity"的 Storyboard。失败返回 false，调用方回退成直落。
static bool EnsureFadeObjects(IconPlate& p) {
    if (p.fadeSb && p.fadeAnim && p.fadeTimeline) return true;
    if (!p.ui) return false;
    using Microsoft::WRL::Wrappers::HStringReference;
    namespace Anim = ABI::Windows::UI::Xaml::Media::Animation;

    HStringReference sbCls(L"Windows.UI.Xaml.Media.Animation.Storyboard");
    HStringReference animCls(L"Windows.UI.Xaml.Media.Animation.DoubleAnimation");
    Microsoft::WRL::ComPtr<IInspectable> sbInsp, animInsp;
    if (FAILED(RoActivateInstance(sbCls.Get(), &sbInsp)) || !sbInsp) return false;
    if (FAILED(RoActivateInstance(animCls.Get(), &animInsp)) || !animInsp) return false;
    if (FAILED(sbInsp.As(&p.fadeSb)) || FAILED(animInsp.As(&p.fadeAnim))) return false;
    // Duration / EasingFunction 挂在 ITimeline 上，不在 IDoubleAnimation 上。
    if (FAILED(animInsp.As(&p.fadeTimeline)) || !p.fadeTimeline) return false;

    // SetTarget 吃 ITimeline，Storyboard.Children 吃 Timeline（运行时类），两个都要。
    Microsoft::WRL::ComPtr<Anim::ITimeline> animItl;
    if (FAILED(animInsp.As(&animItl))) return false;
    Microsoft::WRL::ComPtr<Anim::IStoryboardStatics> statics;
    if (FAILED(RoGetActivationFactory(sbCls.Get(), IID_PPV_ARGS(&statics))) || !statics) {
        return false;
    }
    Microsoft::WRL::ComPtr<ABI::Windows::UI::Xaml::IDependencyObject> target;
    if (FAILED(p.ui.As(&target)) || !target) return false;
    if (FAILED(statics->SetTarget(animItl.Get(), target.Get()))) return false;
    if (FAILED(statics->SetTargetProperty(animItl.Get(),
                                          HStringReference(L"Opacity").Get()))) {
        return false;
    }

    // 缓出三次曲线：前段比二次更急（20 ms 就到一半亮度），尾段更软。
    // 用户反馈"轻微不跟手"，加速前段是最直接的改法，又不至于变成硬切。
    Microsoft::WRL::ComPtr<IInspectable> easeInsp;
    if (SUCCEEDED(RoActivateInstance(
            HStringReference(L"Windows.UI.Xaml.Media.Animation.CubicEase").Get(),
            &easeInsp)) &&
        easeInsp) {
        Microsoft::WRL::ComPtr<Anim::IEasingFunctionBase> easeBase;
        if (SUCCEEDED(easeInsp.As(&easeBase)) && easeBase) {
            easeBase->put_EasingMode(Anim::EasingMode_EaseOut);
            p.fadeAnim->put_EasingFunction(easeBase.Get());
        }
    }

    // From 保持 null：动画从"当前实际值"接着走，快速扫过时反向也不会跳。
    // 只设一次——它是持续属性，不需要每次过渡都重写。
    p.fadeAnim->put_From(nullptr);

    Microsoft::WRL::ComPtr<
        ABI::Windows::Foundation::Collections::IVector<Anim::Timeline*>> kids;
    if (FAILED(p.fadeSb->get_Children(&kids)) || !kids) return false;
    // 特化后的 Append 参数被 AggregateType 映射成 ITimeline*。
    if (FAILED(kids->Append(animItl.Get()))) return false;
    return true;
}

/// 把这一层的 Opacity 过渡到 `target`（0~1）。`durTicks` 为 0 时按进入/离开默认时长。
static void FadePlateTo(IconPlate& p, double target, INT64 durTicks = 0) {
    // 抢占会传一个更短的时长，此时即使目标相同也要重新 Begin。
    if (!p.ui || (target == p.targetOp && durTicks == 0)) return;
    if (!EnsureFadeObjects(p)) {
        // 兜底：动画对象建不出来就直落，至少颜色与状态是对的。
        p.ui->put_Opacity(target);
        p.targetOp = target;
        return;
    }
    auto* toRef = DoubleRef(target);
    if (!toRef) {
        p.ui->put_Opacity(target);
        p.targetOp = target;
        return;
    }
    const INT64 wantDur = durTicks ? durTicks
                         : (target > 0.0 ? kFadeInTicks : kFadeOutTicks);
    p.fadeAnim->put_To(toRef);
    // 时长只在变化时写：属性写也是跨 ABI 调用，扫过时每次都写就是白给的开销。
    if (wantDur != p.lastDurTicks) {
        ABI::Windows::UI::Xaml::Duration dur{};
        dur.TimeSpan.Duration = wantDur;
        dur.Type = ABI::Windows::UI::Xaml::DurationType_TimeSpan;
        p.fadeTimeline->put_Duration(dur);
        p.lastDurTicks = wantDur;
    }
    p.fadeSb->Begin();
    // 保险：Begin 之后再写一次本地值。动画正常时它被动画值覆盖（视觉仍是渐变）；
    // 万一动画没跑（元素未渲染 / 被系统策略禁用），本地值保证状态正确，不会"看不见"。
    p.ui->put_Opacity(target);
    p.targetOp = target;
}

/// 交还 Opacity 控制权（通知脉动要用）。动画值优先于本地值，必须先停。
static void StopPlateFade(IconPlate& p) {
    // 先把本地值顶到 1：Stop 会让 Opacity 回到本地值，原来是 0 的话会闪一下再被脉动写回。
    if (p.ui) p.ui->put_Opacity(1.0);
    if (p.fadeSb) p.fadeSb->Stop();
    p.targetOp = -1.0;
}

/// 快速扫过时只让"最后进入的那个"亮：上一个悬停图层若正在淡出，压到 25 ms 收干净。
///
/// 只处理这一个（O(1)）。早先是遍历全部图层，两个毛病：① 每进一个图标就要对十几个图层
/// 发 XAML 调用，扫过去就是几百次，肉眼可见地卡；② 会把**选中/通知**的图层也按下去
/// （它们的 targetOp 不是 0，被强行淡出后要等下一次全量扫描才亮回来，表现为"选中闪一下"）。
static void YieldPrevHover(InstanceHandle newBg) {
    if (g_lastHoverBg && g_lastHoverBg != newBg) {
        auto it = g_plates.find(g_lastHoverBg);
        // targetOp == 0：它已经在往"不可见"走，可以安全地加速；选中/通知不会命中。
        if (it != g_plates.end() && it->second.targetOp == 0.0) {
            FadePlateTo(it->second, 0.0, kFadeYieldTicks);
        }
    }
    g_lastHoverBg = newBg;
}

static void RemovePlate(InstanceHandle bgH) {
    auto it = g_plates.find(bgH);
    if (it == g_plates.end()) return;
    IconPlate& p = it->second;
    StopPlateFade(p);
    // 还原系统高亮块和它的画刷原色。
    if (p.sysUi) {
        p.sysUi->put_Visibility(ABI::Windows::UI::Xaml::Visibility_Visible);
        p.sysUi->put_Opacity(1.0);
    }
    if (p.sysBrush) p.sysBrush->put_Color(ToWinrtColor(p.sysOrig));
    // 从父面板里移除我们插进去的 Border。
    if (p.parent && p.ui) {
        Microsoft::WRL::ComPtr<IInspectable> pinsp;
        if (SUCCEEDED(g_diag->GetIInspectableFromHandle(p.parent, &pinsp)) && pinsp) {
            Microsoft::WRL::ComPtr<ABI::Windows::UI::Xaml::Controls::IPanel> panel;
            if (SUCCEEDED(pinsp.As(&panel)) && panel) {
                Microsoft::WRL::ComPtr<ABI::Windows::Foundation::Collections::
                    __FIVector_1_Windows__CUI__CXaml__CUIElement_t> kids;
                if (SUCCEEDED(panel->get_Children(&kids)) && kids) {
                    unsigned index = 0;
                    boolean found = FALSE;
                    if (SUCCEEDED(kids->IndexOf(p.ui.Get(), &index, &found)) && found) {
                        kids->RemoveAt(index);
                    }
                }
            }
        }
    }
    g_plates.erase(it);
}

static void RemoveAllPlates() {
    std::vector<InstanceHandle> keys;
    keys.reserve(g_plates.size());
    for (const auto& kv : g_plates) keys.push_back(kv.first);
    for (InstanceHandle h : keys) RemovePlate(h);
}

/// 长度格式化成日志短串：NaN 打成 auto，极大值打成 inf。
static void FmtLen(double v, wchar_t* out, size_t n) {
    if (v != v) {
        wcscpy_s(out, n, L"auto");
    } else if (v > 1e8) {
        wcscpy_s(out, n, L"inf");
    } else {
        swprintf_s(out, n, L"%.1f", v);
    }
}

/// 量一个元素相对参照元素的实际布局矩形（必须在 UI 线程调用）。
///
/// `ActualWidth/Height` 只说"元素多大"，说不出"它落在父容器的哪个位置"。两边的
/// 尺寸一样、位置偏一格，视觉上同样是"错位"。所以取证要用 TransformToVisual 把
/// 矩形换算到同一个坐标系里再比。
static bool BoundsInParent(ABI::Windows::UI::Xaml::IFrameworkElement* e,
                          ABI::Windows::UI::Xaml::IFrameworkElement* rel,
                          ABI::Windows::Foundation::Rect* out) {
    if (!e || !rel || !out) return false;
    double w = 0.0, h = 0.0;
    if (FAILED(e->get_ActualWidth(&w)) || FAILED(e->get_ActualHeight(&h))) return false;
    // ABI 里 IFrameworkElement 与 IUIElement 之间没有继承关系（运行时才支持查询），
    // 所以要做一次 QueryInterface 才能调 TransformToVisual。
    Microsoft::WRL::ComPtr<ABI::Windows::UI::Xaml::IUIElement> self, other;
    if (FAILED(e->QueryInterface(IID_PPV_ARGS(&self))) || !self) return false;
    if (FAILED(rel->QueryInterface(IID_PPV_ARGS(&other))) || !other) return false;
    ABI::Windows::Foundation::Rect local{};
    local.Width = (FLOAT)w;
    local.Height = (FLOAT)h;
    Microsoft::WRL::ComPtr<ABI::Windows::UI::Xaml::Media::IGeneralTransform> tr;
    if (FAILED(self->TransformToVisual(other.Get(), &tr)) || !tr) return false;
    return SUCCEEDED(tr->TransformBounds(local, out));
}

/// 把"系统块 vs 自建层"的布局矩形打成一行（每个图标一次）。
static void LogPlateGeom(IconPlate& p, InstanceHandle bgH, double ourX, double ourY,
                         double ourW, double ourH, double ourMargin[4], int ourAlignH,
                         int ourAlignV) {
    if (p.geomLogged) return;
    p.geomLogged = true;
    static int budget = 24;
    if (budget <= 0) return;
    --budget;
    auto tn = g_typeMap.find(p.parent);
    const wchar_t* pt = (tn != g_typeMap.end()) ? tn->second.c_str() : L"?";
    auto nn = g_nameMap.find(p.parent);
    const wchar_t* pn = (nn != g_nameMap.end()) ? nn->second.c_str() : L"";
    LogW(L"[Geom] bg=0x%llX parent=%s/%s %.0fx%.0f", (unsigned long long)bgH, pt, pn,
         p.geomParentW, p.geomParentH);
    LogW(L"[Geom]   sys  rect=(%.1f,%.1f) %.1fx%.1f margin=%.1f,%.1f,%.1f,%.1f pad=%.1f,%.1f,%.1f,%.1f corner=%.1f align=%d/%d",
         p.geomSysX, p.geomSysY, p.geomSysW, p.geomSysH, p.geomSysMargin[0],
         p.geomSysMargin[1], p.geomSysMargin[2], p.geomSysMargin[3], p.geomSysPad[0],
         p.geomSysPad[1], p.geomSysPad[2], p.geomSysPad[3], p.geomCorner,
         p.geomSysAlignH, p.geomSysAlignV);
    LogW(L"[Geom]   ours rect=(%.1f,%.1f) %.1fx%.1f margin=%.1f,%.1f,%.1f,%.1f align=%d/%d border=%d",
         ourX, ourY, ourW, ourH, ourMargin[0], ourMargin[1], ourMargin[2], ourMargin[3],
         ourAlignH, ourAlignV, p.appliedBorderOn);
    LogW(L"[Geom]   delta w=%+.1f h=%+.1f x=%+.1f y=%+.1f",
         ourW - p.geomSysW, ourH - p.geomSysH, ourX - p.geomSysX, ourY - p.geomSysY);
}

/// 把系统高亮块的盒模型**整套**抄给自建层。
///
/// 只抄 `Margin` + 强制 `Stretch` 是不够的（v1.11 及以前就是这么做的）：系统块如果是
/// `HorizontalAlignment=Center`、带了固定 `Width/Height` 或 `Min/Max`，Stretch 就会撑满
/// 整格，视觉上就是"我们的背景比系统大一圈"（2026-12-07 反馈）。
/// 这里把宽高、最小/最大、对齐、内边距、圆角全部照抄，让两者的布局输入完全一致。
static void CopyBoxModel(ABI::Windows::UI::Xaml::IFrameworkElement* src,
                         ABI::Windows::UI::Xaml::IFrameworkElement* dst,
                         ABI::Windows::UI::Xaml::Controls::IBorder* srcBorder,
                         ABI::Windows::UI::Xaml::Controls::IBorder* dstBorder) {
    if (!src || !dst) return;
    double v = 0.0;
    // NaN 表示 Auto，原样抄过来，不能换成 0（0 会变成"尺寸为零"）。
    if (SUCCEEDED(src->get_Width(&v))) dst->put_Width(v);
    if (SUCCEEDED(src->get_Height(&v))) dst->put_Height(v);
    if (SUCCEEDED(src->get_MinWidth(&v))) dst->put_MinWidth(v);
    if (SUCCEEDED(src->get_MinHeight(&v))) dst->put_MinHeight(v);
    if (SUCCEEDED(src->get_MaxWidth(&v))) dst->put_MaxWidth(v);
    if (SUCCEEDED(src->get_MaxHeight(&v))) dst->put_MaxHeight(v);

    ABI::Windows::UI::Xaml::HorizontalAlignment ha =
        ABI::Windows::UI::Xaml::HorizontalAlignment_Stretch;
    if (SUCCEEDED(src->get_HorizontalAlignment(&ha))) dst->put_HorizontalAlignment(ha);
    ABI::Windows::UI::Xaml::VerticalAlignment va = ABI::Windows::UI::Xaml::VerticalAlignment_Stretch;
    if (SUCCEEDED(src->get_VerticalAlignment(&va))) dst->put_VerticalAlignment(va);

    ABI::Windows::UI::Xaml::Thickness t{};
    if (SUCCEEDED(src->get_Margin(&t))) dst->put_Margin(t);

    if (srcBorder && dstBorder) {
        // **视觉面积对齐（2026-12-07 验收）**：系统背景块的 BorderThickness 是 1px，
        // 它的 Background 只画边框内侧，所以肉眼看到的块比布局盒小 2px；
        // 我们这一层没有边框，背景会铺满整个布局盒，于是"总是比系统大一圈"。
        // 像素实测：同一按钮、同一状态，系统 38px 高、我们 40px 高，四边各差 1px。
        // 把这份边框厚度折算成外边距，视觉面积才和系统一致。
        ABI::Windows::UI::Xaml::Thickness bt{};
        if (SUCCEEDED(srcBorder->get_BorderThickness(&bt))) {
            ABI::Windows::UI::Xaml::Thickness m{};
            if (SUCCEEDED(dst->get_Margin(&m))) {
                m.Left += bt.Left;
                m.Top += bt.Top;
                m.Right += bt.Right;
                m.Bottom += bt.Bottom;
                dst->put_Margin(m);
            }
        }
        // Border 的 Padding 对外层尺寸没有直接影响，但会影响我们画的内描边位置，
        // 一起抄保证圆角/描边落在与系统相同的像素上。
        if (SUCCEEDED(srcBorder->get_Padding(&t))) dstBorder->put_Padding(t);
        ABI::Windows::UI::Xaml::CornerRadius cr{};
        if (SUCCEEDED(srcBorder->get_CornerRadius(&cr))) dstBorder->put_CornerRadius(cr);
    }

    // 关键兜底：系统块如果不是 Stretch（例如居中 + 由图标内容撑开），它抄过来的
    // Width/Height 是 Auto，而我们这一层没有子元素，Auto 会算成 0（背景直接消失）。
    // 这时改用系统块**当前的实测尺寸**。必须在折叠系统块之前读——Collapsed 之后
    // ActualWidth 会变成 0。
    ABI::Windows::UI::Xaml::HorizontalAlignment hAlign =
        ABI::Windows::UI::Xaml::HorizontalAlignment_Stretch;
    ABI::Windows::UI::Xaml::VerticalAlignment vAlign =
        ABI::Windows::UI::Xaml::VerticalAlignment_Stretch;
    (void)src->get_HorizontalAlignment(&hAlign);
    (void)src->get_VerticalAlignment(&vAlign);
    double actualW = 0.0, actualH = 0.0;
    (void)src->get_ActualWidth(&actualW);
    (void)src->get_ActualHeight(&actualH);
    double selfW = 0.0, selfH = 0.0;
    (void)dst->get_Width(&selfW);
    (void)dst->get_Height(&selfH);
    if (hAlign != ABI::Windows::UI::Xaml::HorizontalAlignment_Stretch && actualW > 0.0 &&
        selfW != selfW) {
        dst->put_Width(actualW);
    }
    if (vAlign != ABI::Windows::UI::Xaml::VerticalAlignment_Stretch && actualH > 0.0 &&
        selfH != selfH) {
        dst->put_Height(actualH);
    }
}

/// 记一条盒模型对照（前 20 条）。验收时用它核对"系统值 vs 抄过来的值"是否一致。
static void LogBoxModel(InstanceHandle bgH, ABI::Windows::UI::Xaml::IFrameworkElement* fe) {
    static int budget = 20;
    if (budget <= 0 || !fe) return;
    --budget;
    double w = 0, h = 0, minW = 0, minH = 0, maxW = 0, maxH = 0;
    (void)fe->get_Width(&w);
    (void)fe->get_Height(&h);
    (void)fe->get_MinWidth(&minW);
    (void)fe->get_MinHeight(&minH);
    (void)fe->get_MaxWidth(&maxW);
    (void)fe->get_MaxHeight(&maxH);
    ABI::Windows::UI::Xaml::HorizontalAlignment ha = ABI::Windows::UI::Xaml::HorizontalAlignment_Stretch;
    ABI::Windows::UI::Xaml::VerticalAlignment va = ABI::Windows::UI::Xaml::VerticalAlignment_Stretch;
    (void)fe->get_HorizontalAlignment(&ha);
    (void)fe->get_VerticalAlignment(&va);
    wchar_t sw[16], sh[16], smw[16], smh[16], sxw[16], sxh[16];
    FmtLen(w, sw, 16);
    FmtLen(h, sh, 16);
    FmtLen(minW, smw, 16);
    FmtLen(minH, smh, 16);
    FmtLen(maxW, sxw, 16);
    FmtLen(maxH, sxh, 16);
    double aw = 0.0, ah = 0.0;
    (void)fe->get_ActualWidth(&aw);
    (void)fe->get_ActualHeight(&ah);
    LogW(L"[Box] h=0x%llX w=%s h=%s min=%s/%s max=%s/%s align=%d/%d actual=%.1f x %.1f",
         (unsigned long long)bgH, sw, sh, smw, smh, sxw, sxh, (int)ha, (int)va, aw, ah);
}

static bool CreatePlate(InstanceHandle bgH, InstanceHandle parentH, IconPlate* p) {
    Microsoft::WRL::ComPtr<IInspectable> insp;
    Microsoft::WRL::Wrappers::HStringReference cls(L"Windows.UI.Xaml.Controls.Border");
    if (FAILED(RoActivateInstance(cls.Get(), &insp)) || !insp) return false;
    if (FAILED(insp.As(&p->border)) || FAILED(insp.As(&p->ui))) return false;
    if (!NewWinrtBrush(0, &p->bg) || !NewWinrtBrush(0, &p->stroke)) return false;
    Microsoft::WRL::ComPtr<ABI::Windows::UI::Xaml::Media::IBrush> bgBrush, strokeBrush;
    p->bg.As(&bgBrush);
    p->stroke.As(&strokeBrush);
    p->border->put_Background(bgBrush.Get());
    p->border->put_BorderBrush(strokeBrush.Get());
    p->border->put_BorderThickness(ABI::Windows::UI::Xaml::Thickness{0, 0, 0, 0});

    // 复制系统高亮块的**整套盒模型**（宽高、最小/最大、对齐、内外边距、圆角），
    // 保证和图标完全对齐，也让两者在布局里占同样的位置。
    Microsoft::WRL::ComPtr<IInspectable> sysInsp;
    if (SUCCEEDED(g_diag->GetIInspectableFromHandle(bgH, &sysInsp)) && sysInsp) {
        Microsoft::WRL::ComPtr<ABI::Windows::UI::Xaml::Controls::IBorder> sysBorder;
        if (SUCCEEDED(sysInsp.As(&sysBorder)) && sysBorder) {
            ABI::Windows::UI::Xaml::CornerRadius cr{};
            if (SUCCEEDED(sysBorder->get_CornerRadius(&cr))) {
                p->border->put_CornerRadius(cr);
            }
        }
        Microsoft::WRL::ComPtr<ABI::Windows::UI::Xaml::IFrameworkElement> sysFe;
        if (SUCCEEDED(sysInsp.As(&sysFe)) && sysFe) {
            Microsoft::WRL::ComPtr<ABI::Windows::UI::Xaml::IFrameworkElement> ourFe;
            Microsoft::WRL::ComPtr<ABI::Windows::UI::Xaml::Controls::IBorder> sysAsBorder;
            sysInsp.As(&sysAsBorder);
            if (SUCCEEDED(insp.As(&ourFe)) && ourFe) {
                CopyBoxModel(sysFe.Get(), ourFe.Get(), sysAsBorder.Get(), p->border.Get());
                // 记下系统块的原始 margin 与边框厚度，供 ApplyPlateGeometry 在
                // "只背景（38）"和"边框 + 背景（外 40 / 内 38）"之间切换。
                ABI::Windows::UI::Xaml::Thickness sysStroke{};
                if (sysAsBorder) {
                    (void)sysAsBorder->get_BorderThickness(&sysStroke);
                }
                p->systemStroke = sysStroke;
                ABI::Windows::UI::Xaml::Thickness sysMargin{};
                if (SUCCEEDED(sysFe->get_Margin(&sysMargin))) {
                    p->baseMargin = sysMargin;
                } else {
                    // 兜底：CopyBoxModel 刚把边框厚度加进 our margin，减回去就是原值。
                    ABI::Windows::UI::Xaml::Thickness ourMargin{};
                    if (SUCCEEDED(ourFe->get_Margin(&ourMargin))) {
                        ourMargin.Left -= sysStroke.Left;
                        ourMargin.Top -= sysStroke.Top;
                        ourMargin.Right -= sysStroke.Right;
                        ourMargin.Bottom -= sysStroke.Bottom;
                        p->baseMargin = ourMargin;
                    }
                }
            }
            LogBoxModel(bgH, sysFe.Get());
            // ---- 布局取证（只读，不改任何布局）：趁系统块还没被折叠，把它相对父容器
            // 的矩形、外边距、内边距、圆角全存下来，等我们层布局完再一起对比。
            {
                Microsoft::WRL::ComPtr<ABI::Windows::UI::Xaml::IFrameworkElement> parEl;
                Microsoft::WRL::ComPtr<IInspectable> parInsp;
                if (SUCCEEDED(g_diag->GetIInspectableFromHandle(parentH, &parInsp)) && parInsp) {
                    parInsp.As(&parEl);
                }
                if (sysFe && parEl) {
                    ABI::Windows::Foundation::Rect sr{};
                    if (BoundsInParent(sysFe.Get(), parEl.Get(), &sr)) {
                        p->geomValid = true;
                        p->geomSysX = sr.X;
                        p->geomSysY = sr.Y;
                        p->geomSysW = sr.Width;
                        p->geomSysH = sr.Height;
                    }
                    (void)parEl->get_ActualWidth(&p->geomParentW);
                    (void)parEl->get_ActualHeight(&p->geomParentH);
                }
                ABI::Windows::UI::Xaml::Thickness mt{};
                if (SUCCEEDED(sysFe->get_Margin(&mt))) {
                    p->geomSysMargin[0] = mt.Left;
                    p->geomSysMargin[1] = mt.Top;
                    p->geomSysMargin[2] = mt.Right;
                    p->geomSysMargin[3] = mt.Bottom;
                }
                ABI::Windows::UI::Xaml::HorizontalAlignment ha2 =
                    ABI::Windows::UI::Xaml::HorizontalAlignment_Stretch;
                ABI::Windows::UI::Xaml::VerticalAlignment va2 =
                    ABI::Windows::UI::Xaml::VerticalAlignment_Stretch;
                (void)sysFe->get_HorizontalAlignment(&ha2);
                (void)sysFe->get_VerticalAlignment(&va2);
                p->geomSysAlignH = (int)ha2;
                p->geomSysAlignV = (int)va2;
                if (sysAsBorder) {
                    ABI::Windows::UI::Xaml::Thickness pd{};
                    if (SUCCEEDED(sysAsBorder->get_Padding(&pd))) {
                        p->geomSysPad[0] = pd.Left;
                        p->geomSysPad[1] = pd.Top;
                        p->geomSysPad[2] = pd.Right;
                        p->geomSysPad[3] = pd.Bottom;
                    }
                    ABI::Windows::UI::Xaml::CornerRadius cr2{};
                    if (SUCCEEDED(sysAsBorder->get_CornerRadius(&cr2))) p->geomCorner = cr2.TopLeft;

                    // 布局一样、看得见的色块却不一样大：那只可能是"渲染层"的属性在起作用。
                    // 边框厚度会把背景挤到内圈（Border 的背景默认铺到边框外沿，但有些模板
                    // 用厚边框 + 内缩来做出"留白"），裁剪会直接把超出部分切掉，缩放变换
                    // 会让绘制结果小于布局尺寸。这三样都读出来。
                    ABI::Windows::UI::Xaml::Thickness bt{};
                    (void)sysAsBorder->get_BorderThickness(&bt);
                    wchar_t clipText[48];
                    wcscpy_s(clipText, L"none");
                    Microsoft::WRL::ComPtr<ABI::Windows::UI::Xaml::IUIElement> sysEl2;
                    if (SUCCEEDED(sysInsp.As(&sysEl2)) && sysEl2) {
                        // 系统 XAML 的 Clip 只有矩形一种（这里按矩形取）。
                        Microsoft::WRL::ComPtr<
                            ABI::Windows::UI::Xaml::Media::IRectangleGeometry> rg;
                        if (SUCCEEDED(sysEl2->get_Clip(&rg)) && rg) {
                            ABI::Windows::Foundation::Rect ccr{};
                            if (SUCCEEDED(rg->get_Rect(&ccr))) {
                                swprintf_s(clipText, L"rect %.0fx%.0f@%.0f,%.0f",
                                           ccr.Width, ccr.Height, ccr.X, ccr.Y);
                            } else {
                                wcscpy_s(clipText, L"other");
                            }
                        }
                        Microsoft::WRL::ComPtr<ABI::Windows::UI::Xaml::Media::ITransform> rt;
                        double sx = 1.0, sy = 1.0;
                        if (SUCCEEDED(sysEl2->get_RenderTransform(&rt)) && rt) {
                            Microsoft::WRL::ComPtr<
                                ABI::Windows::UI::Xaml::Media::IScaleTransform> st;
                            if (SUCCEEDED(rt.As(&st)) && st) {
                                (void)st->get_ScaleX(&sx);
                                (void)st->get_ScaleY(&sy);
                            }
                        }
                        unsigned bgColor = 0;
                        Microsoft::WRL::ComPtr<ABI::Windows::UI::Xaml::Media::IBrush> bb;
                        if (SUCCEEDED(sysAsBorder->get_Background(&bb)) && bb) {
                            Microsoft::WRL::ComPtr<
                                ABI::Windows::UI::Xaml::Media::ISolidColorBrush> sb;
                            ABI::Windows::UI::Color cc{};
                            if (SUCCEEDED(bb.As(&sb)) && sb && SUCCEEDED(sb->get_Color(&cc))) {
                                bgColor = ((unsigned)cc.A << 24) | ((unsigned)cc.R << 16) |
                                          ((unsigned)cc.G << 8) | (unsigned)cc.B;
                            }
                        }
                        LogW(L"[GeomSrc] bg=0x%llX borderThk=%.1f,%.1f,%.1f,%.1f clip=%s scale=%.2f,%.2f bgColor=%08X",
                             (unsigned long long)bgH, bt.Left, bt.Top, bt.Right, bt.Bottom,
                             clipText, sx, sy, bgColor);
                    }
                }
            }
            // 复制 Grid 行列占位（标签显示时按钮是多行布局，不复制会错位）。
            Microsoft::WRL::Wrappers::HStringReference gridCls(
                L"Windows.UI.Xaml.Controls.Grid");
            Microsoft::WRL::ComPtr<ABI::Windows::UI::Xaml::Controls::IGridStatics> grid;
            if (ourFe && SUCCEEDED(RoGetActivationFactory(gridCls.Get(), IID_PPV_ARGS(&grid))) && grid) {
                INT32 value = 0;
                if (SUCCEEDED(grid->GetRow(sysFe.Get(), &value))) grid->SetRow(ourFe.Get(), value);
                if (SUCCEEDED(grid->GetRowSpan(sysFe.Get(), &value))) grid->SetRowSpan(ourFe.Get(), value);
                if (SUCCEEDED(grid->GetColumn(sysFe.Get(), &value))) grid->SetColumn(ourFe.Get(), value);
                if (SUCCEEDED(grid->GetColumnSpan(sysFe.Get(), &value))) grid->SetColumnSpan(ourFe.Get(), value);
            }
        }
        sysInsp.As(&p->sysUi);
    }

    // 对齐方式已经由 CopyBoxModel 从系统块抄过来，这里**不再强制 Stretch**——
    // 强制 Stretch 正是"背景比系统大一圈"的来源（系统块可能是居中 + 固定尺寸）。
    // 初始不可见：进入悬停时由过渡淡入（首次就是悬停态也不会"先亮一下再消失"）。
    p->ui->put_IsHitTestVisible(FALSE);
    p->ui->put_Opacity(0.0);
    p->targetOp = 0.0;

    Microsoft::WRL::ComPtr<IInspectable> pinsp;
    if (FAILED(g_diag->GetIInspectableFromHandle(parentH, &pinsp)) || !pinsp) return false;
    Microsoft::WRL::ComPtr<ABI::Windows::UI::Xaml::Controls::IPanel> panel;
    if (FAILED(pinsp.As(&panel)) || !panel) return false;
    Microsoft::WRL::ComPtr<ABI::Windows::Foundation::Collections::
        __FIVector_1_Windows__CUI__CXaml__CUIElement_t> kids;
    if (FAILED(panel->get_Children(&kids)) || !kids) return false;
    // 插在系统高亮块之后、图标之前：背景打开时系统块被折叠，图层紧贴图标下；
    // 背景关闭但边框打开时，系统块可见，我们的透明层只负责画边框。
    unsigned at = 0;
    if (p->sysUi) {
        unsigned sysIndex = 0;
        boolean found = FALSE;
        if (SUCCEEDED(kids->IndexOf(p->sysUi.Get(), &sysIndex, &found)) && found) {
            at = sysIndex + 1;
        }
    }
    if (FAILED(kids->InsertAt(at, p->ui.Get()))) return false;
    p->parent = parentH;
    // 隐藏系统高亮块（只影响这一块，不动图标）。
    // 用 Visibility 而不是 Opacity：通知闪烁动画可能就作用在 Opacity 上，
    // 直接写 0 会与动画互相覆盖，Collapsed 不参与动画也不会被系统写回。
    if (p->sysUi) p->sysUi->put_Visibility(ABI::Windows::UI::Xaml::Visibility_Collapsed);
    return true;
}

// 注意：绝不修改系统画刷（哪怕只是瞬时染色）。系统悬停画刷与托盘共享，
// 一旦染色残留就会串到托盘图标上（上一轮验收的第 2 条）。

static bool PlateAttached(IconPlate& p) {
    if (!p.parent || !p.ui) return false;
    Microsoft::WRL::ComPtr<IInspectable> pinsp;
    if (FAILED(g_diag->GetIInspectableFromHandle(p.parent, &pinsp)) || !pinsp) return false;
    Microsoft::WRL::ComPtr<ABI::Windows::UI::Xaml::Controls::IPanel> panel;
    if (FAILED(pinsp.As(&panel)) || !panel) return false;
    Microsoft::WRL::ComPtr<ABI::Windows::Foundation::Collections::
        __FIVector_1_Windows__CUI__CXaml__CUIElement_t> kids;
    if (FAILED(panel->get_Children(&kids)) || !kids) return false;
    unsigned index = 0;
    boolean found = FALSE;
    return SUCCEEDED(kids->IndexOf(p.ui.Get(), &index, &found)) && found;
}

// 取证期间为真：背景层逻辑一律不许碰系统块，否则系统自己的动画不会跑。
// 定义见文件后面的"通知节奏实测"（两种编译分支各有一个定义）。
static inline bool TraceFreeze();

/// 悬停在"已选中"图标上时，悬停底色比基础值高多少个百分点。
///
/// 系统原生：悬停在**未选中**图标上是 `0x80FFFFFF`（50%），悬停在**已选中**（当前窗口）
/// 图标上是 `0xB3FFFFFF`（70%）——正好高 20。配置里只存基础值，这 20 由这里补。
static const int kHoverOnSelectedBoostPct = 20;

/// 给 `0xAARRGGBB` 的 alpha 加几个百分点，封顶 100%。
///
/// alpha 为 0 时原样返回：用户把悬停透明度调到 0 就是"不要悬停底色"，
/// 不能因为图标恰好是选中态就凭空冒出一层 20% 的块。
static unsigned BoostAlpha(unsigned argb, int pct) {
    const unsigned a = (argb >> 24) & 0xFFu;
    if (a == 0u) return argb;
    const unsigned add = (unsigned)((255 * pct + 50) / 100);
    const unsigned sum = a + add;
    const unsigned out = sum > 255u ? 255u : sum;
    return (argb & 0x00FFFFFFu) | (out << 24);
}

/// 按四态优先级算出一个图标当前的背景色与边框色。
///
/// 优先级固定为 **通知 > 悬停 > 选中 > 默认**；悬停命中已选中图标时，悬停底色在
/// 基础值上 +20 个百分点（封顶 100%）。边框跟背景走同一条优先级，通知态不画边框。
///
/// **事件路径（`UpdateButtonNow`）和全量扫描（`ApplyColors`）必须都走这里。**
/// 2026-12-07 验收：两条路径各写了一份，事件路径还停在旧顺序「选中 > 悬停」，
/// 于是悬停已选中图标时要等下一次全量扫描才变色，肉眼就是"慢半拍"。
struct PlateTargets {
    unsigned bg = 0;
    unsigned stroke = 0;
};

static PlateTargets ComputePlateTargets(bool at, bool hv, bool sel,
                                        bool bgOn, bool borderOn,
                                        const ShadeBarIpcExt& ext,
                                        unsigned hoverBg) {
    PlateTargets t;
    if (bgOn) {
        t.bg = at ? ext.attentionBg
             : hv ? (sel ? BoostAlpha(hoverBg, kHoverOnSelectedBoostPct) : hoverBg)
             : sel ? ext.selectedBg
                   : ext.defaultBg;
    }
    if (borderOn) {
        // 边框跟背景同一条优先级；悬停命中已选中图标时同样 +20（用户确认）。
        t.stroke = hv ? (sel ? BoostAlpha(ext.borderHover, kHoverOnSelectedBoostPct)
                              : ext.borderHover)
                      : sel ? ext.borderSelected
                            : 0u;
    }
    return t;
}

/// 按"图标边框开 / 关"调整自建层的布局盒。
///
/// 目标（2026-12-07 验收）：
///   - **只画背景**：外层缩进系统边框厚度，背景可见面积 = 系统 38×38；
///   - **边框 + 背景**：外层回到系统布局盒 40×40，1px 边框画在外侧，背景仍 38×38。
///
/// 不能一直缩进 1px：那样开边框后外框只有 38，背景只剩 36。也不能一直不缩：
/// 只画背景时会比系统大一圈。所以 margin 必须随边框开关在 base / base+stroke 之间切换。
static void ApplyPlateGeometry(IconPlate& p, bool borderOn) {
    if (!p.ui || !p.border) return;
    const int state = borderOn ? 1 : 0;
    if (p.appliedBorderOn == state) return;
    p.appliedBorderOn = state;
    ABI::Windows::UI::Xaml::Thickness m = p.baseMargin;
    if (!borderOn) {
        m.Left += p.systemStroke.Left;
        m.Top += p.systemStroke.Top;
        m.Right += p.systemStroke.Right;
        m.Bottom += p.systemStroke.Bottom;
    }
    Microsoft::WRL::ComPtr<ABI::Windows::UI::Xaml::IFrameworkElement> fe;
    if (FAILED(p.ui.As(&fe)) || !fe) return;
    fe->put_Margin(m);
    p.border->put_BorderThickness(
        borderOn ? ABI::Windows::UI::Xaml::Thickness{1, 1, 1, 1}
                 : ABI::Windows::UI::Xaml::Thickness{0, 0, 0, 0});
}

static void UpdatePlate(InstanceHandle bgH, unsigned want, unsigned strokeWant,
                        bool borderOn, bool pulsing, bool bgOn) {
    // 取证期间全局冻结：系统块必须保持可见，否则它的动画不会跑（见"通知节奏实测"）。
    if (TraceFreeze()) return;

    InstanceHandle parent = 0;
    auto pit = g_parentMap.find(bgH);
    if (pit != g_parentMap.end()) parent = pit->second;
    if (!parent) return;

    auto it = g_plates.find(bgH);
    if (it != g_plates.end()) {
        const ULONGLONG nowTick = GetTickCount64();
        const bool parentChanged = it->second.parent != parent;
        // PlateAttached 要取 children 再 IndexOf，每次悬停都做是白给的开销；
        // 父级没变时 2 秒校验一次足够发现"图层被系统清掉"。
        if (parentChanged || nowTick - it->second.checkedAt > 2000) {
            it->second.checkedAt = nowTick;
            if (parentChanged || !PlateAttached(it->second)) {
                RemovePlate(bgH);
                it = g_plates.end();
            }
        }
    }
    if (it == g_plates.end()) {
        IconPlate plate;
        if (!CreatePlate(bgH, parent, &plate)) {
            static int failLog = 16;
            if (failLog > 0) {
                --failLog;
                LogW(L"[Plate] 创建失败 bg=0x%llX parent=0x%llX",
                     (unsigned long long)bgH, (unsigned long long)parent);
            }
            // 兜底：至少让"默认背景"继续用元素自己的 Background 生效。
            if (bgOn) SetColorProp(bgH, L"Background", want);
            if (borderOn) SetColorProp(bgH, L"BorderBrush", strokeWant);
            return;
        }
        it = g_plates.emplace(bgH, std::move(plate)).first;
    }

    IconPlate& p = it->second;
    // 边框开关决定外层布局盒：只背景 38，边框 + 背景 外 40 / 内 38。
    ApplyPlateGeometry(p, borderOn);
    // ---- 布局取证：我们的层刚插进去时还没布局（Actual 是 0），等下一次进来再量。
    // 只量一次；没布局好就等下一次（最多 40 次），成功就打一行对比日志。
    if (!p.geomLogged && p.ui && p.geomTries < 40) {
        ++p.geomTries;
        Microsoft::WRL::ComPtr<ABI::Windows::UI::Xaml::IFrameworkElement> ourFe;
        p.ui.As(&ourFe);
        double aw = 0.0, ah = 0.0;
        if (ourFe) {
            (void)ourFe->get_ActualWidth(&aw);
            (void)ourFe->get_ActualHeight(&ah);
        }
        if (aw > 0.0 && ah > 0.0) {
            Microsoft::WRL::ComPtr<IInspectable> parInsp;
            Microsoft::WRL::ComPtr<ABI::Windows::UI::Xaml::IFrameworkElement> parEl;
            if (SUCCEEDED(g_diag->GetIInspectableFromHandle(parent, &parInsp)) && parInsp) {
                parInsp.As(&parEl);
            }
            double ox = 0.0, oy = 0.0;
            ABI::Windows::Foundation::Rect orc{};
            if (parEl && BoundsInParent(ourFe.Get(), parEl.Get(), &orc)) {
                ox = orc.X;
                oy = orc.Y;
            }
            double om[4] = {0, 0, 0, 0};
            int oh = -1, ov = -1;
            if (ourFe) {
                ABI::Windows::UI::Xaml::Thickness mt{};
                if (SUCCEEDED(ourFe->get_Margin(&mt))) {
                    om[0] = mt.Left;
                    om[1] = mt.Top;
                    om[2] = mt.Right;
                    om[3] = mt.Bottom;
                }
                ABI::Windows::UI::Xaml::HorizontalAlignment h =
                    ABI::Windows::UI::Xaml::HorizontalAlignment_Stretch;
                ABI::Windows::UI::Xaml::VerticalAlignment v =
                    ABI::Windows::UI::Xaml::VerticalAlignment_Stretch;
                (void)ourFe->get_HorizontalAlignment(&h);
                (void)ourFe->get_VerticalAlignment(&v);
                oh = (int)h;
                ov = (int)v;
            }
            LogPlateGeom(p, bgH, ox, oy, aw, ah, om, oh, ov);
        }
    }
    const unsigned stroke = borderOn ? strokeWant : 0u;
    // 颜色一次设到位（不插值）：过渡只动 Opacity，避免逐帧写画刷。
    // **只在目标态可见时才改颜色**——离开时若先把画刷设成全透明，Opacity 再淡出
    // 就等于"瞬灭"，看不见过渡。不可见时保留旧色，靠 Opacity 归零藏起来。
    const bool visible = ((want >> 24) & 0xFFu) > 0 || ((stroke >> 24) & 0xFFu) > 0;
    if (visible && (want != p.shownBg || stroke != p.shownStroke)) {
        ApplyPlateColors(p, want, stroke);
    }
    // 通知态：Opacity 归脉动管，过渡不许插手。
    if (pulsing) {
        // 图层可能是刚建的（初始 Opacity=0）或刚被过渡让出来：先抬到 1 交给脉动，
        // 否则第一拍会"看不见"，等下一个 40 ms 脉动帧才亮。
        if (p.targetOp >= 0.0) {
            if (p.ui) p.ui->put_Opacity(1.0);
            p.targetOp = -1.0;
        }
    } else {
        FadePlateTo(p, visible ? 1.0 : 0.0);
    }
    // 边框开关决定外层布局盒：只背景 38，边框 + 背景 外 40 / 内 38。
    // 颜色与透明度由 ApplyPlateColors 写入；BorderThickness / Margin 由 ApplyPlateGeometry 管。
    // 背景总开关：开 → 折叠系统高亮块，由自建层负责底色；
    // 关 → 还原系统块，自建层只保留边框（或整层移除）。
    if (p.sysUi) {
        p.sysUi->put_Visibility(bgOn ? ABI::Windows::UI::Xaml::Visibility_Collapsed
                                     : ABI::Windows::UI::Xaml::Visibility_Visible);
    }
}

/// 真正的应用按钮：必须挂在 TaskbarFrameRepeater 下。
/// 托盘、^（显示隐藏图标）、开始/搜索等都不在重复器里，避免误染。
static bool IsAppButton(InstanceHandle btn) {
    for (int depth = 0; depth < 40 && btn; ++depth) {
        auto it = g_nameMap.find(btn);
        if (it != g_nameMap.end() && it->second == L"TaskbarFrameRepeater") return true;
        auto p = g_parentMap.find(btn);
        if (p == g_parentMap.end()) break;
        btn = p->second;
    }
    return false;
}

// 通知闪烁：交给 XAML 往复动画（动画线程 60 fps），**不再逐帧读系统 alpha 再写回**。
//
// 原来的做法是每 40 ms 采样一次系统画刷 alpha 写自身 Opacity，两个毛病：
//   ① 只有 25 fps，本身就有"阶跃感"；
//   ② 每帧要读系统画刷（5~6 次 COM）+ 写 Opacity，全在 UI 线程上。鼠标扫过图标时
//      这些帧会被事件挤掉，看起来就是"通知变得明显更卡"。
//
// 次数也要像系统：系统是**闪两下就停在高亮**，不是一直闪（2026-12-07 验收）。
// `RepeatBehavior.Count` 配 `AutoReverse` 时，**一次迭代 = 一去一回**，所以
// Count = 2 就是闪两下；起点取"满"、终点取"低"，两下之后正好停回满不透明
// （`FillBehavior` 默认 HoldEnd，动画结束后保持末值）。
static const double kPulseLow = 0.3;                  // 系统原生透明端约 0.282
// 单程 750 ms：一去一回 1.5 s，闪两下共 3 s。这个数是按用户观感对齐系统原生的
// （2026-12-07）。系统的实际时长读不到——见下面"通知节奏实测"里的三轮结论。
static const INT64 kPulseHalfTicks = 750 * 10000;
static const double kPulseBlinks = 2.0;               // 闪两下后停住，与系统原生一致
static const ULONGLONG kPulseSettleMs = 3400;         // 两下闪完（3 s）+ 余量，到点收尾

/// 开始闪烁：复用同一个 Storyboard，改成"往复 + 固定两下"。
static void StartPulse(IconPlate& p) {
    if (!EnsureFadeObjects(p)) {
        if (p.ui) p.ui->put_Opacity(1.0);
        p.targetOp = -1.0;
        return;
    }
    p.fadeSb->Stop();
    p.fadeAnim->put_From(DoubleRef(1.0));
    p.fadeAnim->put_To(DoubleRef(kPulseLow));
    p.fadeTimeline->put_AutoReverse(TRUE);
    ABI::Windows::UI::Xaml::Media::Animation::RepeatBehavior rb{};
    rb.Count = kPulseBlinks;
    rb.Type = ABI::Windows::UI::Xaml::Media::Animation::RepeatBehaviorType_Count;
    p.fadeTimeline->put_RepeatBehavior(rb);
    ABI::Windows::UI::Xaml::Duration dur{};
    dur.TimeSpan.Duration = kPulseHalfTicks;
    dur.Type = ABI::Windows::UI::Xaml::DurationType_TimeSpan;
    p.fadeTimeline->put_Duration(dur);
    p.fadeSb->Begin();
    if (p.ui) p.ui->put_Opacity(1.0);   // 保险：动画没跑起来时至少是可见的
    p.targetOp = -1.0;
    p.pulseStart = GetTickCount64();
}

/// 停止闪烁：把 Storyboard 改回"一次性过渡"的形态，交给 UpdatePlate 继续。
static void StopPulse(IconPlate& p) {
    if (p.fadeSb) p.fadeSb->Stop();
    p.fadeAnim->put_From(nullptr);
    p.fadeTimeline->put_AutoReverse(FALSE);
    ABI::Windows::UI::Xaml::Media::Animation::RepeatBehavior rb{};
    rb.Count = 1.0;
    rb.Type = ABI::Windows::UI::Xaml::Media::Animation::RepeatBehaviorType_Count;
    p.fadeTimeline->put_RepeatBehavior(rb);
    p.lastDurTicks = -1;                // 强制下次重设时长
    if (p.ui) p.ui->put_Opacity(1.0);
    p.targetOp = -1.0;
    p.pulseStart = 0;
}

/// 重算"还在闪的图层数"：只数 `pulseStart != 0` 的（已收尾的不算），
/// 否则一个停在通知态图标会让主循环每 250 ms 白投一次收尾帧。
static void RefreshPulseCount() {
    LONG n = 0;
    for (auto it = g_pulsing.begin(); it != g_pulsing.end(); ++it) {
        auto pit = g_plates.find(*it);
        if (pit != g_plates.end() && pit->second.pulseStart) ++n;
    }
    InterlockedExchange(&g_pulseN, n);
}

/// 把某个按钮的底色层纳入/移出闪烁集合。只做一次，重复调用不碰 Opacity。
static void SyncPulse(InstanceHandle bgH, bool at) {
    if (TraceFreeze()) return;
    if (at) {
        if (!g_pulsing.count(bgH)) {
            auto it = g_plates.find(bgH);
            if (it != g_plates.end()) StartPulse(it->second);
            g_pulsing.insert(bgH);
        }
    } else {
        if (g_pulsing.erase(bgH)) {
            auto it = g_plates.find(bgH);
            if (it != g_plates.end()) StopPulse(it->second);
        }
    }
    RefreshPulseCount();
}

/// 通知闪烁收尾：闪够次数后停掉动画，并把不透明度钉在 1。
///
/// 为什么还要这一步：`RepeatBehavior.Count = 2` 在 XAML 里会自己结束，但"结束后停在
/// 哪一帧"取决于 FillBehavior 与引擎实现；系统原生是**停在全亮**。显式 Stop + 写 1.0
/// 就不依赖引擎的收尾行为——无论它停在 0.3 还是 1.0，最终都是满不透明的通知底色。
static void UiPulseSettleProc() {
    const ULONGLONG now = GetTickCount64();
    for (auto it = g_pulsing.begin(); it != g_pulsing.end(); ++it) {
        auto pit = g_plates.find(*it);
        if (pit == g_plates.end()) continue;
        IconPlate& p = pit->second;
        if (!p.pulseStart || now - p.pulseStart < kPulseSettleMs) continue;
        p.pulseStart = 0;
        if (p.fadeSb) p.fadeSb->Stop();
        if (p.ui) p.ui->put_Opacity(1.0);
        p.targetOp = -1.0;
    }
    RefreshPulseCount();
}

// ---------------------------------------------------------------- 通知节奏实测
//
// 系统原生闪烁的时长没有公开文档（XAML 里那段 storyboard 不对外），只能读它自己来量。
//
// 两次失败换来的两条硬约束：
//   ① **折叠了系统块，它的动画就不跑**——第一轮 6 秒全是常数；
//   ② 光把系统块放出来不够：`UpdatePlate` 每次执行都会把它重新折叠，而全量扫描
//      每 250 ms 就来一次，于是"放出来"不到 250 ms 又被自己按回去。第二轮 5 秒
//      仍然是常数，就是这么来的。
//
// 所以现在是**全局冻结**：采样期间 `UpdatePlate` / `SyncPulse` 一律不动系统层，
// 系统块保持可见、我们那层挂 0，让系统按自己的节奏闪，我们只做旁观者。
//
// 触发也不再靠人发消息：`FlashWindowEx(FLASHW_ALL)` 让本程序的任务栏按钮自己进入
// `RequestingAttention`（和微信来消息同一套视觉状态），每 8 秒一次、共 3 次。
//
// **第三轮结论（2026-12-07）：这条路走不通，不是因为测量方法不对。**
// 三轮数据：
//   ① 折叠系统块 → 动画不跑；
//   ② 放出来但被自己的全量扫描折回去 → 动画不跑；
//   ③ 全局冻结 + 自主 FlashWindowEx 触发 + 六通道采样（画刷 A、画刷 Opacity、
//      背景元素 Opacity/Visibility、按钮 Opacity/Visibility）→ **六列全部恒定**。
// 也就是说系统那条闪烁动画不写任何 XAML 属性，走的是合成层（Composition）的内部
// 实现。XAML 诊断接口读不到它，也就无法复制它的时长。时长只能按观感对齐。
//
// 保留这套代码作取证工具（默认关闭，预处理直接剔除，运行时零开销）：
// 把下面的 0 改成 1、重编载荷、跑一次预览，40 秒后读 payload.log 的 [AttnTrace]。
#ifndef SHADEBAR_ATTN_TRACE
#define SHADEBAR_ATTN_TRACE 0
#endif

#if SHADEBAR_ATTN_TRACE
static volatile LONG g_traceLeft = 0;     // 剩余采样帧；>0 表示正在采（全线程可见）
static InstanceHandle g_traceBg = 0;      // 上次采到的背景元素（没找到通知态时继续采它）
static ULONGLONG g_traceStart = 0;
static int g_traceUsed = 0;
static ULONGLONG g_traceNextAt = 0;
static HWND g_traceHwnd = nullptr;        // 被 FlashWindowEx 点亮的窗口，收尾时停掉
static const int kTraceMaxUses = 3;
static const LONG kTraceFrames = 150;     // 40 ms × 150 = 6 s（够看到三次闪烁）
static const ULONGLONG kTraceGapMs = 8000;

/// 采样期间为真：所有背景层逻辑都不许碰系统那块。
static inline bool TraceFreeze() {
    return InterlockedCompareExchange(&g_traceLeft, 0, 0) > 0;
}

/// 读一个元素的 Opacity(0~100) 与 Visibility(1/0)；读不到返回 -1。
static void ReadElemState(InstanceHandle h, int* op, int* vis) {
    if (op) *op = -1;
    if (vis) *vis = -1;
    if (!g_diag || !h) return;
    Microsoft::WRL::ComPtr<IInspectable> insp;
    if (FAILED(g_diag->GetIInspectableFromHandle(h, &insp)) || !insp) return;
    Microsoft::WRL::ComPtr<ABI::Windows::UI::Xaml::IUIElement> ui;
    if (FAILED(insp.As(&ui)) || !ui) return;
    double o = 1.0;
    if (op && SUCCEEDED(ui->get_Opacity(&o))) *op = (int)(o * 100.0 + 0.5);
    ABI::Windows::UI::Xaml::Visibility v = ABI::Windows::UI::Xaml::Visibility_Visible;
    if (vis && SUCCEEDED(ui->get_Visibility(&v))) {
        *vis = (v == ABI::Windows::UI::Xaml::Visibility_Visible) ? 1 : 0;
    }
}

/// 读背景元素的画刷：Color.A 与 Brush.Opacity（0~100）。
static void ReadBrushState(InstanceHandle h, int* a, int* bop) {
    if (a) *a = -1;
    if (bop) *bop = -1;
    if (!g_diag || !h) return;
    Microsoft::WRL::ComPtr<IInspectable> insp;
    if (FAILED(g_diag->GetIInspectableFromHandle(h, &insp)) || !insp) return;
    Microsoft::WRL::ComPtr<ABI::Windows::UI::Xaml::Controls::IBorder> border;
    if (FAILED(insp.As(&border)) || !border) return;
    Microsoft::WRL::ComPtr<ABI::Windows::UI::Xaml::Media::IBrush> bg;
    if (FAILED(border->get_Background(&bg)) || !bg) return;
    double b = 1.0;
    if (bop && SUCCEEDED(bg->get_Opacity(&b))) *bop = (int)(b * 100.0 + 0.5);
    Microsoft::WRL::ComPtr<ABI::Windows::UI::Xaml::Media::ISolidColorBrush> brush;
    if (FAILED(bg.As(&brush)) || !brush) return;
    ABI::Windows::UI::Color c{};
    if (a && SUCCEEDED(brush->get_Color(&c))) *a = (int)c.A;
}

/// 让本程序的任务栏按钮自己闪（RequestingAttention）。找到窗口返回 true。
static bool FlashAppWindowOnce() {
    struct Ctx { bool hit; } ctx{false, };
    EnumWindows(
        [](HWND h, LPARAM lp) -> BOOL {
            if (!IsWindowVisible(h)) return TRUE;
            wchar_t title[256]{};
            if (GetWindowTextW(h, title, 256) <= 0) return TRUE;
            if (!wcsstr(title, L"BarWright") && !wcsstr(title, L"ShadeBar") &&
                !wcsstr(title, L"栏匠") && !wcsstr(title, L"随影")) {
                return TRUE;
            }
            FLASHWINFO fi{};
            fi.cbSize = sizeof(fi);
            fi.hwnd = h;
            fi.dwFlags = FLASHW_ALL | FLASHW_TIMERNOFG;
            fi.uCount = 0;
            fi.dwTimeout = 0;
            FlashWindowEx(&fi);
            g_traceHwnd = h;
            reinterpret_cast<Ctx*>(lp)->hit = true;
            return FALSE;
        },
        reinterpret_cast<LPARAM>(&ctx));
    return ctx.hit;
}

/// 开始一次采样（UI 线程）：冻结背景逻辑 → 放出系统块 → 自己触发闪烁。
static void UiAttnStartProc() {
    if (InterlockedCompareExchange(&g_traceLeft, 0, 0) > 0) return;
    g_traceStart = GetTickCount64();
    InterlockedExchange(&g_traceLeft, kTraceFrames);
    // 冻结要先生效，再动元素：否则紧接着的全量扫描会立刻把它折回去。
    for (auto& kv : g_plates) {
        IconPlate& p = kv.second;
        if (p.fadeSb) p.fadeSb->Stop();
        p.pulseStart = 0;
        p.targetOp = -1.0;
        if (p.sysUi) {
            p.sysUi->put_Visibility(ABI::Windows::UI::Xaml::Visibility_Visible);
            p.sysUi->put_Opacity(1.0);
        }
        if (p.ui) p.ui->put_Opacity(0.0);
    }
    const bool hit = FlashAppWindowOnce();
    // fg=1 表示目标窗口正好在前台：这种状态 FlashWindowEx 通常不会闪
    // （FLASHW_TIMERNOFG 遇到前台就收），采到的会全是常数。
    const bool fg = g_traceHwnd && GetForegroundWindow() == g_traceHwnd;
    LogW(L"[AttnTrace] start #%d flash=%d fg=%d plates=%d", g_traceUsed, hit ? 1 : 0,
         fg ? 1 : 0, (int)g_plates.size());
}

/// 采一帧（UI 线程）：对处于通知态的背景元素采四个通道，外加按钮本体的透明度。
static void UiAttnTraceProc() {
    if (InterlockedCompareExchange(&g_traceLeft, 0, 0) <= 0) return;
    // 全量扫描会刷新 g_atCache：找当前处于通知态的那个背景元素。
    bool found = false;
    for (auto& kv : g_plates) {
        auto atIt = g_atCache.find(kv.first);
        if (atIt == g_atCache.end() || !atIt->second) continue;
        g_traceBg = kv.first;
        found = true;
        break;
    }
    // 四个通道一次采全：画刷 Color.A、画刷 Opacity、背景元素 Opacity/Visibility、
    // **按钮本体**的 Opacity/Visibility。系统那条动画到底动的是哪一个，只有全都看
    // 到才能确定——前两轮只盯背景元素，所以什么都看不出来。
    int a = -1, bop = -1, bgOp = -1, bgVis = -1, btnOp = -1, btnVis = -1;
    if (g_traceBg) {
        ReadBrushState(g_traceBg, &a, &bop);
        ReadElemState(g_traceBg, &bgOp, &bgVis);
        ReadElemState(TaskButtonOf(g_traceBg), &btnOp, &btnVis);
    }
    const ULONGLONG t = GetTickCount64() - g_traceStart;
    LogW(L"[AttnTrace] +%llu %s a=%d b=%d bgOp=%d bgVis=%d btnOp=%d btnVis=%d",
         (unsigned long long)t, found ? L"hit" : L"none", a, bop, bgOp, bgVis, btnOp, btnVis);

    if (InterlockedDecrement(&g_traceLeft) == 0) {
        // 收工：先把窗口的闪烁停掉（FLASHW_TIMERNOFG 不会自己停），
        // 再把系统块折回去，交给下一轮全量扫描恢复我们自己的配色。
        if (g_traceHwnd) {
            FLASHWINFO stop{};
            stop.cbSize = sizeof(stop);
            stop.hwnd = g_traceHwnd;
            stop.dwFlags = FLASHW_STOP;
            FlashWindowEx(&stop);
            g_traceHwnd = nullptr;
        }
        for (auto& kv : g_plates) {
            IconPlate& p = kv.second;
            if (p.sysUi) p.sysUi->put_Visibility(ABI::Windows::UI::Xaml::Visibility_Collapsed);
            if (p.ui) p.ui->put_Opacity(1.0);
            p.targetOp = -1.0;
        }
        LogW(L"[AttnTrace] end");
    }
}

/// 主循环用：该不该开始下一次采样。
static bool TraceWantsStart(ULONGLONG now) {
    if (g_traceNextAt == 0) {
        // 第一次进来先等 5 秒：explorer 刚被重启，任务栏还没建好就触发是白费一次。
        g_traceNextAt = now + 5000;
        return false;
    }
    return InterlockedCompareExchange(&g_traceLeft, 0, 0) <= 0 && g_traceUsed < kTraceMaxUses &&
           now >= g_traceNextAt;
}
static void TraceMarkStarted(ULONGLONG now) {
    ++g_traceUsed;
    g_traceNextAt = now + kTraceGapMs;
}
#else
static inline bool TraceFreeze() { return false; }
static bool TraceWantsStart(unsigned long long) { return false; }
static void TraceMarkStarted(unsigned long long) {}
#endif


/// 在事件回调（UI 线程）里立即重绘一个按钮，不走 250 ms 全量扫描。
static void UpdateButtonNow(InstanceHandle btn) {
    if (!btn || !g_ipc || !g_appButtons.count(btn)) return;
    auto it = g_btnBg.find(btn);
    if (it == g_btnBg.end()) return;
    const InstanceHandle bgH = it->second;
    if (!ExtReady()) return;
    const ShadeBarIpc cmd = *g_ipc;
    const ShadeBarIpcExt ext = *g_ipcExt;
    const unsigned mask = cmd.reserved[0];
    const bool hv = g_hoverButtons.count(btn) > 0;
    const bool sel = g_selButtons.count(btn) > 0;
    bool at = false;
    auto atIt = g_atCache.find(bgH);
    if (atIt != g_atCache.end()) {
        at = atIt->second;
    } else {
        // 第一次见这个背景：分类一次并记住，之后靠全量扫描刷新。
        ClassifyIconBg(bgH, nullptr, &at);
        g_atCache[bgH] = at;
    }
    const bool bgGate = (ext.flags & 2u) != 0;
    const bool bgOn = (mask & kMaskHover) != 0 && bgGate;
    const bool borderOn = (mask & kMaskBorder) && (ext.flags & 1u) && (hv || sel) && !at;
    if (!bgOn && !borderOn) {
        RemovePlate(bgH);
        SyncPulse(bgH, false);
        return;
    }
    // 与全量扫描共用同一套优先级：悬停必须立刻压过选中，否则要等下一次全扫才变色。
    const PlateTargets t = ComputePlateTargets(at, hv, sel, bgOn, borderOn, ext,
                                               cmd.reserved[4]);
    const unsigned want = t.bg;
    const unsigned strokeWant = t.stroke;
    g_bgTarget[bgH] = want;
    // 先交接 Opacity 归谁管（通知脉动 / 过渡），再决定颜色与过渡目标。
    SyncPulse(bgH, bgOn && at);
    UpdatePlate(bgH, want, strokeWant, borderOn, bgOn && at, bgOn);
}

// 旧的"改系统画刷/自建画刷"实现已由上面的 IconPlate 自有图层取代：
// 系统高亮块由 Storyboard 独占，任何普通属性写入都会被压掉。

// ---------------------------------------------------------------- 取证轮只读诊断
//
// 只在 SHADEBAR_DIAG_BUILD=1 时编译进来，且**只读属性、不写颜色**。
// 目的：确认真实元素类型、可读的状态属性名、四态各自的画刷句柄与原生 alpha，
// 不再按猜测改代码（前几轮的失败都源于"以为属性叫某个名字"）。
#if SHADEBAR_DIAG_BUILD

/// 从 h 往上找第一个指定类型的祖先，找不到返回 0。
static InstanceHandle AncestorOfType(InstanceHandle h, const wchar_t* type) {
    for (int depth = 0; depth < 32 && h; ++depth) {
        auto t = g_typeMap.find(h);
        if (t != g_typeMap.end() && t->second == type) return h;
        auto p = g_parentMap.find(h);
        if (p == g_parentMap.end()) return 0;
        h = p->second;
    }
    return 0;
}

/// 把某元素某画刷属性上的所有画刷句柄与颜色排成一行文本。
static std::wstring BrushDigest(InstanceHandle elem, const wchar_t* propName) {
    std::vector<InstanceHandle> brushes;
    BrushHandlesOfProp(elem, propName, &brushes);
    if (brushes.empty()) return L"-";
    std::wstring s;
    for (InstanceHandle b : brushes) {
        unsigned c = 0;
        wchar_t buf[64];
        if (ReadColorOfBrush(b, &c)) {
            swprintf_s(buf, L"0x%llX:#%08X ", (unsigned long long)b, c);
        } else {
            swprintf_s(buf, L"0x%llX:? ", (unsigned long long)b);
        }
        s += buf;
    }
    return s;
}

/// 读取元素当前的 VisualStateGroup=CurrentState 名称，例如 "CommonStates=PointerOver"。
/// 这是官方 API，比猜属性名可靠：悬停 / 选中 / 通知很可能都体现在状态名里。
static std::wstring VisualStateNames(InstanceHandle h) {
    if (!g_diag || !h) return L"-";
    Microsoft::WRL::ComPtr<IInspectable> insp;
    if (FAILED(g_diag->GetIInspectableFromHandle(h, &insp)) || !insp) return L"-";
    Microsoft::WRL::ComPtr<ABI::Windows::UI::Xaml::IFrameworkElement> fe;
    if (FAILED(insp.As(&fe)) || !fe) return L"-";
    static Microsoft::WRL::ComPtr<ABI::Windows::UI::Xaml::IVisualStateManagerStatics> vsm;
    if (!vsm) {
        Microsoft::WRL::Wrappers::HStringReference cls(L"Windows.UI.Xaml.VisualStateManager");
        if (FAILED(RoGetActivationFactory(cls.Get(), IID_PPV_ARGS(&vsm))) || !vsm) return L"-";
    }
    Microsoft::WRL::ComPtr<ABI::Windows::Foundation::Collections::IVector<ABI::Windows::UI::Xaml::VisualStateGroup*>> groups;
    if (FAILED(vsm->GetVisualStateGroups(fe.Get(), groups.GetAddressOf())) || !groups) return L"-";
    unsigned int n = 0;
    groups->get_Size(&n);
    std::wstring out;
    for (unsigned int i = 0; i < n && i < 12; ++i) {
        Microsoft::WRL::ComPtr<ABI::Windows::UI::Xaml::IVisualStateGroup> grp;
        if (FAILED(groups->GetAt(i, grp.GetAddressOf())) || !grp) continue;
        HSTRING gn = nullptr;
        grp->get_Name(&gn);
        Microsoft::WRL::ComPtr<ABI::Windows::UI::Xaml::IVisualState> cs;
        grp->get_CurrentState(cs.GetAddressOf());
        HSTRING sn = nullptr;
        if (cs) cs->get_Name(&sn);
        if (!out.empty()) out += L",";
        out += gn ? WindowsGetStringRawBuffer(gn, nullptr) : L"?";
        out += L"=";
        out += sn ? WindowsGetStringRawBuffer(sn, nullptr) : L"-";
        if (gn) WindowsDeleteString(gn);
        if (sn) WindowsDeleteString(sn);
    }
    return out.empty() ? L"-" : out;
}
static void DumpElementLine(InstanceHandle h, const wchar_t* tag) {
    auto t = g_typeMap.find(h);
    auto n = g_nameMap.find(h);
    bool hv = false, ac = false, at = false;
    const bool have = TaskButtonState(h, &hv, &ac, &at);
    std::wstring th;
    ReadPropText(h, L"BorderThickness", &th);
    const std::wstring bg = BrushDigest(h, L"Background");
    const std::wstring bb = BrushDigest(h, L"BorderBrush");
    const std::wstring vs = VisualStateNames(h);
    LogW(L"[DiagEl] %s h=0x%llX type=\"%s\" name=\"%s\" desc=%d haveState=%d hv=%d ac=%d at=%d BT=%s BG=[%s] BB=[%s] VS=[%s]",
         tag, (unsigned long long)h,
         t != g_typeMap.end() ? t->second.c_str() : L"?",
         n != g_nameMap.end() ? n->second.c_str() : L"?",
         (int)IsTaskListButtonDescendant(h), (int)have, (int)hv, (int)ac, (int)at,
         th.empty() ? L"<null>" : th.c_str(), bg.c_str(), bb.c_str(), vs.c_str());
    // 祖先链：类型 + 名字，确认 BackgroundElement 到底挂在哪个控件下。
    InstanceHandle cur = h;
    for (int depth = 0; depth < 14 && cur; ++depth) {
        auto ct = g_typeMap.find(cur);
        auto cn = g_nameMap.find(cur);
        LogW(L"[DiagEl]   ^%d h=0x%llX type=\"%s\" name=\"%s\"", depth,
             (unsigned long long)cur,
             ct != g_typeMap.end() ? ct->second.c_str() : L"?",
             cn != g_nameMap.end() ? cn->second.c_str() : L"?");
        auto p = g_parentMap.find(cur);
        if (p == g_parentMap.end()) break;
        cur = p->second;
    }
}

/// 把一个元素的属性链里"可能表示状态 / 背景 / 边框"的属性全部打出来。
static void DumpInterestingProps(InstanceHandle h, const wchar_t* tag) {
    IVisualTreeService* svc = VtsBase();
    if (!svc || !h) return;
    unsigned int sc = 0, pc = 0;
    PropertyChainSource* src = nullptr;
    PropertyChainValue* pr = nullptr;
    if (FAILED(svc->GetPropertyValuesChain(h, &sc, &src, &pc, &pr))) return;
    auto t = g_typeMap.find(h);
    auto n = g_nameMap.find(h);
    LogW(L"[DiagChain] %s h=0x%llX type=\"%s\" name=\"%s\" props=%u", tag,
         (unsigned long long)h,
         t != g_typeMap.end() ? t->second.c_str() : L"?",
         n != g_nameMap.end() ? n->second.c_str() : L"?", pc);
    int shown = 0;
    for (unsigned int i = 0; i < pc && shown < 180; ++i) {
        const wchar_t* p = pr[i].PropertyName;
        if (!p) continue;
        if (!(wcsstr(p, L"Is") || wcsstr(p, L"State") || wcsstr(p, L"Select") ||
              wcsstr(p, L"Active") || wcsstr(p, L"Attent") || wcsstr(p, L"Hover") ||
              wcsstr(p, L"Pointer") || wcsstr(p, L"Press") || wcsstr(p, L"Focus") ||
              wcsstr(p, L"Background") || wcsstr(p, L"Border") || wcsstr(p, L"Visibility"))) {
            continue;
        }
        LogW(L"[DiagChain]   %s = %s (type=%s decl=%s)", p,
             pr[i].Value ? pr[i].Value : L"<null>",
             pr[i].Type ? pr[i].Type : L"?",
             pr[i].DeclaringType ? pr[i].DeclaringType : L"?");
        ++shown;
    }
    for (unsigned int i = 0; i < pc; ++i) {
        SysFreeString(pr[i].Type); SysFreeString(pr[i].DeclaringType);
        SysFreeString(pr[i].ValueType); SysFreeString(pr[i].ItemType);
        SysFreeString(pr[i].Value); SysFreeString(pr[i].PropertyName);
    }
    for (unsigned int i = 0; i < sc; ++i) { SysFreeString(src[i].TargetType); SysFreeString(src[i].Name); }
    if (pr) CoTaskMemFree(pr);
    if (src) CoTaskMemFree(src);
}

// 每个元素只完整转储一次，避免 250 ms 轮询把日志刷爆。
static std::set<InstanceHandle> g_diagDumpedButtons;
static std::set<InstanceHandle> g_diagDumpedBg;
static std::set<InstanceHandle> g_diagDumpedTray;
static int g_diagFourStateBudget = 240;
static int g_diagProbeBudget = 3000;
static volatile LONG g_diagExtLogged = 0;
// 每个背景元素的"原生签名"（背景画刷 + 边框画刷 + 边框厚度 + 是否选中）。
// 只要签名变化就打一行 [ProbeBg]，用它观察悬停 / 选中 / 通知各自改了什么。
static std::map<InstanceHandle, std::wstring> g_diagDigestCache;

/// 元素首次出现时做一次完整取证。
static void DiagDumpOnce(InstanceHandle bg) {
    const bool desc = IsTaskListButtonDescendant(bg);
    if (desc) {
        if (g_diagDumpedBg.size() >= 8 || !g_diagDumpedBg.insert(bg).second) return;
        DumpElementLine(bg, L"btn-bg");
        InstanceHandle btn = AncestorOfType(bg, L"Taskbar.TaskListButton");
        if (btn && g_diagDumpedButtons.size() < 2 && g_diagDumpedButtons.insert(btn).second) {
            DumpElementLine(btn, L"button");
            DumpInterestingProps(btn, L"button");
            DumpInterestingProps(bg, L"btn-bg");
        }
    } else {
        if (g_diagDumpedTray.size() >= 4 || !g_diagDumpedTray.insert(bg).second) return;
        DumpElementLine(bg, L"tray-bg");
    }
}

#endif  // SHADEBAR_DIAG_BUILD

/// UI 线程：轮询四态变化，发现变化就置脏/置急。
///
/// 系统没有可靠的状态回调，只能轮询；判定口径与 ApplyColors 完全一致。
static void PollHoverState() {
    auto v = Snapshot();
    // 每个按钮是否处于"选中"：任务栏状态条（RunningIndicator）宽度 >= 10。
    std::set<InstanceHandle> selButtons;
    for (const auto& r : v) {
        if (r.name != L"RunningIndicator") continue;
        double w = 0.0;
        if (ReadNumber(r.handle, L"ActualWidth", &w) && w >= 10.0) {
            InstanceHandle b = TaskButtonOf(r.handle);
            if (b) selButtons.insert(b);
        }
    }
    std::map<InstanceHandle, bool> cur;
    bool changed = false;
    for (const auto& e : v) {
        if (e.name != L"BackgroundElement") continue;
        if (!IsTaskListButtonDescendant(e.handle)) continue;
        InstanceHandle btn = TaskButtonOf(e.handle);
        EnsureButtonWatch(btn);
        const bool sel = btn && selButtons.count(btn) > 0;
        const bool hv = btn && g_hoverButtons.count(btn) > 0;
        bool at = false;
        ClassifyIconBg(e.handle, nullptr, &at);
        const unsigned st = (at ? 4u : 0u) | (sel ? 2u : 0u) | (hv ? 1u : 0u);
        cur[e.handle] = true;
        auto sit = g_bgStateCache.find(e.handle);
        if (sit == g_bgStateCache.end() || sit->second != st) {
            g_bgStateCache[e.handle] = st;
            changed = true;
        }
    }
    if (cur.size() != g_hoverActiveCache.size()) changed = true;
    g_hoverActiveCache.swap(cur);
    for (auto it = g_bgStateCache.begin(); it != g_bgStateCache.end();) {
        if (!cur.count(it->first)) it = g_bgStateCache.erase(it); else ++it;
    }
    if (changed) {
        InterlockedExchange(&g_dirty, 1);
        InterlockedExchange(&g_urgent, 1);
    }
}


/* 上次生效的掩码：只在掩码位关闭时把元素写回原色，避免每拍重复写。 */
static unsigned g_activeMask = 0;

/// 把「隐藏标签」的当前意愿应用到所有已知标签控件。
///
/// 每拍都重写：任务栏的布局/视觉状态 pass 会把 Visibility 刷回去，只写一次会
/// 出现"日志成功、屏幕没变"。日志按"数量/失败数/意愿"变化节流，避免每 250 ms 刷屏。
static void ApplyLabels() {
    if (!g_advised) return;

    std::vector<InstanceHandle> labels;
    EnterCriticalSection(&g_treeCs);
    labels = g_labelHandles;
    LeaveCriticalSection(&g_treeCs);

    const bool wantHide = g_hideLabels != 0;
    int okN = 0, failN = 0;
    if (wantHide) {
        for (InstanceHandle lh : labels) {
            const bool ok = SetEnumProp(lh, L"Visibility", L"Collapsed");
            g_hiddenLabels[lh] = ok ? 1 : 0;
            if (ok) ++okN; else ++failN;
        }
    } else if (!g_hiddenLabels.empty()) {
        for (auto& kv : g_hiddenLabels) {
            if (!kv.second) continue;
            if (SetEnumProp(kv.first, L"Visibility", L"Visible")) ++okN; else ++failN;
        }
        g_hiddenLabels.clear();
    } else {
        return;
    }

    static size_t lastKnown = (size_t)-1;
    static int lastFail = -1;
    static int lastWant = -1;
    if (labels.size() != lastKnown || failN != lastFail || (int)wantHide != lastWant) {
        lastKnown = labels.size();
        lastFail = failN;
        lastWant = (int)wantHide;
        LogW(L"[Glom] labels want=%d ok=%d fail=%d known=%zu",
             (int)wantHide, okN, failN, labels.size());
    }
}

static void ApplyColors() {
    if (!g_ipc) return;
    const ShadeBarIpc cmd = *g_ipc;
    const unsigned mask = cmd.reserved[0];

    auto v = Snapshot();

    // 选中态判定：每个任务栏按钮下若有宽度 >= 10 的状态条，就算选中。
    // 一次应用只读一遍，避免在背景元素循环里反复做属性链查询。
    std::set<InstanceHandle> selectedButtons;
    std::set<InstanceHandle> indSeen;
    g_selButtons.clear();
    for (const auto& e : v) {
        if (e.name != L"RunningIndicator") continue;
        double w = 0.0;
        const bool haveW = ReadNumber(e.handle, L"ActualWidth", &w);
        InstanceHandle b = TaskButtonOf(e.handle);
        if (!b) continue;
        indSeen.insert(e.handle);
        // 所有指示条都挂尺寸监听：宽度越过 10 的那一帧立即重绘选中底色。
        EnsureIndicatorWatch(e.handle, b);
        if (haveW && w >= 10.0) {
            selectedButtons.insert(b);
            g_selButtons.insert(b);
        }
    }

    if (g_chevronHandle && !InterlockedExchange(&g_chevronDumped, 1)) {
        unsigned idx = 0;
        const bool hasFg = IndexFromChain(g_chevronHandle, L"Foreground", &idx);
        LogW(L"[Tray+] chevron Foreground %s idx=%u",
             hasFg ? L"ok" : L"MISSING", hasFg ? idx : 0u);
    }
    // v1.5.5 取证：每拍回读 chevron 的 Foreground 实际颜色，与目标色对比。
    // 旧日志只证明"属性槽存在"（idx=876），无法区分"真染上"与"写了 WinComp 不读"。
    // 节流：前 10 拍每拍打，其后每 30 拍一次（约 60 s），避免刷屏。
    if (g_chevronHandle && cmd.trayGlyphColor != 0) {
        static volatile LONG diagSeq = 0;
        const long s = InterlockedIncrement(&diagSeq);
        if (s <= 10 || (s % 30) == 0) {
            unsigned now = 0;
            const bool rb = ReadBrushColor(g_chevronHandle, L"Foreground", &now);
            LogW(L"[Diag] chevron RB want=%08X got=%08X rb=%d adds=%ld rems=%ld",
                 cmd.trayGlyphColor, now, rb ? 1 : 0,
                 (long)g_chevronAdds, (long)g_chevronRemoves);
        }
    }
    int nTime = 0, nDate = 0, nTray = 0, nInd = 0, nUndo = 0, nShared = 0;
    int nHoverUndo = 0;
    // 本轮仍生效的悬停画刷：用于兼容旧版本残留的系统画刷染色。
    std::set<InstanceHandle> hoverSeen;
    // 本轮出现过的 BackgroundElement（用于回收已消失元素的图层）。
    std::set<InstanceHandle> bgElems;
    // 本轮出现过的任务栏按钮（用于回收已消失按钮的悬停监听）。
    std::set<InstanceHandle> btnSeen;
    // 事件回调用的索引：每轮全量扫描重建。
    g_appButtons.clear();
    g_btnBg.clear();
    g_bgTarget.clear();
    const bool extOk = ExtReady();
    ShadeBarIpcExt ext{};
    if (extOk) ext = *g_ipcExt;
#if SHADEBAR_DIAG_BUILD
    // 一次性打印宿主下发的全部目标色，确认"键对错位置"不是宿主侧的锅。
    if (!InterlockedExchange(&g_diagExtLogged, 1)) {
        LogW(L"[DiagExt] extReady=%d mask=%X flags=%u hover=%08X default=%08X selected=%08X attention=%08X bh=%08X bs=%08X proto=%X",
             (int)extOk, mask, ext.flags, cmd.reserved[4], ext.defaultBg,
             ext.selectedBg, ext.attentionBg, ext.borderHover, ext.borderSelected,
             g_ipc->reserved[5]);
    }
#endif
    // 本轮是否把指示条从"着色"还原回了系统画刷。还原后共享画刷失去引用，
    // 句柄缓存必须丢弃（见循环后的注释与条目 4 的现场）。
    bool indRestored = false;

    // 树组成诊断：只在变化时打一行，用来区分"元素没进树"和"进了树但写不进去"。
    {
        int cT = 0, cD = 0, cG = 0, cI = 0, cO = 0;
        for (const auto& e : v) {
            if (e.name == L"TimeInnerTextBlock") ++cT;
            else if (e.name == L"DateInnerTextBlock") ++cD;
            else if (e.name == L"InnerTextBlock") ++cG;
            else if (e.name == L"RunningIndicator") ++cI;
            else ++cO;
        }
        static int lastSig = -1;
        const int sig = ((((cT * 31 + cD) * 31 + cG) * 31 + cI) * 31 + cO);
        if (sig != lastSig) {
            lastSig = sig;
            LogW(L"[Tree] n=%d time=%d date=%d tray=%d ind=%d other=%d",
                 (int)v.size(), cT, cD, cG, cI, cO);
        }
    }

    for (auto& e : v) {
        if (e.name == L"TimeInnerTextBlock") {
            if (mask & kMaskTime) {
                if (g_restore.time == 0) { unsigned a = 0; if (ReadBrushColor(e.handle, L"Foreground", &a)) g_restore.time = a; }
                if (SetColorProp(e.handle, L"Foreground", cmd.timeColor)) ++nTime;
            } else if ((g_activeMask & kMaskTime) && g_restore.time != 0) {
                // 用户刚关掉"时间"开关：写回系统原色（绝不是 ClearProperty）
                if (SetColorProp(e.handle, L"Foreground", g_restore.time)) ++nUndo;
            }
        } else if (e.name == L"DateInnerTextBlock") {
            if (mask & kMaskDate) {
                if (g_restore.date == 0) { unsigned a = 0; if (ReadBrushColor(e.handle, L"Foreground", &a)) g_restore.date = a; }
                if (SetColorProp(e.handle, L"Foreground", cmd.dateColor)) ++nDate;
            } else if ((g_activeMask & kMaskDate) && g_restore.date != 0) {
                if (SetColorProp(e.handle, L"Foreground", g_restore.date)) ++nUndo;
            }
        } else if (e.name == L"InnerTextBlock") {
            if (mask & kMaskTray) {
                if (g_restore.tray == 0) { unsigned a = 0; if (ReadBrushColor(e.handle, L"Foreground", &a)) g_restore.tray = a; }
                const bool wroteTray = SetColorProp(e.handle, L"Foreground", cmd.trayGlyphColor);
                if (wroteTray) ++nTray;
            } else if ((g_activeMask & kMaskTray) && g_restore.tray != 0) {
                if (SetColorProp(e.handle, L"Foreground", g_restore.tray)) ++nUndo;
            }
        } else if (e.name == L"RunningIndicator") {
            // Width 实测多为 "Auto"，真实宽度在 ActualWidth：
            // 正常态约 6 px、选中态约 16 px，这是区分两态的唯一可靠依据。
            double w = 0.0;
            bool selected = ReadNumber(e.handle, L"ActualWidth", &w) && w >= 10.0;
            // 顺手刷新状态缓存：本拍已经读过宽度，轮询就不必把同一状态再判成"变化"。
            g_indSelState[e.handle] = selected;

            if (mask & kMaskIndicator) {
                // 先记录每一层画刷的原色（必须在任何写入之前）。
                // 此时 g_lastInd* 还是上一拍的值，可识别并修正"读到残留色"的情况。
                RecordBrushOrigins(e.handle, L"Fill");

                // 再缓存原色（同样必须在写入之前）。
                // 选中态取第一个不透明层：首层可能是透明覆盖层，不能拿它当原色。
                if (selected) {
                    if (g_restore.indSelected == 0) {
                        InstanceHandle bh = BrushHandleOfProp(e.handle, L"Fill");
                        unsigned a = 0;
                        if (bh && ReadColorOfBrush(bh, &a) && ((a >> 24) & 0xFF) != 0) {
                            g_restore.indSelected = a;
                        }
                    }
                } else if (g_restore.indNormal == 0) {
                    unsigned a = 0;
                    if (ReadBrushColor(e.handle, L"Fill", &a)) g_restore.indNormal = a;
                }

                // 记录本拍下发色，供下一拍识别"原色是否其实是残留"与退出还原映射。
                g_lastIndNormal = cmd.indicatorNormalColor;
                g_lastIndSelected = cmd.indicatorSelectedColor;

                // 正常态：把**同一个**共享画刷赋给它（方案 B）。之后换色只改那个
                //        对象的 Color，全部指示条同刻变；SetProperty 本身是幂等的，
                //        重复赋同一个画刷不会造成视觉变化。
                // 选中态：VisualState 会把 Fill 换成它自己的画刷，共享画刷在这里无效，
                //        仍走"元素 Fill + 画刷 Color"双写 + 逐层染色。
                // 正常态与选中态用不同的目标色（S-52/S-53 与 S-54/S-55 各自独立）。
                const unsigned want = selected ? cmd.indicatorSelectedColor
                                               : cmd.indicatorNormalColor;
                InstanceHandle shared = EnsureSharedBrush(cmd.indicatorNormalColor);
                bool wroteElem = false;
                bool wroteBrush = false;
                if (!selected && shared) {
                    // 已经是这个共享画刷就跳过写。SetProperty 幂等，但每条每次都写会拖慢
                    // 一次全量扫描（实测 14 条各 4~6 ms），连带把悬停/通知的帧挤掉。
                    // 共享画刷换色时元素自动跟着变，不需要重写。
                    const InstanceHandle curFill = BrushHandleOfProp(e.handle, L"Fill");
                    if (curFill && curFill == shared) {
                        wroteElem = false;
                    } else {
                        wroteElem = SetBrushProp(e.handle, L"Fill", shared);
                        if (!wroteElem) {
                            // 缓存的句柄可能在上一轮"关闭图标区"的还原后失效：
                            // 丢弃重建一次再试，否则正常态会一直停在系统色，
                            // 直到一次视觉状态切换触发整树重建才恢复。
                            ResetSharedBrush();
                            shared = EnsureSharedBrush(cmd.indicatorNormalColor);
                            if (shared) wroteElem = SetBrushProp(e.handle, L"Fill", shared);
                        }
                    }
                    if (wroteElem) ++nShared;
                } else {
                    wroteElem = SetColorProp(e.handle, L"Fill", want);
                    wroteBrush = SetBrushColorOfProp(e.handle, L"Fill", want);
                }

                // 写完必须回读。SetProperty 返回 S_OK 只代表"写进去了"，
                // 不代表渲染层取的是这个值（v1.1.3 的根因就是写进被压住的层）。
                InstanceHandle bhNow = BrushHandleOfProp(e.handle, L"Fill");
                unsigned nowCol = 0;
                bool rbOk = bhNow && ReadColorOfBrush(bhNow, &nowCol);
                int nAll = 0;
                if (selected && (!rbOk || nowCol != want)) {
                    // 选中态 Fill 有 3 层，首层不一定是渲染取用的那层：逐层都染。
                    // 只对选中态做——正常态画刷被数十处共享，逐层染会波及别的元素。
                    nAll = SetAllBrushColorsOfProp(e.handle, L"Fill", want);
                    rbOk = bhNow && ReadColorOfBrush(bhNow, &nowCol);
                }
                if (wroteElem || wroteBrush || nAll) {
                    ++nInd;
#if !SHADEBAR_DIAG_BUILD
                    LogW(L"[Ind] h=0x%llX w=%.1f %s b=0x%llX -> %08X (elem=%d brush=%d all=%d rb=%08X ok=%d)",
                         (unsigned long long)e.handle, w,
                         selected ? L"选中" : L"正常",
                         (unsigned long long)(selected ? 0 : shared),
                         want, (int)wroteElem, (int)wroteBrush, nAll,
                         nowCol, (int)rbOk);
#endif
                } else if (g_indFailBudget > 0) {
                    // 元素在树里、但两条写入路径都失败：Fill 索引取不到 / 画刷句柄取不到 /
                    // SetProperty 被拒。打出来才知道该补哪条兜底路径。
                    --g_indFailBudget;
                    unsigned int fillIdx = 0;
                    const bool fillFound = IndexFromChain(e.handle, L"Fill", &fillIdx);
                    const bool brushFound = BrushHandleOfProp(e.handle, L"Fill") != 0;
                    LogW(L"[IndFail] h=0x%llX w=%.1f fillFound=%d idx=%u brushFound=%d",
                         (unsigned long long)e.handle, w,
                         (int)fillFound, fillIdx, (int)brushFound);
                }
            } else if (g_activeMask & kMaskIndicator) {
                // 元素自身 Fill 槽统一复位为系统正常态颜色：选中态下它被 VisualState
                // 压住，取消选中后露出来的也不会是我们染的目标色。
                if (g_restore.indNormal && SetColorProp(e.handle, L"Fill", g_restore.indNormal)) ++nUndo;
                nUndo += RestoreTintedLayersOf(e.handle, L"Fill",
                                               g_lastIndNormal, g_lastIndSelected,
                                               g_restore.indNormal, g_restore.indSelected);
                if (selected) {
                    const unsigned target = g_restore.indSelected ? g_restore.indSelected
                                                                  : g_restore.indNormal;
                    if (target) nUndo += SetAllBrushColorsOfProp(e.handle, L"Fill", target);
                }
                indRestored = true;
            }
        } else if (e.name == L"BackgroundElement") {
            InstanceHandle btn = TaskButtonOf(e.handle);
            // 只处理 TaskbarFrameRepeater 下的应用按钮：托盘、^、开始/搜索都不碰。
            // 固定但未启动的图标没有 RunningIndicator，也属于应用按钮，必须一并着色。
            const bool app = btn && IsAppButton(btn);
            if (app) {
                bgElems.insert(e.handle);
                btnSeen.insert(btn);
                g_appButtons.insert(btn);
                g_btnBg[btn] = e.handle;
                EnsureButtonWatch(btn);
                // 通知态靠 Background 依赖属性变化触发，尽快重绘（不等全量轮询）。
                EnsureBackgroundWatcher(e.handle);
            } else {
                RemovePlate(e.handle);
                SyncPulse(e.handle, false);
                continue;
            }
            const bool sel = btn && selectedButtons.count(btn) > 0;
            const bool hv = btn && g_hoverButtons.count(btn) > 0;
            bool at = false;
            ClassifyIconBg(e.handle, nullptr, &at);
            g_atCache[e.handle] = at;

#if SHADEBAR_DIAG_BUILD
            // 取证构建：完整转储元素/属性链/四态画刷，不写任何颜色。
            DiagDumpOnce(e.handle);
            (void)sel; (void)hv; (void)at;
#else
            const bool bgGate = !extOk || (ext.flags & 2u) != 0;
            const bool bgOn = (mask & kMaskHover) != 0 && bgGate;
            const bool borderOn = extOk && (mask & kMaskBorder) && (ext.flags & 1u) &&
                                  (hv || sel) && !at;
            if (bgOn || borderOn) {
                // 优先级与"悬停 +20"由 ComputePlateTargets 统一实现：
                // 事件路径（UpdateButtonNow）和这里共用同一份，避免再次出现
                // "事件路径还在旧顺序、要等全扫才变色"的慢半拍（2026-12-07 验收）。
                unsigned want = 0;
                unsigned strokeWant = 0;
                if (extOk) {
                    const PlateTargets t = ComputePlateTargets(at, hv, sel, bgOn, borderOn,
                                                               ext, cmd.reserved[4]);
                    want = t.bg;
                    strokeWant = t.stroke;
                } else if (bgOn) {
                    // 老回退：读不到扩展四色时只补悬停色（保持历史行为）。
                    want = cmd.reserved[4];
                }
                g_bgTarget[e.handle] = want;
                SyncPulse(e.handle, bgOn && at);
                UpdatePlate(e.handle, want, strokeWant, borderOn, bgOn && at, bgOn);

                // 验收辅助：四态变化时各打一行，便于对照"到底识别成了哪一态"。
                static std::map<InstanceHandle, unsigned> lastState;
                static int stateLogBudget = 400;
                const unsigned st = (at ? 4u : 0u) | (sel ? 2u : 0u) | (hv ? 1u : 0u);
                auto ls = lastState.find(e.handle);
                if (ls == lastState.end() || ls->second != st) {
                    lastState[e.handle] = st;
                    if (stateLogBudget > 0) {
                        --stateLogBudget;
                        LogW(L"[BgState] h=0x%llX btn=0x%llX at=%d sel=%d hv=%d border=%d want=%08X",
                             (unsigned long long)e.handle, (unsigned long long)btn,
                             (int)at, (int)sel, (int)hv, (int)borderOn, want);
                    }
                }
            } else {
                RemovePlate(e.handle);
                SyncPulse(e.handle, false);
            }
#endif
        }
    }
    // 图标底色/边框：清掉已消失按钮的自有图层；功能整体关闭时全部移除并还原系统层。
    if (mask & (kMaskHover | kMaskBorder)) {
        g_lastHover = (mask & kMaskHover) ? cmd.reserved[4] : 0;
        std::vector<InstanceHandle> stale;
        for (const auto& kv : g_plates) {
            if (!bgElems.count(kv.first)) stale.push_back(kv.first);
        }
        for (InstanceHandle h : stale) { RemovePlate(h); g_pulsing.erase(h); }
        if (!stale.empty()) RefreshPulseCount();
        // 兼容旧版本可能残留的系统画刷染色记录。
        if (mask & kMaskHover) {
            for (auto it = g_hoverBrushOrig.begin(); it != g_hoverBrushOrig.end();) {
                if (hoverSeen.count(it->first)) { ++it; continue; }
                if (SetBrushColorDirect(it->first, it->second)) ++nHoverUndo;
                it = g_hoverBrushOrig.erase(it);
            }
        }
    } else if (g_activeMask & (kMaskHover | kMaskBorder)) {
        RemoveAllPlates();
        nHoverUndo += RestoreHoverBrushes();
        g_bgTarget.clear();
        g_hoverBrushSet.clear();
        g_attentionBrushSet.clear();
        g_pulsing.clear();
    InterlockedExchange(&g_pulseN, 0);
        g_attnSeenTick.clear();
        g_appButtons.clear();
        g_btnBg.clear();
        g_selButtons.clear();
        DropAllIndicatorWatches();
    }
    if (!(mask & kMaskHover)) g_lastHover = 0;
    nUndo += nHoverUndo;

    // 按钮已从任务栏消失：注销它的指针监听，避免句柄复用后误判悬停。
    {
        std::vector<InstanceHandle> staleBtns;
        for (const auto& kv : g_btnWatch) {
            if (!btnSeen.count(kv.first)) staleBtns.push_back(kv.first);
        }
        for (InstanceHandle b : staleBtns) DropButtonWatch(b);
        std::vector<InstanceHandle> staleInd;
        for (const auto& kv : g_indWatch) {
            if (!indSeen.count(kv.first)) staleInd.push_back(kv.first);
        }
        for (InstanceHandle h : staleInd) DropIndicatorWatch(h);
    }

    if (mask & (kMaskHover | kMaskBorder)) {
        static size_t lastPlateN = (size_t)-1;
        static int lastHU = -1;
        if (g_plates.size() != lastPlateN || nHoverUndo != lastHU) {
            lastPlateN = g_plates.size();
            lastHU = nHoverUndo;
            LogW(L"[Plate] layers=%zu restored=%d want=%08X",
                 g_plates.size(), nHoverUndo, g_lastHover);
        }
    }
    // 图标区判定关闭时，正常态的 Fill 已被换回系统画刷，共享画刷随之失去引用。
    // 不清缓存的话，重新打开时 EnsureSharedBrush 会返回一个失效句柄，正常态
    // 指示条直到一次视觉状态切换（触发整树重建）才恢复——条目 4 的根因。
    if (indRestored) {
        if (g_sharedIndBrush && g_restore.indNormal) {
            SetBrushColorDirect(g_sharedIndBrush, g_restore.indNormal);
        }
        ResetSharedBrush();
        LogW(L"[Shared] 图标区关闭，已丢弃共享画刷缓存");
    }
    // 共享画刷状态：只在变化时打一行，用来证明"所有正常态指示条指向同一个对象"。
    if (mask & kMaskIndicator) {
        static InstanceHandle lastB = 0;
        static unsigned lastC = 0;
        static int lastN = -1;
        if (g_sharedIndBrush != lastB || g_sharedIndColor != lastC || nShared != lastN) {
            lastB = g_sharedIndBrush; lastC = g_sharedIndColor; lastN = nShared;
            LogW(L"[Shared] b=0x%llX color=%08X assigned=%d",
                 (unsigned long long)g_sharedIndBrush, g_sharedIndColor, nShared);
        }
    }

    g_activeMask = mask;
    const int nLayers = (int)g_plates.size();
    if (nTime + nDate + nTray + nInd + nLayers > 0) InterlockedExchange(&g_touched, 1);
    LogW(L"[Apply] seq=%ld mask=%X time=%d date=%d tray=%d ind=%d layers=%d undo=%d",
         (long)cmd.seq, mask, nTime, nDate, nTray, nInd, nLayers, nUndo);
    InterlockedExchange(&g_applied, cmd.seq);
    InterlockedExchange(&g_dirty, 0);
}

static void RestoreAll() {
    // 先停掉属性监听与悬停目标色，避免还原过程中回调又把它染回去。
    // 这一步不受"从未改过色"的早退影响：监听本身也要注销。
    g_lastHover = 0;
    DropAllBackgroundWatchers();
    if (!g_touched && g_hoverBrushOrig.empty() && g_ownBg.empty()
        && g_ownBorder.empty() && g_borderOrig.empty()) {
        LogW(L"[Restore] 从未改过色，跳过（避免误清空系统视觉状态）");
        InterlockedExchange(&g_applied, 0);
        return;
    }
    auto v = Snapshot();
    int n = 0, nSelLayers = 0, nNormLayers = 0, nFail = 0;
    for (auto& e : v) {
        if (e.name == L"TimeInnerTextBlock" || e.name == L"DateInnerTextBlock") {
            unsigned orig = (e.name == L"TimeInnerTextBlock") ? g_restore.time : g_restore.date;
            if (orig) { if (SetColorProp(e.handle, L"Foreground", orig)) ++n; }
            else if (ClearColorProp(e.handle, L"Foreground")) ++n;
        } else if (e.name == L"InnerTextBlock") {
            if (g_restore.tray) { if (SetColorProp(e.handle, L"Foreground", g_restore.tray)) ++n; }
            else if (ClearColorProp(e.handle, L"Foreground")) ++n;
        } else if (e.name == L"RunningIndicator") {
            double w = -1.0;
            const bool wOk = ReadNumber(e.handle, L"ActualWidth", &w);
            const bool selected = wOk && w >= 10.0;
            int failN = 0;
            // 1) 先按内容收回：此时属性链里还留着染色层，按"是哪种染色"映射回对应原色。
            const int tinted = RestoreTintedLayersOf(
                e.handle, L"Fill", g_lastIndNormal, g_lastIndSelected,
                g_restore.indNormal, g_restore.indSelected, &failN);
            // 2) 仍在选中态的，兜底把每一层都写回选中态原色（首层可能是透明覆盖层）。
            int allN = 0;
            if (selected) {
                const unsigned target = g_restore.indSelected ? g_restore.indSelected
                                                              : g_restore.indNormal;
                if (target) allN = SetAllBrushColorsOfProp(e.handle, L"Fill", target);
            }
            // 3) 元素自身 Fill 槽复位为正常态原色（选中态下被 VisualState 压住）。
            if (g_restore.indNormal && SetColorProp(e.handle, L"Fill", g_restore.indNormal)) ++n;
            LogW(L"[Restore-Ind] h=0x%llX w=%s%.1f sel=%d tinted=%d all=%d",
                 (unsigned long long)e.handle, wOk ? L"" : L"?", w, (int)selected, tinted, allN);
            nSelLayers += selected ? (tinted + allN) : 0;
            nNormLayers += selected ? 0 : tinted;
            nFail += failN;
        }
    }
    // 4) 句柄表兜底：选中态画刷可能已经从属性链里消失（视觉/合成层仍引用它），
    //    按记录的画刷对象直接写回原色。句柄失效时写失败，无害。
    int nMap = 0;
    for (const auto& kv : g_indBrushOrig) {
        if (SetBrushColorDirect(kv.first, kv.second)) ++nMap;
        else ++nFail;
    }
    // 5) 悬停背景画刷同样按记录写回原色（句柄失效时写失败，无害）。
    const int nHoverBack = RestoreHoverBrushes();
    // 6) 四态背景 / 图标边框：撤掉自建画刷，再把系统画刷写回原色。
    int nOwn = 0;
    for (const auto& kv : g_ownBg) {
        if (ClearColorProp(kv.first, L"Background")) ++nOwn;
    }
    g_ownBg.clear();
    for (const auto& kv : g_ownPanelBg) {
        if (ClearPropByBrushHandle(kv.first, L"Background", kv.second)) ++nOwn;
    }
    g_ownPanelBg.clear();
    for (const auto& kv : g_ownBorder) {
        if (ClearColorProp(kv.first, L"BorderBrush")) ++nOwn;
    }
    g_ownBorder.clear();
    int nBorderBack = 0;
    for (const auto& kv : g_borderOrig) {
        if (SetBrushColorDirect(kv.first, kv.second)) ++nBorderBack;
    }
    g_borderOrig.clear();
    g_bgTarget.clear();
    RemoveAllPlates();
    DropAllButtonWatches();
    DropAllIndicatorWatches();
    g_pulsing.clear();
    InterlockedExchange(&g_pulseN, 0);
    g_btnBg.clear();
    g_appButtons.clear();
    g_selButtons.clear();
    g_attnSeenTick.clear();
    g_atCache.clear();
    g_lastHoverBg = 0;
    LogW(L"[Restore] restored=%d (cache t=%08X d=%08X g=%08X n=%08X s=%08X) "
         L"选中层=%d 正常层=%d 画刷表=%d/%d 悬停=%d 自建=%d 边框=%d",
         n, g_restore.time, g_restore.date, g_restore.tray,
         g_restore.indNormal, g_restore.indSelected,
         nSelLayers, nNormLayers, nMap, (int)g_indBrushOrig.size(), nHoverBack,
         nOwn, nBorderBack);
    if (nFail) LogW(L"[Restore] 写回失败 %d 层", nFail);
    g_indBrushOrig.clear();
    // 还原已把共享画刷从元素上换下来，句柄不要留到下一轮。
    ResetSharedBrush();
    InterlockedExchange(&g_applied, 0);
}

/// UI 线程：只读指示条的 ActualWidth，检测"选中 ↔ 正常"切换。
///
/// 为什么必须在这里读：属性读取只能回 XAML UI 线程，否则 RPC_E_WRONG_THREAD。
/// 为什么需要它：见 g_indSelState 的注释——状态切换没有可用的回调，只能轮询。
/// 只做读取与比较，真正改色仍交给 ApplyColors，避免两处写颜色逻辑。
static void PollIndicatorState() {
    auto v = Snapshot();
    std::map<InstanceHandle, bool> cur;
    bool changed = false;
    for (const auto& e : v) {
        if (e.name != L"RunningIndicator") continue;
        double w = 0.0;
        const bool sel = ReadNumber(e.handle, L"ActualWidth", &w) && w >= 10.0;
        cur[e.handle] = sel;
        auto it = g_indSelState.find(e.handle);
        if (it == g_indSelState.end() || it->second != sel) changed = true;
    }
    if (cur.size() != g_indSelState.size()) changed = true;
    g_indSelState.swap(cur);
    if (changed) {
        InterlockedExchange(&g_dirty, 1);
        InterlockedExchange(&g_urgent, 1);
    }
}

// ---------------------------------------------------------------- HitTest 只读探针
//
// 只回答四个问题：HitTest 能否调用（P1）、RECT 用哪种坐标（P2）、
// 返回的句柄能否当场读出 Name/Type（P3）、新窗口出现后指示条数量是否增加（P4）。
// 这一段是取证工具：只读，不改任何属性、不碰 g_tree、不改订阅状态机。
// 触发源是 IPC reserved[2]，宿主检测到哨兵文件时写非 0，载荷读取后立即清零。

// 读元素自身的 Name / Type。属性链第 0 个 source 就是元素本身，其 Name /
// TargetType 与 Add 事件里的 VisualElement.Name / Type 同源。
static void ProbeReadIdentity(InstanceHandle h, std::wstring* name, std::wstring* type) {
    name->clear();
    type->clear();
    IVisualTreeService* svc = VtsBase();
    if (!svc || !h) return;

    unsigned int sc = 0, pc = 0;
    PropertyChainSource* src = nullptr;
    PropertyChainValue* pr = nullptr;
    if (FAILED(svc->GetPropertyValuesChain(h, &sc, &src, &pc, &pr))) return;
    if (sc > 0) {
        if (src[0].Name) *name = src[0].Name;
        if (src[0].TargetType) *type = src[0].TargetType;
    }
    if (name->empty()) {
        for (unsigned int i = 0; i < pc; ++i) {
            if (pr[i].PropertyName && wcscmp(pr[i].PropertyName, L"Name") == 0 && pr[i].Value) {
                *name = pr[i].Value;
                break;
            }
        }
    }
    for (unsigned int i = 0; i < pc; ++i) {
        SysFreeString(pr[i].Type); SysFreeString(pr[i].DeclaringType);
        SysFreeString(pr[i].ValueType); SysFreeString(pr[i].ItemType);
        SysFreeString(pr[i].Value); SysFreeString(pr[i].PropertyName);
    }
    for (unsigned int i = 0; i < sc; ++i) {
        SysFreeString(src[i].TargetType); SysFreeString(src[i].Name);
    }
    if (pr) CoTaskMemFree(pr);
    if (src) CoTaskMemFree(src);
}

// 对照组：UIA 能否看到 Name=RunningIndicator 的后代。只查询、失败只记日志。
static void ProbeUiaCount(HWND tray) {
    IUIAutomation* ui = nullptr;
    HRESULT hr = CoCreateInstance(CLSID_CUIAutomation, nullptr, CLSCTX_INPROC_SERVER,
                                  __uuidof(IUIAutomation), (void**)&ui);
    if (FAILED(hr) || !ui) {
        LogW(L"[Probe] UIA hr=0x%08X count=-1", (unsigned)hr);
        return;
    }
    IUIAutomationElement* root = nullptr;
    hr = ui->ElementFromHandle((UIA_HWND)tray, &root);
    int found = -1;
    if (SUCCEEDED(hr) && root) {
        VARIANT v;
        VariantInit(&v);
        V_VT(&v) = VT_BSTR;
        V_BSTR(&v) = SysAllocString(L"RunningIndicator");
        IUIAutomationCondition* cond = nullptr;
        hr = ui->CreatePropertyCondition(UIA_NamePropertyId, v, &cond);
        if (SUCCEEDED(hr) && cond) {
            IUIAutomationElementArray* arr = nullptr;
            hr = root->FindAll(TreeScope_Descendants, cond, &arr);
            if (SUCCEEDED(hr) && arr) {
                int n = 0;
                if (SUCCEEDED(arr->get_Length(&n))) found = n;
                arr->Release();
            }
            cond->Release();
        }
        VariantClear(&v);
        root->Release();
    }
    LogW(L"[Probe] UIA hr=0x%08X count=%d", (unsigned)hr, found);
    ui->Release();
}

static void UiProbeProc() {
    // 与 UiPollProc 一样不 SetEvent：主循环不等探针结束，避免打乱 apply 同步。
    const HWND tray = FindWindowW(L"Shell_TrayWnd", nullptr);
    const DWORD probeTid = GetCurrentThreadId();
    LogW(L"[Probe] ==== BEGIN tid=%lu hwnd=0x%p ====", probeTid, (void*)tray);
    if (!g_diag) {
        LogW(L"[Probe] P1 hr=0x80004005 count=0 (no diagnostics)");
        LogW(L"[Probe] ==== END ====");
        return;
    }

    // A. 环境与前提诊断。GetUiLayer 返回视觉诊断根 IInspectable**，不是矩形，勿当坐标用。
    const UINT dpiSys = GetDpiForSystem();
    const UINT dpiTray = tray ? GetDpiForWindow(tray) : 0;
    LogW(L"[Probe] ENV tid=%lu dpiSys=%u dpiTray=%u", probeTid, dpiSys, dpiTray);
    LogW(L"[Probe] AFFINITY setSiteTid=%lu probeTid=%lu", (unsigned long)g_setSiteTid,
         (unsigned long)probeTid);
    IInspectable* layer = nullptr;
    const HRESULT hrLayer = g_diag->GetUiLayer(&layer);
    LogW(L"[Probe] GetUiLayer hr=0x%08X ptr=%p", (unsigned)hrLayer, (void*)layer);
    if (layer) layer->Release();

    RECT wr{};
    if (!tray || !GetWindowRect(tray, &wr)) wr = { 0, 0, 0, 0 };
    RECT cr{};
    if (tray && GetClientRect(tray, &cr)) {
        POINT tl{ cr.left, cr.top }, br{ cr.right, cr.bottom };
        ClientToScreen(tray, &tl);
        ClientToScreen(tray, &br);
        cr = { tl.x, tl.y, br.x, br.y };
    }
    RECT icons = wr;
    if (wr.right > wr.left) {
        icons.right = wr.left + (wr.right - wr.left) / 2;  // 图标区在左半段
        icons.top += 2;
        icons.bottom -= 2;
    }
    // B. 七种候选坐标系。C0-C2 屏幕物理（原 3 条），C3 原点小矩形判"整块越界"，
    //    C4 任务栏根局部，C5 窗口 DIP，C6 全屏 DIP。任一 C3-C6 S_OK 即坐标系问题。
    UINT dpi = dpiTray ? dpiTray : dpiSys;
    if (!dpi) dpi = 96;
    const float scale = dpi / 96.0f;
    auto toDip = [scale](const RECT& r) -> RECT {
        return { (LONG)(r.left / scale), (LONG)(r.top / scale),
                 (LONG)(r.right / scale), (LONG)(r.bottom / scale) };
    };
    const RECT rects[7] = {
        wr,                                                               // C0 window     屏幕物理
        cr,                                                               // C1 client     屏幕物理
        icons,                                                            // C2 icons      屏幕物理
        { 0, 0, 100, 100 },                                               // C3 origin     原点小矩形
        { 0, 0, wr.right - wr.left, wr.bottom - wr.top },                 // C4 local      任务栏根局部
        toDip(wr),                                                        // C5 dip-window C0 的 DIP 版
        { 0, 0, (LONG)GetSystemMetrics(SM_CXSCREEN) * 96 / (LONG)dpi,     // C6 dip-screen 全屏 DIP
               (LONG)GetSystemMetrics(SM_CYSCREEN) * 96 / (LONG)dpi },
    };
    const wchar_t* labels[7] = {
        L"window", L"client", L"icons", L"origin", L"local", L"dip-window", L"dip-screen"
    };

    // 同一个指示条会被多块矩形命中；用句柄去重，SUMMARY 才等于真实指示条数。
    std::map<InstanceHandle, bool> seenInd;
    bool allInvalidArg = true;
    for (int ri = 0; ri < 7; ++ri) {
        unsigned int count = 0;
        InstanceHandle* handles = nullptr;
        const HRESULT hr = g_diag->HitTest(rects[ri], &count, &handles);
        if (hr != E_INVALIDARG) allInvalidArg = false;
        const RECT& r = rects[ri];
        LogW(L"[Probe] P1 rect=%d hr=0x%08X count=%u handles=%p",
             ri, (unsigned)hr, count, (void*)handles);
        LogW(L"[Probe] P2 rect=%d label=%s RECT=(%ld,%ld,%ld,%ld) count=%u handles=%p",
             ri, labels[ri], r.left, r.top, r.right, r.bottom, count, (void*)handles);
        if (FAILED(hr) || !handles) continue;

        unsigned int readOk = 0, hitLogged = 0;
        for (unsigned int i = 0; i < count; ++i) {
            // 必须在同一调用栈内立刻读：句柄只当次有效（铁律 6）。
            std::wstring name, type;
            ProbeReadIdentity(handles[i], &name, &type);
            if (!name.empty() || !type.empty()) ++readOk;
            const bool isInd = (name == L"RunningIndicator");
            const bool isRect = (type == L"Windows.UI.Xaml.Shapes.Rectangle");
            if (isInd && !seenInd.count(handles[i])) seenInd[handles[i]] = true;
            if ((isInd || isRect) && hitLogged < 20) {
                LogW(L"[Probe] HIT h=0x%llX name=%s type=%s",
                     (unsigned long long)handles[i],
                     name.empty() ? L"-" : name.c_str(),
                     type.empty() ? L"-" : type.c_str());
                ++hitLogged;
            }
        }
        LogW(L"[Probe] P3 rect=%d scanned=%u readOk=%u hitLogged=%u", ri, count, readOk, hitLogged);
        CoTaskMemFree(handles);
    }

    // C. 七种坐标全 E_INVALIDARG：判别实现是否把 count 当输入容量（传 0 被拒）。
    //    若 BUF S_OK，正式代码预分配缓冲区即可绕开，无需改坐标。
    if (allInvalidArg) {
        const unsigned CAP = 512;
        InstanceHandle* orig = (InstanceHandle*)CoTaskMemAlloc(CAP * sizeof(InstanceHandle));
        unsigned n = CAP;
        InstanceHandle* p = orig;
        const HRESULT hrB = g_diag->HitTest(rects[0], &n, &p);
        LogW(L"[Probe] BUF hr=0x%08X count=%u p=%p orig=%p",
             (unsigned)hrB, n, (void*)p, (void*)orig);
        if (p && p != orig) CoTaskMemFree(p);   // 被调用方替换过
        CoTaskMemFree(orig);
    }

    LogW(L"[Probe] SUMMARY indCount=%zu", seenInd.size());
    if (tray) ProbeUiaCount(tray);
    else LogW(L"[Probe] UIA hr=0x80004005 count=-1");
    LogW(L"[Probe] ==== END ====");
}

static void UiPollProc() {
    // 不 SetEvent：主循环不等轮询结束（等下一拍应用即可）。共用 g_uiDoneEvent
    // 会让"轮询先完成"提前唤醒应用等待，反而打乱 apply 的同步。
    const unsigned mask = g_ipc ? g_ipc->reserved[0] : 0;
    if (mask & kMaskIndicator) PollIndicatorState();
    if (mask & kMaskHover) PollHoverState();
}

static void UiApplyProc() {
    ApplyColors();
    // 标签与颜色共用同一次 UI 线程调度：任务栏重建后系统会把 Visibility 写回去，
    // 靠这一拍压回来（上一版每 2 秒单独重写，现在挂在 apply 上，频率只多不少）。
    ApplyLabels();
    if (g_uiDoneEvent) SetEvent(g_uiDoneEvent);
}

/// 退订：退位副本必须调用，否则回调仍挂在 XAML 上。
/// 实测后果：新副本 AdviseVisualTreeChange 返回 E_UNEXPECTED 并放弃改色，
/// 表现是整片不着色，且重启宿主无用（DLL 常驻、DllMain 不再执行）。
static void UiUnadviseProc() {
    bool ok = false;
    if (g_tap) {
        if (g_vts3) ok = SUCCEEDED(g_vts3->UnadviseVisualTreeChange(g_tap));
        else if (g_vts2) ok = SUCCEEDED(g_vts2->UnadviseVisualTreeChange(g_tap));
    }
    InterlockedExchange(&g_advised, 0);
    LogW(L"[Tap] 退位副本已退订 ok=%d tid=%lu", (int)ok, GetCurrentThreadId());
    if (g_uiDoneEvent) SetEvent(g_uiDoneEvent);
}

static void UiRestoreProc() {
    RestoreAll();
    // 颜色还原时标签也要还原：宿主退出/心跳超时不能把"按钮没字"留在任务栏上。
    // 调用方已把 g_hideLabels 清 0，这里据意愿写回 Visible。
    ApplyLabels();
    if (g_uiDoneEvent) SetEvent(g_uiDoneEvent);
}

/// 只应用标签、不碰颜色。着色开关关着但「隐藏标签」开着时走这一条。
static void UiLabelsProc() {
    ApplyLabels();
    if (g_uiDoneEvent) SetEvent(g_uiDoneEvent);
}

/// UI 线程上要执行的动作。原来只有 apply/restore 两态，退位退订是第三态；
/// 用 bool 已经表达不清，改枚举。poll 只读状态、发现变化才让主循环应用。
/// probe 是冷开机取证的只读探针，默认不触发。labels 只写 Visibility。
enum UiOp { UiApply = 0, UiRestore = 1, UiUnadvise = 2, UiPoll = 3, UiProbe = 4, UiLabels = 5,
            UiPulseSettle = 6, UiAttnTrace = 7, UiAttnStart = 8 };

class DispatchedHandler final : public ABI::Windows::UI::Core::IDispatchedHandler {
public:
    explicit DispatchedHandler(UiOp op) : m_op(op) {}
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
        switch (m_op) {
        case UiRestore:  UiRestoreProc();  break;
        case UiUnadvise: UiUnadviseProc(); break;
        case UiPoll:     UiPollProc();     break;
        case UiProbe:    UiProbeProc();    break;
        case UiLabels:   UiLabelsProc();   break;
        case UiPulseSettle: UiPulseSettleProc(); break;
        case UiAttnTrace:
#if SHADEBAR_ATTN_TRACE
            UiAttnTraceProc();
#endif
            break;
        case UiAttnStart:
#if SHADEBAR_ATTN_TRACE
            UiAttnStartProc();
#endif
            break;
        case UiApply:
        default:         UiApplyProc();    break;
        }
        Release();
        return S_OK;
    }
private:
    LONG m_ref = 1;
    UiOp m_op;
};

static HRESULT PostToUi(UiOp op) {
    if (!g_diag) return E_FAIL;
    // 每投递前复位：手动重置事件不复位会导致下一次 Wait 立即返回，
    // 从而在 UI 线程真正执行前就继续往下走（v1.1 实测踩坑）。
    if (g_uiDoneEvent) ResetEvent(g_uiDoneEvent);
    IInspectable* dispInsp = nullptr;
    HRESULT hr = g_diag->GetDispatcher(&dispInsp);
    if (FAILED(hr) || !dispInsp) return hr;

    ABI::Windows::UI::Core::ICoreDispatcher* cd = nullptr;
    hr = dispInsp->QueryInterface(__uuidof(ABI::Windows::UI::Core::ICoreDispatcher), (void**)&cd);
    if (FAILED(hr) || !cd) { dispInsp->Release(); return hr; }

    DispatchedHandler* h = new (std::nothrow) DispatchedHandler(op);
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
// 绑定线程，失败过的线程再试（哪怕换连接名）也只会继续失败。
// 这一点来自 TranslucentTB 2026.2 的 ExplorerTAP 实现（每次尝试 std::thread + 新连接名）。
static DWORD WINAPI InitAttemptThread(LPVOID param) {
    InitAttemptCtx* c = static_cast<InitAttemptCtx*>(param);
    // 外部调用形态：必须显式指定 XAML 诊断 DLL。TTB 是从 explorer 内自己的 TAP 里调，
    // 才用 nullptr；实测本进程传 nullptr 会全部 E_NOTFOUND。
    c->hr = c->fn(c->name, c->pid, L"Windows.UI.Xaml.dll", c->tapDll, c->clsid, L"");
    return 0;
}

static bool InitTap() {
    // 注意：这里运行在 worker 线程，**不能**调 AdviseVisualTreeChange
    // （非 XAML UI 线程一律返回 E_UNEXPECTED）。订阅只在 SetSite（XAML 线程）里建立一次。
    HMODULE xaml = GetModuleHandleW(L"Windows.UI.Xaml.dll");
    if (!xaml) xaml = LoadLibraryW(L"Windows.UI.Xaml.dll");
    if (!xaml) { LogW(L"[Init] 无 Windows.UI.Xaml.dll"); return false; }

    PFN_InitXamlDiag init = (PFN_InitXamlDiag)GetProcAddress(xaml, "InitializeXamlDiagnosticsEx");
    if (!init) { LogW(L"[Init] 无 InitializeXamlDiagnosticsEx"); return false; }

    wchar_t self[MAX_PATH] = L"";
    GetModuleFileNameW(g_self, self, MAX_PATH);

    // 固定 CLSID，便于与其他工具区分
    static const GUID kGuid =
        {0x2c7d5b91, 0x6e14, 0x4f83, {0xa1, 0x3d, 0x7b, 0x52, 0x9c, 0x0e, 0x64, 0x8f}};
    CLSID clsid;
    memcpy(&clsid, &kGuid, sizeof(GUID));

    // 每次 InitTap 都从 1 号连接名重新扫到 60（与 TTB 的 Install 一致）：
    // XAML 未就绪时的失败必须在下一轮重新从 1 号试，否则会永远错过可用槽位。
    // 每次尝试都换新线程 + 500 ms 间隔。
    if (g_advisedEvent) ResetEvent(g_advisedEvent);
    const DWORD pid = GetCurrentProcessId();
    HRESULT lastHr = E_FAIL;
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
        WaitForSingleObject(th, INFINITE);   // ctx 在栈上，必须等线程真正结束
        CloseHandle(th);
        lastHr = ctx.hr;
        if (SUCCEEDED(lastHr)) {
            LogW(L"[Init] 席位 %s ok", ctx.name);
            connected = true;
            break;
        }
        if (slot == 1 || slot == 60) {
            LogW(L"[Init] 端点 %s hr=0x%08X", ctx.name, (unsigned)lastHr);
        }
        if (lastHr == E_ACCESSDENIED) { LogW(L"[Init] 席位被拒 (E_ACCESSDENIED)"); return false; }
        // ERROR_NOT_FOUND = XAML 诊断端点还不存在（explorer 刚重启、任务栏 XAML 没建好）。
        // 这时 60 个槽位**全都会**返回同一个错，扫完只是白等 30 秒（60 × Sleep(500)）。
        // 立刻交回外层：外层以 300 ms 的快轮询重试，端点一出现就能连上。
        if (lastHr == HRESULT_FROM_WIN32(ERROR_NOT_FOUND)) {
            static int notFoundLog = 0;
            if (++notFoundLog <= 3 || (notFoundLog % 20) == 0) {
                LogW(L"[Init] XAML 未就绪（ERROR_NOT_FOUND，第 %d 次），跳过其余槽位", notFoundLog);
            }
            return false;
        }
        Sleep(500);
    }
    if (!connected) { LogW(L"[Init] 60 次尝试均失败"); return false; }

    if (g_advisedEvent) WaitForSingleObject(g_advisedEvent, 5000);
    if (!g_advised) { LogW(L"[Init] 未订阅成功"); return false; }
    LogW(L"[Init] 就绪 diag=%p vts3=%p", (void*)g_diag, (void*)g_vts3);
    return true;
}

// ---------------------------------------------------------------- 重连夺回席位

/// 重连必须在新线程里做：XAML 诊断的初始化每线程只能成功一次，
/// 在已完成初始化的线程上再次 InitTap 不会产生新的 SetSite。
static DWORD WINAPI ReconnectThread(LPVOID) {
    LogW(L"[Reconnect] 新线程 tid=%lu 发起诊断连接", GetCurrentThreadId());
    const bool ok = InitTap();
    LogW(L"[Reconnect] 结束 ok=%d advised=%ld", (int)ok, (long)g_advised);
    InterlockedExchange(&g_reconnecting, 0);
    return 0;
}

static void TriggerReconnect() {
    if (InterlockedExchange(&g_reconnecting, 1)) {
        LogW(L"[Reconnect] 已有重连在进行，跳过本次");
        return;
    }
    HANDLE th = CreateThread(nullptr, 0, ReconnectThread, nullptr, 0, nullptr);
    if (th) {
        CloseHandle(th);
    } else {
        InterlockedExchange(&g_reconnecting, 0);
        LogW(L"[Reconnect] CreateThread 失败 err=%lu", GetLastError());
    }
}

// ---------------------------------------------------------------- 陈旧 shutdown 判定

// 纯函数：判定"陈旧 shutdown"——enabled!=0 且 shutdown!=0 时返回 true（应忽略）。
//
// 不变量（见 ShadeBarIpc.h）：任何写 shutdown=1 的一方必须先写 enabled=0。
// 因此 enabled=1 + shutdown=1 只可能是旧 recolor 线程的陈旧值/竞态残留，
// 不可能是宿主正常退出（正常退出必 enabled=0）。心跳不参与判定。
//
// 真值表由 tools/check_shutdown_logic.py --self-test 覆盖（6 组合）。
// 判定保持纯函数，便于 Python 侧按同一逻辑做发热验证，防止注释与实现漂移。
static bool IsStaleShutdown(int enabled, int shutdown) {
    return enabled != 0 && shutdown != 0;
}

// ---------------------------------------------------------------- 工作线程

static DWORD WINAPI Worker(LPVOID) {
    // 日志目录：**DLL 自己所在的目录**（宿主把它缓存到程序的数据目录下）。
    //
    // 原来硬编码 `%LOCALAPPDATA%\ShadeBar`：数据目录一旦迁到别处（便携模式把它放在
    // exe 旁边的 data\ 里），旧目录会被清理，日志跟着一起消失——排查时打开日志发现
    // "什么都没有"（2026-12-07 实测：连续几次重启后目录整个不见）。放在 DLL 旁边
    // 就不会有这个问题，也天然与用户实际用的那份载荷对得上。
    {
        wchar_t self[MAX_PATH] = L"";
        HMODULE hm = nullptr;
        if (GetModuleHandleExW(GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS |
                               GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
                               (LPCWSTR)(void*)&LogW, &hm) && hm &&
            GetModuleFileNameW(hm, self, MAX_PATH) > 0) {
            wchar_t* slash = wcsrchr(self, L'\\');
            if (slash) {
                *slash = 0;
                wcscpy_s(g_localDir, self);
                swprintf_s(g_logPath, L"%s\\payload.log", self);
            }
        }
    }
    if (!g_logPath[0]) {
        // 兜底：取不到自身路径时退回老位置。
        wchar_t dir[MAX_PATH] = L"";
        DWORD n = GetEnvironmentVariableW(L"LOCALAPPDATA", dir, MAX_PATH);
        if (n > 0 && n < MAX_PATH) {
            wcscat_s(dir, L"\\ShadeBar");
            CreateDirectoryW(dir, nullptr);
            swprintf_s(g_logPath, L"%s\\payload.log", dir);
            wcscpy_s(g_localDir, dir);
        }
    }

    LogW(L"==== ShadeBar 载荷启动 build=" L"" SHADEBAR_PAYLOAD_BUILD L" pid=%lu ====", GetCurrentProcessId());

    // 只读树转储开关（一次性）：存在时记录本次全量快照，读到即删。
    if (g_localDir[0]) {
        wchar_t flag[MAX_PATH];
        swprintf_s(flag, L"%s\\dump-tree.flag", g_localDir);
        if (GetFileAttributesW(flag) != INVALID_FILE_ATTRIBUTES) {
            DeleteFileW(flag);
            OpenDumpFile();
            InterlockedExchange(&g_dumpAll, 1);
            LogW(L"[Dump] 全量 Add 转储已启用（只读，上限 8000 条）");
        }
    }
#if SHADEBAR_DIAG_BUILD
    // 取证构建：无条件转储一次全量元素树（类型/名字/父句柄），供核对元素映射。
    if (g_localDir[0]) {
        OpenDumpFile();
        InterlockedExchange(&g_dumpAll, 1);
        LogW(L"[Dump] 取证构建：强制全量 Add 转储（只读）");
    }
#endif

    // 打开共享内存
    HANDLE map = OpenFileMappingW(FILE_MAP_READ | FILE_MAP_WRITE, FALSE, SHADEBAR_IPC_NAME);
    if (!map) {
        LogW(L"[Init] 打不开共享内存，退出");
        return 0;
    }
    g_ipc = (ShadeBarIpc*)MapViewOfFile(map, FILE_MAP_READ | FILE_MAP_WRITE, 0, 0, sizeof(ShadeBarIpc));
    if (!g_ipc) { LogW(L"[Init] MapViewOfFile 失败"); CloseHandle(map); return 0; }
    LogW(L"[Init] IPC 就绪 magic=0x%08X ver=%u", g_ipc->magic, g_ipc->version);

    // 扩展映射：打开失败不影响主功能，四态背景与边框会退回旧悬停路径。
    HANDLE extMap = OpenFileMappingW(FILE_MAP_READ | FILE_MAP_WRITE, FALSE, SHADEBAR_IPC_EXT_NAME);
    if (extMap) {
        g_ipcExt = (ShadeBarIpcExt*)MapViewOfFile(extMap, FILE_MAP_READ | FILE_MAP_WRITE, 0, 0, sizeof(ShadeBarIpcExt));
        if (g_ipcExt) LogW(L"[Init] 扩展 IPC 就绪 magic=0x%08X ver=%u", g_ipcExt->magic, g_ipcExt->version);
        else LogW(L"[Init] 扩展 IPC 映射失败 (err=%lu)", GetLastError());
    } else {
        LogW(L"[Init] 旧宿主：无扩展映射，仅悬停背景可用");
    }
    // 抢代际：后注入者接管
    g_generation = (unsigned)InterlockedIncrement((volatile LONG*)&g_ipc->reserved[1]);
    LogW(L"[Init] 代际=%u（更早的副本会自行退位）", g_generation);

    bool ready = false;
    int initAttempts = 0;
    bool wasEnabled = false;
    LONG lastBeat = -1;
    int staleLoops = 0;

    for (;;) {
        // 活跃标记：即使宿主不在、enabled=0，也持续递增。
        // 宿主注入前用它判断"这个 explorer 里是否已有活着的载荷"——
        // 已有载荷时绝不能再注入：同一 explorer 第二次订阅会撞上失效连接，
        // 表现为"一部分正常态指示条永远不亮"，只能重启 explorer 恢复。
        InterlockedIncrement((volatile LONG*)&g_ipc->reserved[6]);
        // 被更新的副本取代：不还原（还原会抹掉新副本刚写的颜色），但**必须先退订**。
        // 退订是 v1.3.1 的关键修复：旧副本不退订时，新副本的 Advise 会拿到
        // E_UNEXPECTED 并"放弃改色"，屏幕上什么都不变；而宿主重启不会重载 DLL，
        // 于是这个状态再也恢复不了 —— 正是"改色失败、重启软件也没用"的成因。
        if (g_ipc->reserved[1] != g_generation) {
            LogW(L"[Loop] 代际 %u 已被 %u 取代，退位", g_generation, g_ipc->reserved[1]);
            if (g_advised) {
                if (SUCCEEDED(PostToUi(UiUnadvise)) && g_uiDoneEvent) {
                    WaitForSingleObject(g_uiDoneEvent, 3000);
                }
            }
            return 0;
        }
        if (g_ipc->shutdown) {
            // v1.5.5 关键修复：忽略"陈旧 shutdown"。
            // 正常退出时宿主会同时置 enabled=0 + shutdown=1；而实测踩坑是
            // 旧 recolor 线程退出写 shutdown=1，但新宿主已接管、enabled=1 且
            // 心跳持续在涨 —— 此时若照单全收，载荷永久待命，新增元素全不染色
            // （冷开机后新开程序指示条灰色、重启 explorer 才恢复，2026-11-27 现场）。
            // 判据只看 enabled：宿主 shutdown() 必然先把 enabled 置 0 再置 shutdown=1，
            // 所以 enabled=1 + shutdown=1 只能是陈旧值 / 竞态残留，不可能是正常退出。
            // 心跳仅用于下面日志读数，不参与判定（不依赖 staleLoops：待命分支不更新，会误判）。
            // 判定抽成纯函数 IsStaleShutdown，真值表由 tools/check_shutdown_logic.py 覆盖。
            const LONG nowBeat = g_ipc->heartbeat;
            if (IsStaleShutdown((int)g_ipc->enabled, (int)g_ipc->shutdown)) {
                // 陈旧 shutdown：不仅忽略，还要主动清掉，避免每拍都进来判一次。
                InterlockedExchange((volatile LONG*)&g_ipc->shutdown, 0);
                LogW(L"[Loop] 忽略陈旧 shutdown（enabled=1 heartbeat=%ld），继续着色", nowBeat);
                // 落到下面的正常处理流程（不 continue）。
            } else {
                // 宿主正常退出：还原颜色后**继续待命**，绝不退出循环。
                // 曾经这里直接 break，导致线程结束后 DLL 仍驻留 explorer：
                // 后续注入命中已加载模块、DllMain 不再执行 → 载荷永久失效，
                // 表现为"重启随影后颜色再也不变"（v1.1 实测踩坑）。
                // 也不能 Unadvise：那会丢掉订阅，恢复时拿不到树。
                LogW(L"[Loop] 宿主退出，还原后转入待命");
                // 标签先于颜色还原：宿主退出后任务栏不能停在"按钮没有字"的状态。
                // 只读 g_hideLabels（原子量），不碰 UI 线程独占的 g_hiddenLabels。
                if (g_hideLabels) {
                    InterlockedExchange(&g_hideLabels, 0);
                    if (ready && SUCCEEDED(PostToUi(UiLabels)) && g_uiDoneEvent) {
                        WaitForSingleObject(g_uiDoneEvent, 3000);
                    }
                }
                if (ready && g_touched) {
                    if (SUCCEEDED(PostToUi(UiRestore)) && g_uiDoneEvent) {
                        WaitForSingleObject(g_uiDoneEvent, 3000);
                    }
                    InterlockedExchange(&g_touched, 0);
                    g_restore = RestoreColors{};
                }
                g_activeMask = 0;
                g_ipc->status = SHADEBAR_STATUS_IDLE;
                Sleep(200);
                continue;
            }
        }

        if (!ready) {
            // 曾经这里重试 60 次就 break：线程退出，但 DLL 仍驻留 explorer，
            // 后续注入命中已加载模块、DllMain 不再执行 → 永久失效，只能重启 explorer。
            // 现在改为无限重试（后段退避），让"旧副本释放 / 任务栏重建"之后能自愈。
            ++initAttempts;
            if (initAttempts == 150) {
                // 与下面的退避档位一致：150 次之后才退到 10 s。前 100 次是 300 ms 快轮询。
                LogW(L"[Loop] 初始化连续失败 150 次（约 2 分钟），转为每 10 s 重试（不再永久放弃）");
            }
            ready = InitTap();
            if (ready) {
                g_ipc->status = SHADEBAR_STATUS_READY;
                initAttempts = 0;
            } else {
                g_ipc->status = SHADEBAR_STATUS_FAILED;
                // explorer 重启后任务栏 XAML 要几十秒才就绪（实测 30~33 秒）。前 100 次
                // 用 300 ms 快轮询，覆盖约 31 秒——`InitTap` 遇到 ERROR_NOT_FOUND 会立刻
                // 返回，每次尝试只有几十毫秒，代价很小；端点一出现就能在 0.3 s 内连上。
                // 之后退到 2 s，连续失败 150 次（约 2 分钟）再退到 10 s。
                const DWORD gap =
                    initAttempts >= 150 ? 10000 : (initAttempts <= 100 ? 300 : 2000);
                Sleep(gap);
            }
            continue;
        }

        // 手动哨兵：创建 %LOCALAPPDATA%\ShadeBar\reconnect.req 即触发一次"新连接夺回席位"。
        // 冷开机时后启动的工具会让随影丢掉增量 Add 事件，重连可把事件流抢回来。
        // 默认不自动触发（本组只提供手动开关），每秒轮询一次。
        {
            static ULONGLONG lastReconnectPoll = 0;
            const ULONGLONG rcNow = GetTickCount64();
            if (g_localDir[0] && rcNow - lastReconnectPoll >= 1000) {
                lastReconnectPoll = rcNow;
                wchar_t req[MAX_PATH];
                swprintf_s(req, L"%s\\reconnect.req", g_localDir);
                if (GetFileAttributesW(req) != INVALID_FILE_ATTRIBUTES) {
                    DeleteFileW(req);
                    LogW(L"[Reconnect] 收到哨兵 reconnect.req，发起新连接");
                    TriggerReconnect();
                }
            }
        }

        // 隐藏标签的意愿走 IPC（reserved[3]），不再有哨兵文件与 60 秒自动还原：
        // 它现在是栏匠的一个正式开关，生命周期由宿主决定。

        // 自动夺回：以下信号都会安排一次重连（取最早时间，自动串行）：
        //   1) 首连后 10 s 兜底一次；
        //   2) TranslucentTB **每次**进程启动（可重复：用户可能开机很久后才打开 TTB）；
        //   3) ExplorerTAP.dll 在本次连接之后才注入 explorer（+2 s）。
        // 2)/3) 不能做一次性锁死——否则像"先开随影、几分钟后再开 TTB"会把事件流
        // 永远让给 TTB（实测踩坑）。手动哨兵 reconnect.req 仍保留为兜底。
        {
            static bool firstScheduled = false;
            static bool tapSeen = false;
            static bool ttbSeen = false;
            static ULONGLONG autoAt = 0;
            static ULONGLONG lastAuto = 0;
            const ULONGLONG now = GetTickCount64();
            auto schedule = [&](ULONGLONG when, const wchar_t* why) {
                if (!autoAt || when < autoAt) autoAt = when;
                LogW(L"[Reconnect] 已安排自动重连：%s", why);
            };

            if (!firstScheduled) {
                firstScheduled = true;
                schedule(now + 10000, L"首连后 10 s 兜底");
            }
            const bool ttbRunning = ProcessRunning(L"TranslucentTB.exe");
            if (ttbRunning && !ttbSeen) {
                ttbSeen = true;
                schedule(now + 8000, L"TranslucentTB 启动");
            } else if (!ttbRunning) {
                ttbSeen = false;   // 允许下次启动重新触发
            }
            if (!tapSeen && GetModuleHandleW(L"ExplorerTAP.dll")) {
                tapSeen = true;
                schedule(now + 2000, L"ExplorerTAP 模块加载");
            }
            // 两次自动重连至少间隔 10 s，避免进程/模块两个信号叠加时连开两条连接。
            if (autoAt && now >= autoAt) {
                if (lastAuto && now - lastAuto < 10000) {
                    autoAt = now + 2000;
                } else {
                    autoAt = 0;
                    lastAuto = now;
                    LogW(L"[Reconnect] 自动触发");
                    TriggerReconnect();
                }
            }
        }

        const LONG seq = g_ipc->seq;
        const bool enabled = g_ipc->enabled != 0;

        // 隐藏标签的意愿：与 enabled 无关，着色关着也能用。变化时立刻回 UI 线程应用。
        //
        // `lastLabelsRequest` 只在**确实订阅上树之后**才记录。刚注入时可能还没
        // Advise 成功，此时 ApplyLabels 里的 `!g_advised` 会直接返回；若这时就把
        // 请求记成"已处理"，之后就再也不会重试——表现是"只开隐藏标签时永远不生效"。
        static LONG lastLabelsRequest = -1;
        const LONG hideWanted = (LONG)g_ipc->reserved[3];
        if (hideWanted != lastLabelsRequest || hideWanted != g_hideLabels) {
            InterlockedExchange(&g_hideLabels, hideWanted);
            if (SUCCEEDED(PostToUi(UiLabels)) && g_uiDoneEvent) {
                WaitForSingleObject(g_uiDoneEvent, 3000);
            }
            if (g_advised) {
                if (hideWanted != lastLabelsRequest) {
                    LogW(L"[Glom] 隐藏标签意愿 → %d", (int)hideWanted);
                }
                lastLabelsRequest = hideWanted;
            }
        }

        // HitTest 只读探针：宿主在 reserved[2] 写非 0 触发一次，读取即清零，
        // 防止宿主漏清时每拍重复探测。默认恒 0，正常着色路径完全不受影响。
        const LONG probeReq = InterlockedExchange((volatile LONG*)&g_ipc->reserved[2], 0);
        if (probeReq) {
            LogW(L"[Probe] TRIGGER posted hr=0x%08X", (unsigned)PostToUi(UiProbe));
        }

        if (enabled) {
            // 状态事件（悬停/选中切换）可能很密，全量应用会打满 UI 线程。
            // 决策序号变化 → 立刻应用；仅"置脏" → 限制 250 ms 一次。
            static ULONGLONG lastApplyTick = 0;
            static ULONGLONG lastPollTick = 0;
            const ULONGLONG nowTick = GetTickCount64();

            // 指示条选中态 / 悬停背景都没有可用的视觉状态回调，只能轮询。
            // 用户有输入时 250 ms 一拍；空闲时 1 s（没有输入就不会悬停/切窗口）。
            // 不等它完成：它只置脏/置急，下一拍主循环自会应用。
            if (g_ipc->reserved[0] & (kMaskIndicator | kMaskHover)) {
#if SHADEBAR_ATTN_TRACE
                // 实测期间把轮询压到 250 ms：空闲时 1 s 一拍会错过闪烁的开头。
                const bool traceWanted = g_traceUsed < kTraceMaxUses;
#else
                const bool traceWanted = false;
#endif
                const ULONGLONG pollGap =
                    (UserActiveRecently() || traceWanted) ? 250ULL : 1000ULL;
                if (nowTick - lastPollTick >= pollGap) {
                    PostToUi(UiPoll);
                    lastPollTick = nowTick;
                }
            }

            // 通知闪烁收尾：只有"确实在闪"时才投递，每 250 ms 查一次。
            static ULONGLONG lastPulseSettle = 0;
            if (InterlockedCompareExchange(&g_pulseN, 0, 0) > 0 &&
                nowTick - lastPulseSettle >= 250) {
                PostToUi(UiPulseSettle);
                lastPulseSettle = nowTick;
            }

            const bool urgent = InterlockedExchange(&g_urgent, 0) != 0;
            bool appliedNow = false;
            if (seq != g_applied || urgent || (g_dirty && nowTick - lastApplyTick >= 250)) {
                if (SUCCEEDED(PostToUi(UiApply)) && g_uiDoneEvent) {
                    WaitForSingleObject(g_uiDoneEvent, 3000);
                }
                lastApplyTick = GetTickCount64();
                appliedNow = true;
            }
            wasEnabled = true;
        } else if (wasEnabled || g_applied != 0) {
            if (SUCCEEDED(PostToUi(UiRestore)) && g_uiDoneEvent) {
                WaitForSingleObject(g_uiDoneEvent, 3000);
            }
            wasEnabled = false;
        }

        g_ipc->tapSeq = g_applied;

        // 心跳看门狗：宿主异常退出（被强杀 / 崩溃）时，颜色不能永远留在任务栏上。
        // 连续 5 秒读不到心跳变化即视为宿主已死，还原并退出。
        const LONG beat = g_ipc->heartbeat;
        if (beat != lastBeat) {
            lastBeat = beat;
            staleLoops = 0;
        } else if (++staleLoops > 60) {
            // 宿主消失（被强杀 / 崩溃）：还原颜色，但**不退出**。
            // 载荷一旦退出、DLL 却仍留在 explorer 中，后续注入会命中已加载模块，
            // DllMain 不再执行 —— 等于永久失效（v1.1 实测踩坑）。
            // 因此这里转为"常驻待命"：还原 → 清零缓存 → 继续等心跳恢复。
            LogW(L"[Loop] 宿主心跳超时（%d 轮），还原并转入待命", staleLoops);
            // 宿主被强杀时同样要把标签写回显示，否则"按钮没有字"会留在任务栏上。
            if (g_hideLabels) {
                InterlockedExchange(&g_hideLabels, 0);
                if (ready && SUCCEEDED(PostToUi(UiLabels)) && g_uiDoneEvent) {
                    WaitForSingleObject(g_uiDoneEvent, 3000);
                }
            }
            if (ready && g_touched) {
                if (SUCCEEDED(PostToUi(UiRestore)) && g_uiDoneEvent) {
                    WaitForSingleObject(g_uiDoneEvent, 3000);
                }
                InterlockedExchange(&g_touched, 0);
                g_restore = RestoreColors{};
                wasEnabled = false;
                // 关键：把 seq 标记为"已处理"。
                // RestoreAll 内部会把 g_applied 归零，而共享内存里的 seq 仍是最后一条，
                // 下一轮主循环看到 seq != g_applied 就会立刻重新上色 ——
                // 实测表现就是"还原 ok=1、读回也是原色，但屏幕又被刷回灰色"。
                InterlockedExchange(&g_applied, (LONG)g_ipc->seq);
            }
            lastBeat = g_ipc->heartbeat;
            staleLoops = 0;
        }

        // 空闲时不空转：通知闪烁 40 ms 一拍，其余 120 ms。
        // 悬停已改为事件里瞬时落色，不再需要为补间叫醒主循环。
#if SHADEBAR_ATTN_TRACE
        // 自主取证：每 8 秒自己去触发一次任务栏闪烁并采 6 秒，共 3 次，全程不用人操作。
        const bool tracing = InterlockedCompareExchange(&g_traceLeft, 0, 0) > 0;
        if (tracing) {
            static ULONGLONG lastTraceTick = 0;
            const ULONGLONG tickNow = GetTickCount64();
            if (tickNow - lastTraceTick >= 40) {
                PostToUi(UiAttnTrace);
                lastTraceTick = tickNow;
            }
        } else {
            const ULONGLONG traceNow = GetTickCount64();
            if (TraceWantsStart(traceNow)) {
                TraceMarkStarted(traceNow);
                PostToUi(UiAttnStart);
            }
        }
        Sleep(tracing ? 40 : 120);
#else
        Sleep(120);
#endif
    }

    LogW(L"==== ShadeBar 载荷退出 ====");
    return 0;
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
