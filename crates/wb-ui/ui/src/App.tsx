import { useCallback, useEffect, useRef, useState, type ReactElement } from "react";
import { listen } from "@tauri-apps/api/event";

import logo from "./assets/logo.png";
import { fetchModel, sendCommand } from "./api";
import { AboutView } from "./AboutView";
import { SectionView } from "./SectionView";
import { SECTION_ICON } from "./icons";
import type { Model, SectionId, ToggleId, UiCommand } from "./types";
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

export default function App(): ReactElement {
  const [model, setModel] = useState<Model | null>(null);
  /** `null` = 还没点过导航，跟随第一节。 */
  const [active, setActive] = useState<SectionId | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState<ToggleId | null>(null);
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

  // 窗口每次被叫到前面都重读一次：托盘改过、或别的实例改过，都会在这里对齐。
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

  if (model === null) {
    return (
      <div className="loading">
        {error === null ? "正在读取设置…" : `读取失败：${error}`}
      </div>
    );
  }

  const sections = model.sections;
  // 选中的节可能因为能力集变化而不存在了，兜底回第一节。
  const section = sections.find((s) => s.id === active) ?? sections[0];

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
        </div>

        <div className="rail-foot">{model.product.name}</div>
      </nav>

      <main className="main">
        {section === undefined ? (
          <div className="empty">这个产品还没有任何可显示的节。</div>
        ) : (
          <div className="page">
            <header className="page-head">
              <h1 className="page-title">{section.title}</h1>
              <p className="page-sub">{section.subtitle}</p>
            </header>

            <SectionView
              section={section}
              busy={busy}
              onToggle={(id, on) => void onToggle(id, on)}
              onCommand={(command) => void runCommand(command, null)}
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
    </div>
  );
}
