import { useState, type ReactElement } from "react";
import { openDataDir } from "./api";
import type { ProductInfo } from "./types";

interface Props {
  product: ProductInfo;
  onError: (message: string) => void;
}

/** 仓库与许可。写死在这里而不是从 Rust 传：它们不随运行期状态变化。 */
const REPO = "github.com/Yi-One1/BarWright";
const ISSUES = "github.com/Yi-One1/BarWright/issues";
const AUTHOR = "Yi-One1";
const LICENSE = "MIT";

/**
 * 「关于」：只读信息。
 *
 * 与设置项分开写，是因为这里的值**不能改**——它不该长得像一张能改的卡片。
 * 唯一的动作是「打开数据目录」：用户想看日志或配置文件时不用自己翻路径。
 *
 * 版式与别的节一致：子标题在卡片外，卡片里是一行行"名字 / 值"。早先这里用了
 * `card-head`/`card-title`/`card-note` 三个样式类，但样式表里根本没有它们，
 * 结果整页没有内边距、文字贴着卡片边——所以现在只用真实存在的类。
 */
export function AboutView({ product, onError }: Props): ReactElement {
  const [opening, setOpening] = useState(false);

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
