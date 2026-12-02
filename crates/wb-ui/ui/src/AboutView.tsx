import { type ReactElement } from "react";
import { openUrl } from "./api";
import type { ProductInfo, UpdateInfo } from "./types";

interface Props {
  product: ProductInfo;
  /** 更新状态由窗口壳统一读取，标题栏与关于页共用同一份。 */
  update: UpdateInfo | null;
  /** 检查/下载是否在途。 */
  busy: boolean;
  /** 立刻检查一次更新（会联网）。 */
  onCheck: () => void;
  /** 安装更新（安装版静默替换；便携版打开发布页）。 */
  onApply: () => void;
}

/** 仓库与许可。写死在这里而不是从 Rust 传：它们不随运行期状态变化。 */
const REPO = "github.com/Yi-One1/BarWright";
const ISSUES = "github.com/Yi-One1/BarWright/issues";
const REPO_URL = "https://github.com/Yi-One1/BarWright";
const ISSUES_URL = "https://github.com/Yi-One1/BarWright/issues";
const AUTHOR = "毅One";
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
      return info.latest === null ? "发现新版本" : `发现新版本 v${info.latest}`;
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
 * 数据目录只在「通用」里展示与更改，这里不再重复。
 *
 * 版式与别的节一致：子标题在卡片外，卡片里是一行行"名字 / 值"。早先这里用了
 * `card-head`/`card-title`/`card-note` 三个样式类，但样式表里根本没有它们，
 * 结果整页没有内边距、文字贴着卡片边——所以现在只用真实存在的类。
 */
export function AboutView({ product, update, busy, onCheck, onApply }: Props): ReactElement {
  return (
    <>
      <section className="group">
        <header className="group-head">
          <h2 className="group-title">版本与作者</h2>
        </header>
        <div className="card">
          <div className="about-list">
            <div className="about-key">产品</div>
            <div className="about-val">{product.name}</div>
            <div className="about-key">版本</div>
            <div className="about-val">
              {/* 版本号保留等宽数字；括号里的产品形态与「产品」「作者」一样走正文文字。 */}
              <span className="mono">v{product.version}</span>
              {update !== null && (
                <span>（{update.installed ? "安装版" : "便携版"}）</span>
              )}
            </div>
            <div className="about-key">作者</div>
            <div className="about-val">{AUTHOR}</div>
          </div>
        </div>
      </section>

      <section className="group">
        <header className="group-head">
          <h2 className="group-title">仓库与许可</h2>
        </header>
        <div className="card">
          <div className="about-list">
            <div className="about-key">GitHub 仓库</div>
            <div className="about-val about-link">
              <span className="mono about-link-text" title={REPO}>
                {REPO}
              </span>
              <button
                type="button"
                className="btn btn-compact"
                onClick={() => {
                  void openUrl(REPO_URL).catch(() => {});
                }}
              >
                打开仓库
              </button>
            </div>
            <div className="about-key">问题反馈</div>
            <div className="about-val about-link">
              <span className="mono about-link-text" title={ISSUES}>
                {ISSUES}
              </span>
              <button
                type="button"
                className="btn btn-compact"
                onClick={() => {
                  void openUrl(ISSUES_URL).catch(() => {});
                }}
              >
                问题反馈
              </button>
            </div>
            <div className="about-key">许可</div>
            <div className="about-val">{LICENSE}</div>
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
              <div className="about-val about-status">
                <span
                  className={
                    update.state === "available"
                      ? "about-status-text about-status-strong"
                      : "about-status-text"
                  }
                >
                  {updateText(update)}
                </span>
                {/* 按钮紧跟状态文字，不单独占一行、也不推到右侧——短文案下
                    整行仍然只占一行。 */}
                <span className="about-status-actions">
                  {/* 只有一个按钮：发现新版本后「检查更新」直接变成对应动作，
                      不再额外加一个按钮。 */}
                  {update.state === "available" ? (
                    <button
                      type="button"
                      className="btn btn-accent btn-compact"
                      onClick={onApply}
                      disabled={busy}
                    >
                      {busy ? "正在处理…" : update.canInstall ? "更新" : "手动更新"}
                    </button>
                  ) : (
                    <button
                      type="button"
                      className="btn btn-compact"
                      onClick={onCheck}
                      disabled={
                        busy || update.state === "checking" || update.state === "downloading"
                      }
                    >
                      {busy ? "正在处理…" : "检查更新"}
                    </button>
                  )}
                </span>
              </div>
            </div>
            {update.state === "available" && (
              <div className="about-notes">
                <div className="about-notes-title">更新内容</div>
                <div className="about-notes-body">
                  {update.notes !== null && update.notes !== ""
                    ? update.notes
                    : "未能获取更新内容，请到发布页查看。"}
                </div>
              </div>
            )}
          </div>
        </section>
      )}
    </>
  );
}
