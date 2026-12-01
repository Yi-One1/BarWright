import { useCallback, useEffect, useRef, useState, type ReactElement } from "react";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";

import logo from "./assets/logo.png";
import { backToApp, fetchModel, sendCommand } from "./api";
import { AboutView } from "./AboutView";
import { SectionView } from "./SectionView";
import { BackIcon, SECTION_ICON, SearchIcon } from "./icons";
import type { Model, Row, Section, SectionId, ToggleId, UiCommand } from "./types";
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

/**
 * 当前窗口是不是设置窗口。
 *
 * 两个窗口共用同一套前端与同一份模型结构，只有"返回应用"和"搜索/恢复默认"
 * 这类软件级操作只在设置窗口出现。用 Tauri 的窗口标签判断，后端不用多传一个字段。
 */
function currentWindowLabel(): string {
  try {
    return getCurrentWindow().label;
  } catch {
    // 非 Tauri 环境（纯浏览器预览）按功能窗口处理。
    return "main";
  }
}

const IS_SETTINGS = currentWindowLabel() === "settings";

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

export default function App(): ReactElement {
  const [model, setModel] = useState<Model | null>(null);
  /** `null` = 还没点过导航，跟随第一节。 */
  const [active, setActive] = useState<SectionId | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState<ToggleId | null>(null);
  const [query, setQuery] = useState("");
  const [confirm, setConfirm] = useState<Confirm | null>(null);
  /** 命令在路上时不要被焦点刷新覆盖，否则开关会闪回旧值。 */
  const busyRef = useRef(false);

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

  // 首屏读一次。
  useEffect(() => {
    void refresh();
  }, [refresh]);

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

  // 窗口每次被叫到前面都重读一次：托盘改过、或另一个窗口改过，都会在这里对齐。
  useEffect(() => {
    const onFocus = (): void => {
      void refresh();
    };
    window.addEventListener("focus", onFocus);
    return () => window.removeEventListener("focus", onFocus);
  }, [refresh]);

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
   * 1. 把「关闭功能窗口时」改成「退出程序」——之后点 × 会直接退程序；
   * 2. 恢复某一节的默认值——会覆盖用户这一节的设置。
   */
  function onCommand(command: UiCommand): void {
    if (
      command.kind === "setChoice" &&
      command.id === CLOSE_ACTION_ID &&
      command.choice === "quit"
    ) {
      setConfirm({
        title: "关闭功能窗口时退出程序？",
        message: "设置后点功能窗口右上角的 × 会直接退出程序，托盘图标也会消失。",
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

  if (model === null) {
    return (
      <div className="loading">
        {error === null ? "正在读取设置…" : `读取失败：${error}`}
      </div>
    );
  }

  const q = query.trim().toLowerCase();
  const sections = q
    ? model.sections.filter((section) => sectionText(section).includes(q))
    : model.sections;
  // 选中的节可能因为搜索或能力集变化而不存在了，兜底回第一节。
  const section = sections.find((s) => s.id === active) ?? sections[0];
  const canReset =
    IS_SETTINGS && section !== undefined && (section.id === "app" || section.id === "appearance");

  return (
    <div className="shell" data-accent={model.accent}>
      <nav className="rail" aria-label="功能分区">
        <div className="brand">
          <img src={logo} alt="" width={26} height={26} />
          <div className="brand-text">
            <div className="brand-name">{model.product.name}</div>
            <div className="brand-sub">v{model.product.version}</div>
          </div>
        </div>

        {IS_SETTINGS && (
          <button
            type="button"
            className="settings-back"
            onClick={() => void backToApp()}
          >
            <BackIcon />
            <span>返回应用</span>
          </button>
        )}

        {IS_SETTINGS && (
          <label className="settings-search">
            <SearchIcon />
            <input
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              placeholder="搜索设置…"
              spellCheck={false}
              aria-label="搜索设置"
            />
          </label>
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

        <div className="rail-foot">{model.product.name}</div>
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
            />

            {section.id === "about" && (
              <AboutView product={model.product} onError={setError} />
            )}

            {section.id !== "about" && section.groups.length === 0 && section.emptyNote !== null && (
              <div className="empty">{section.emptyNote}</div>
            )}
          </div>
        )}
      </main>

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
