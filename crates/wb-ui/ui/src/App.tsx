import { useCallback, useEffect, useRef, useState, type ReactElement } from "react";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";

import logo from "./assets/logo.png";
import {
  applyUpdate,
  checkUpdate,
  fetchModel,
  fetchUpdateInfo,
  noteView,
  requestClose,
  sendCommand,
  takeInitialView,
} from "./api";
import { parseInitialView } from "./view";
import { AboutView } from "./AboutView";
import { SectionView } from "./SectionView";
import { BackIcon, CloseIcon, GearIcon, MaximizeIcon, MinimizeIcon, RestoreIcon, SECTION_ICON, SearchIcon } from "./icons";
import type {
  Model,
  ProductInfo,
  Row,
  Section,
  SectionId,
  ToggleId,
  UiCommand,
  UpdateInfo,
} from "./types";
import "./styles.css";

/** 任何异常都变成一句能读的中文——界面上不出现 `[object Object]`。 */
function describeError(e: unknown): string {
  if (typeof e === "string") {
    return e;
  }
  if (e instanceof Error) {
    return e.message;
  }
  return String(e);
}

/** 同一个窗口里的两个页面。 */
type Page = "main" | "settings";

/** 每个页面显示哪些节。顺序由后端的 `SectionId::ALL` 决定。 */
const PAGE_SECTIONS: Record<Page, SectionId[]> = {
  main: ["taskbar", "color"],
  settings: ["app", "appearance", "about"],
};

/** 关窗行为下拉的稳定 ID（与 Rust 侧 `CLOSE_ACTION_KEY` 一致）。 */
const CLOSE_ACTION_ID = "app.close-action";

/** 一节里所有能被搜索到的文字。 */
function rowText(row: Row): string {
  switch (row.kind) {
    case "toggle":
      return `${row.label} ${row.hint ?? ""}`;
    case "field":
      return `${row.label} ${row.hint ?? ""}`;
    case "colors":
      return row.label;
    default:
      return "";
  }
}

function sectionText(section: Section): string {
  return [
    section.title,
    section.subtitle,
    ...section.groups.flatMap((group) => [group.title, ...group.rows.map(rowText)]),
  ]
    .join(" ")
    .toLowerCase();
}

interface Confirm {
  title: string;
  message: string;
  confirmText: string;
  run: () => void;
}

/**
 * 自绘标题栏。原生标题栏已由 `decorations(false)` 去掉，这一行才是窗口外壳：
 * 左侧产品名 + 版本（功能页与设置页都显示），右侧最小化/最大化/关闭。
 *
 * 拖动交给 `data-tauri-drag-region`，双击最大化也用 Tauri 的内置行为——
 * 自己再监听 double click 会和内置行为叠加成"切换两次、看着没反应"。
 */
function TitleBar({
  product,
  maximized,
  update,
  updateBusy,
  onApplyUpdate,
}: {
  product: ProductInfo | null;
  maximized: boolean;
  update: UpdateInfo | null;
  updateBusy: boolean;
  onApplyUpdate: () => void;
}): ReactElement {
  // 发现新版本时在版本号右侧挂一枚提示与「更新」按钮。放在拖动区之外，
  // 否则点击会被当成拖动窗口。
  const hasUpdate = update !== null && update.state === "available" && update.latest !== null;
  return (
    <header className="titlebar">
      <div className="titlebar-brand" data-tauri-drag-region>
        {product !== null && (
          <>
            <img className="titlebar-logo" src={logo} alt="" width={18} height={18} />
            <span className="titlebar-name">{product.name}</span>
            <span className="titlebar-version">v{product.version}</span>
          </>
        )}
      </div>
      {hasUpdate && (
        <div className="titlebar-update">
          <span className="update-pill">新版本 v{update.latest}</span>
          <button
            type="button"
            className="update-btn"
            onClick={onApplyUpdate}
            disabled={updateBusy}
          >
            {updateBusy ? "更新中…" : "更新"}
          </button>
        </div>
      )}
      <div className="titlebar-drag" data-tauri-drag-region />
      <div className="win-controls">
        <button
          type="button"
          className="win-btn"
          aria-label="最小化"
          title="最小化"
          onClick={() => void getCurrentWindow().minimize()}
        >
          <MinimizeIcon />
        </button>
        <button
          type="button"
          className="win-btn"
          aria-label={maximized ? "还原" : "最大化"}
          title={maximized ? "还原" : "最大化"}
          onClick={() => void getCurrentWindow().toggleMaximize()}
        >
          {maximized ? <RestoreIcon /> : <MaximizeIcon />}
        </button>
        <button
          type="button"
          className="win-btn win-btn-close"
          aria-label="关闭"
          title="关闭"
          onClick={() => void requestClose()}
        >
          <CloseIcon />
        </button>
      </div>
    </header>
  );
}

