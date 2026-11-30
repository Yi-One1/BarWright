import { useState, type ReactElement } from "react";
import { openDataDir } from "./api";
import type { ProductInfo } from "./types";

interface Props {
  product: ProductInfo;
  onError: (message: string) => void;
}

/**
 * 「关于」：版本与数据目录。
 *
 * 与设置项分开写，是因为这里的值**只读**——它不该长得像一张能改的卡片。
 * 唯一的动作是「打开数据目录」：用户想看日志或配置文件时不用自己翻 `%LOCALAPPDATA%`。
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
    <section className="card">
      <header className="card-head">
        <div className="card-title">版本信息</div>
        <div className="card-note">出问题时把数据目录里的日志发出去，比截图管用。</div>
      </header>
      <div className="about-list">
        <div className="about-key">产品</div>
        <div className="about-val">{product.name}</div>
        <div className="about-key">版本</div>
        <div className="about-val mono">{product.version}</div>
        <div className="about-key">数据目录</div>
        <div className="about-val mono">{product.dataDir}</div>
      </div>
      <div className="actions">
        <button type="button" className="btn" onClick={() => void open()} disabled={opening}>
          {opening ? "正在打开…" : "打开数据目录"}
        </button>
      </div>
    </section>
  );
}
