import { useCallback, useEffect, useState, type ReactElement } from "react";
import { applyUpdate, checkUpdate, fetchUpdateInfo, openDataDir } from "./api";
import type { ProductInfo, UpdateInfo } from "./types";

interface Props {
  product: ProductInfo;
  onError: (message: string) => void;
}

/** 仓库与许可。写死在这里而不是从 Rust 传：它们不随运行期状态变化。 */
const REPO = "github.com/Yi-One1/BarWright";
const ISSUES = "github.com/Yi-One1/BarWright/issues";
const AUTHOR = "Yi-One1";
const LICENSE = "MIT";

/** 没有 `note` 时的兜底文案（后端在每种状态下都会给 note，这里只是防御）。 */
function updateText(info: UpdateInfo): string {
  if (info.note !== null && info.note !== "") {
    return info.note;
  }
  switch (info.state) {
    case "checking":
      return "正在检查…";
    case "up-to-date":
      return "已是最新版本。";
    case "available":
      return info.latest === null ? "发现新版本。" : `发现新版本 v${info.latest}。`;
    case "downloading":
      return "正在下载更新…";
    case "error":
      return "检查更新失败。";
    default:
      return "尚未检查。";
  }
}

/**
 * 「关于」：只读信息 + 自动更新。
 *
 * 与设置项分开写，是因为这里的值**不能改**——它不该长得像一张能改的卡片。
 * 唯一的动作是「打开数据目录」与更新：用户想看日志或配置文件时不用自己翻路径。
 *
 * 版式与别的节一致：子标题在卡片外，卡片里是一行行"名字 / 值"。早先这里用了
 * `card-head`/`card-title`/`card-note` 三个样式类，但样式表里根本没有它们，
 * 结果整页没有内边距、文字贴着卡片边——所以现在只用真实存在的类。
 */
export function AboutView({ product, onError }: Props): ReactElement {
  const [opening, setOpening] = useState(false);
  const [update, setUpdate] = useState<UpdateInfo | null>(null);
  const [busy, setBusy] = useState(false);

  async function open(): Promise<void> {
    setOpening(true);
    try {
      await openDataDir();
    } catch (e) {
      onError(typeof e === "string" ? e : String(e));
    } finally {
      setOpening(false);
    }
  }

  /**
   * 读缓存下来的更新状态，不联网。
   *
   * 启动时的后台检查可能比窗口晚几秒回来，所以窗口每次获得焦点都重读一次；
   * 产品没有更新器（接口返回 null）时整张卡片不显示。
   */
  const loadUpdate = useCallback(async (): Promise<void> => {
    try {
      setUpdate(await fetchUpdateInfo());
    } catch {
      // 读不到更新状态不该影响关于页的其它信息。
    }
  }, []);

  useEffect(() => {
    void loadUpdate();
    const onFocus = (): void => void loadUpdate();
    window.addEventListener("focus", onFocus);
    return () => window.removeEventListener("focus", onFocus);
  }, [loadUpdate]);

  async function check(): Promise<void> {
    setBusy(true);
    try {
      setUpdate(await checkUpdate());
    } catch (e) {
      onError(typeof e === "string" ? e : String(e));
    } finally {
      setBusy(false);
    }
  }

  /** 安装版：下载 → 静默安装 → 自动重启；便携版：打开发布页。 */
  async function install(): Promise<void> {
    setBusy(true);
    try {
      await applyUpdate();
    } catch (e) {
      onError(typeof e === "string" ? e : String(e));
    } finally {
      // 安装版成功后进程会立即退出，这里复位也无妨；便携版则要恢复按钮。
      setBusy(false);
    }
  }

  return (
    <>
      <section className="group">
        <header className="group-head">
          <h2 className="group-title">版本与路径</h2>
        </header>
        <div className="card">
          <div className="about-list">
            <div className="about-key">产品</div>
            <div className="about-val">{product.name}</div>
            <div className="about-key">版本</div>
            <div className="about-val mono">v{product.version}</div>
            <div className="about-key">作者</div>
            <div className="about-val">{AUTHOR}</div>
            <div className="about-key">数据目录</div>
            <div className="about-val mono">{product.dataDir}</div>
          </div>
          <div className="actions">
            <button type="button" className="btn" onClick={() => void open()} disabled={opening}>
              {opening ? "正在打开…" : "打开数据目录"}
            </button>
          </div>
        </div>
      </section>

      {update !== null && (
        <section className="group">
          <header className="group-head">
            <h2 className="group-title">更新</h2>
          </header>
          <div className="card">
            <div className="about-list">
              <div className="about-key">状态</div>
              <div className="about-val">{updateText(update)}</div>
              <div className="about-key">通道</div>
              <div className="about-val">
                {update.installed ? "安装版（可一键更新）" : "便携版（请手动下载）"}
              </div>
            </div>
            <div className="actions">
              {update.state === "available" && (
                <button
                  type="button"
                  className="btn btn-accent"
                  onClick={() => void install()}
                  disabled={busy}
                >
                  {update.canInstall ? "更新" : "打开发布页"}
                </button>
              )}
              <button
                type="button"
                className="btn"
                onClick={() => void check()}
                disabled={busy || update.state === "checking" || update.state === "downloading"}
              >
                {busy ? "正在处理…" : "检查更新"}
              </button>
            </div>
          </div>
        </section>
      )}

      <section className="group">
        <header className="group-head">
          <h2 className="group-title">仓库与许可</h2>
        </header>
        <div className="card">
          <div className="about-list">
            <div className="about-key">源码</div>
            <div className="about-val mono">{REPO}</div>
            <div className="about-key">反馈</div>
            <div className="about-val mono">{ISSUES}</div>
            <div className="about-key">许可</div>
            <div className="about-val">{LICENSE}</div>
          </div>
        </div>
      </section>
    </>
  );
}