export default function App(): ReactElement {
  const [model, setModel] = useState<Model | null>(null);
  const [page, setPage] = useState<Page>("main");
  /** `null` = 还没点过导航，跟随当前页第一节。 */
  const [active, setActive] = useState<SectionId | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState<ToggleId | null>(null);
  const [query, setQuery] = useState("");
  const [confirm, setConfirm] = useState<Confirm | null>(null);
  /** 命令在路上时不要被焦点刷新覆盖，否则开关会闪回旧值。 */
  const busyRef = useRef(false);
  /** 搜索框：Ctrl+F 直接把焦点放进来。 */
  const searchRef = useRef<HTMLInputElement>(null);
  /** 系统当前是不是深色。`follow` 时用它解析出实际明暗。 */
  const [systemDark, setSystemDark] = useState(
    () => window.matchMedia("(prefers-color-scheme: dark)").matches,
  );
  /** 窗口是否最大化：决定标题栏右上角显示"最大化"还是"还原"。 */
  const [maximized, setMaximized] = useState(false);
  /** 初始视图取回来了没有：回来之前不上报，免得把记住的界面冲成默认值。 */
  const [viewReady, setViewReady] = useState(false);

  /** 自动更新状态：标题栏徽标与「关于」页共用这一份，不再各自联网读。 */
  const [updateInfo, setUpdateInfo] = useState<UpdateInfo | null>(null);
  const [updateBusy, setUpdateBusy] = useState(false);
  /** 启动后台检查还没回来时的短轮询次数，避免无限轮询。 */
  const updateTries = useRef(0);

  const loadUpdate = useCallback(async (): Promise<void> => {
    try {
      setUpdateInfo(await fetchUpdateInfo());
    } catch {
      // 读不到更新状态不该影响主界面其它信息。
    }
  }, []);

  const refresh = useCallback(async () => {
    if (busyRef.current) {
      return;
    }
    try {
      setModel(await fetchModel());
    } catch (e) {
      setError(describeError(e));
    }
  }, []);

  // 首屏读一次，并把"这次打开落到哪一页、哪一节"取走（取走即清空）。
  useEffect(() => {
    void refresh();
    void takeInitialView()
      .then((raw) => {
        const initial = parseInitialView(raw);
        if (initial !== null) {
          setPage(initial.page);
          if (initial.section !== null) {
            setActive(initial.section as SectionId);
          }
        }
      })
      .catch(() => {
        // 取不到就停在功能页；这不该影响任何设置。
      })
      .finally(() => {
        // 取完（无论成功失败）才允许上报，避免默认值把记住的界面冲掉。
        setViewReady(true);
      });
  }, [refresh]);

  // 页面与所在节上报给后端：窗口关闭即销毁，重开靠它回到原处。
  useEffect(() => {
    if (!viewReady) {
      return;
    }
    void noteView(page, active).catch(() => {
      // 上报失败只影响"重开回到原处"，不该弹错。
    });
  }, [viewReady, page, active]);

  // 托盘菜单改了开关时，后端推一份新的过来。
  useEffect(() => {
    let alive = true;
    let unlisten: (() => void) | undefined;
    void listen<Model>("model-changed", (event) => {
      if (alive && !busyRef.current) {
        setModel(event.payload);
      }
    }).then((fn) => {
      if (alive) {
        unlisten = fn;
      } else {
        fn();
      }
    });
    return () => {
      alive = false;
      unlisten?.();
    };
  }, []);

  // 托盘菜单要求切页（窗口已经开着时走这条路）。
  useEffect(() => {
    let alive = true;
    let unlisten: (() => void) | undefined;
    void listen<string>("navigate", (event) => {
      if (alive && (event.payload === "main" || event.payload === "settings")) {
        switchPage(event.payload);
      }
    }).then((fn) => {
      if (alive) {
        unlisten = fn;
      } else {
        fn();
      }
    });
    return () => {
      alive = false;
      unlisten?.();
    };
    // switchPage 只用到稳定的 setState，不需要进依赖。
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  // 窗口每次被叫到前面都重读一次：托盘改过、或另一个页面改过，都会在这里对齐。
  useEffect(() => {
    const onFocus = (): void => {
      void refresh();
    };
    window.addEventListener("focus", onFocus);
    return () => window.removeEventListener("focus", onFocus);
  }, [refresh]);

  // 更新状态：打开窗口、重新获得焦点都读一次。
  useEffect(() => {
    void loadUpdate();
    const onFocus = (): void => void loadUpdate();
    window.addEventListener("focus", onFocus);
    return () => window.removeEventListener("focus", onFocus);
  }, [loadUpdate]);

  // 启动时的后台检查可能比窗口晚回来：还在检查/未开始时短轮询几次。
  // 有结果后立刻停，不常驻轮询；上限 20 次约 40 秒。
  useEffect(() => {
    if (updateInfo === null) {
      return;
    }
    if (updateInfo.state !== "idle" && updateInfo.state !== "checking") {
      updateTries.current = 0;
      return;
    }
    if (updateTries.current >= 20) {
      return;
    }
    const timer = window.setTimeout(() => {
      updateTries.current += 1;
      void loadUpdate();
    }, 2000);
    return () => window.clearTimeout(timer);
  }, [updateInfo, loadUpdate]);

  // 跟随系统：系统切深浅时窗口立刻跟着变，不需要重读后端。
  useEffect(() => {
    const query = window.matchMedia("(prefers-color-scheme: dark)");
    const onChange = (event: MediaQueryListEvent): void => setSystemDark(event.matches);
    query.addEventListener("change", onChange);
    return () => query.removeEventListener("change", onChange);
  }, []);

  // 最大化状态：从标题栏双击、或按钮切换后，图标要跟着变。
  useEffect(() => {
    const win = getCurrentWindow();
    let alive = true;
    const sync = (): void => {
      void win
        .isMaximized()
        .then((value) => {
          if (alive) {
            setMaximized(value);
          }
        })
        .catch(() => {
          // 读不到就维持当前图标，不影响任何操作。
        });
    };
    sync();
    let unlisten: (() => void) | undefined;
    void win.onResized(sync).then((fn) => {
      if (alive) {
        unlisten = fn;
      } else {
        fn();
      }
    });
    return () => {
      alive = false;
      unlisten?.();
    };
  }, []);

  // 原生标题栏跟着页面一起换色：跟随系统时交给 Tauri（null），锁定档直接给值。
  const themePreference = model?.theme ?? "follow";
  const customTheme = themePreference === "custom";
  // 跟随系统时用媒体查询的结果；自定义固定浅色底（用户要求，不跟系统明暗）。
  const effectiveTheme = customTheme
    ? "light"
    : themePreference === "follow"
      ? systemDark
        ? "dark"
        : "light"
      : themePreference;
  // 只有自定义主题用用户挑的强调色，其余三档一律系统风格。
  const effectiveAccent = customTheme ? (model?.accent ?? "orange") : "system";
  useEffect(() => {
    const native = themePreference === "follow" ? null : themePreference === "dark" ? "dark" : "light";
    void getCurrentWindow()
      .setTheme(native)
      .catch(() => {
        // 标题栏换色失败不影响页面配色，不打断用户操作。
      });
  }, [themePreference]);

  // 键盘：Esc 关弹窗/按关窗设置关窗口；设置页 Ctrl+F 聚焦搜索。
  useEffect(() => {
    function onKeyDown(event: KeyboardEvent): void {
      if (event.key === "Escape") {
        if (confirm !== null) {
          setConfirm(null);
          event.preventDefault();
        } else {
          void requestClose().catch(() => {
            // 关窗失败保持原样；用户还可以点右上角 ×。
          });
        }
        return;
      }
      if (
        page === "settings" &&
        (event.ctrlKey || event.metaKey) &&
        event.key.toLowerCase() === "f"
      ) {
        event.preventDefault();
        searchRef.current?.focus();
        searchRef.current?.select();
      }
    }
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [confirm, page]);

  /** 切页时清掉上一页的搜索与选中项，避免"设置页的搜索词带到功能页"。 */
  function switchPage(next: Page): void {
    setPage(next);
    setActive(null);
    setQuery("");
  }

  /** 所有命令走同一条路：发出去、拿回新模型、把错误显示出来。 */
  async function runCommand(command: UiCommand, busyId: ToggleId | null): Promise<void> {
    busyRef.current = true;
    setBusy(busyId);
    try {
      setModel(await sendCommand(command));
      setError(null);
    } catch (e) {
      setError(describeError(e));
    } finally {
      busyRef.current = false;
      setBusy(null);
    }
  }

  async function onToggle(id: ToggleId, on: boolean): Promise<void> {
    await runCommand({ kind: "setToggle", id, on }, id);
  }

  /**
   * 从下拉/按钮发来的命令。只有两处需要二次确认：
   *
   * 1. 把「关闭窗口时」改成「退出程序」——之后点 × 会直接退程序；
   * 2. 恢复某一节的默认值——会覆盖用户这一节的设置。
   */
  function onCommand(command: UiCommand): void {
    if (
      command.kind === "setChoice" &&
      command.id === CLOSE_ACTION_ID &&
      command.choice === "quit"
    ) {
      setConfirm({
        title: "关闭窗口时退出程序？",
        message: "设置后点窗口右上角的 × 会直接退出程序，托盘图标也会消失。",
        confirmText: "仍然退出",
        run: () => void runCommand(command, null),
      });
      return;
    }
    void runCommand(command, null);
  }

  function requestReset(section: Section): void {
    setConfirm({
      title: `恢复「${section.title}」默认设置？`,
      message: "只重置这一节，其它设置不受影响；恢复后立即生效。",
      confirmText: "恢复默认",
      run: () => void runCommand({ kind: "resetSection", section: section.id }, null),
    });
  }

  /** 点「更新」：安装版下载并静默安装，便携版打开发布页。 */
  async function onApplyUpdate(): Promise<void> {
    setUpdateBusy(true);
    try {
      await applyUpdate();
      setError(null);
      // 便携版只是打开浏览器，进程还在：重新读一次，让按钮状态准确。
      await loadUpdate();
    } catch (e) {
      setError(describeError(e));
    } finally {
      setUpdateBusy(false);
    }
  }

  /** 手动检查一次更新（关于页的「检查更新」）。 */
  async function onCheckUpdate(): Promise<void> {
    setUpdateBusy(true);
    try {
      setUpdateInfo(await checkUpdate());
      setError(null);
    } catch (e) {
      setError(describeError(e));
    } finally {
      setUpdateBusy(false);
    }
  }

  if (model === null) {
    return (
      <div className="app" data-accent="system" data-theme={effectiveTheme}>
        <TitleBar
          product={null}
          maximized={maximized}
          update={updateInfo}
          updateBusy={updateBusy}
          onApplyUpdate={() => void onApplyUpdate()}
        />
        <div className="loading">
          {error === null ? "正在读取设置…" : `读取失败：${error}`}
        </div>
      </div>
    );
  }

  const pageSections = model.sections.filter((section) =>
    PAGE_SECTIONS[page].includes(section.id),
  );
  const q = query.trim().toLowerCase();
  const sections =
    page === "settings" && q
      ? pageSections.filter((section) => sectionText(section).includes(q))
      : pageSections;
  // 选中的节可能因为切页或搜索而不存在了，兜底回当前页第一节。
  const section = sections.find((s) => s.id === active) ?? sections[0];
  // 主页面与设置页的每个功能节都能恢复本节默认值；「关于」没有可恢复项。
  const canReset = section !== undefined && section.id !== "about";

  return (
    <div className="app" data-accent={effectiveAccent} data-theme={effectiveTheme}>
      <TitleBar
        product={model.product}
        maximized={maximized}
        update={updateInfo}
        updateBusy={updateBusy}
        onApplyUpdate={() => void onApplyUpdate()}
      />

      <div className="shell">
        <nav className="rail" aria-label={page === "main" ? "功能分区" : "设置分区"}>
          {page === "main" && (
            <div className="brand">
              <img src={logo} alt="" width={26} height={26} />
              <div className="brand-text">
                <div className="brand-name">{model.product.name}</div>
                <div className="brand-sub">v{model.product.version}</div>
              </div>
            </div>
          )}

          {page === "settings" && (
            <div className="rail-top">
              <button
                type="button"
                className="settings-entry"
                onClick={() => switchPage("main")}
              >
                <BackIcon />
                <span>返回</span>
              </button>
              <label className="settings-search">
                <SearchIcon />
                <input
                  ref={searchRef}
                  value={query}
                  onChange={(e) => setQuery(e.target.value)}
                  placeholder="搜索设置…"
                  spellCheck={false}
                  aria-label="搜索设置"
                />
              </label>
            </div>
          )}

          <div className="nav">
            {sections.map((s) => {
              const Icon = SECTION_ICON[s.id];
              const current = section !== undefined && s.id === section.id;
              return (
                <button
                  type="button"
                  key={s.id}
                  className="nav-item"
                  aria-current={current ? "page" : undefined}
                  onClick={() => setActive(s.id)}
                >
                  <Icon />
                  <span>{s.title}</span>
                </button>
              );
            })}
            {sections.length === 0 && <div className="nav-empty">没有匹配的设置</div>}
          </div>

          {page === "main" && (
            <div className="rail-foot">
              <button type="button" className="settings-entry" onClick={() => switchPage("settings")}>
                <GearIcon />
                <span>设置</span>
              </button>
            </div>
          )}
        </nav>

        <main className="main">
          {section === undefined ? (
            <div className="empty">没有匹配的设置。</div>
          ) : (
            <div className="page">
              <header className="page-head">
                <div className="page-head-text">
                  <h1 className="page-title">{section.title}</h1>
                  <p className="page-sub">{section.subtitle}</p>
                </div>
                {canReset && (
                  <button
                    type="button"
                    className="btn"
                    disabled={section.atDefaults || busy !== null}
                    onClick={() => requestReset(section)}
                  >
                    恢复默认设置
                  </button>
                )}
              </header>

              <SectionView
                section={section}
                busy={busy}
                onToggle={(id, on) => void onToggle(id, on)}
                onCommand={onCommand}
                accent={model.accent}
              />

              {section.id === "about" && (
                <AboutView
                  product={model.product}
                  update={updateInfo}
                  busy={updateBusy}
                  onCheck={() => void onCheckUpdate()}
                  onApply={() => void onApplyUpdate()}
                />
              )}

              {section.id !== "about" && section.groups.length === 0 && section.emptyNote !== null && (
                <div className="empty">{section.emptyNote}</div>
              )}
            </div>
          )}
        </main>
      </div>

      {error !== null && (
        <div className="toast" role="alert">
          <span>{error}</span>
          <button
            type="button"
            className="toast-close"
            aria-label="关闭提示"
            onClick={() => setError(null)}
          >
            ×
          </button>
        </div>
      )}

      {confirm !== null && (
        <div className="modal-mask" role="presentation">
          <div className="modal" role="dialog" aria-modal="true" aria-label={confirm.title}>
            <h2 className="modal-title">{confirm.title}</h2>
            <p className="modal-text">{confirm.message}</p>
            <div className="modal-acts">
              <button type="button" className="btn" onClick={() => setConfirm(null)}>
                取消
              </button>
              <button
                type="button"
                className="btn btn-accent"
                onClick={() => {
                  const run = confirm.run;
                  setConfirm(null);
                  run();
                }}
              >
                {confirm.confirmText}
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
