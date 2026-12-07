import { useEffect, useRef, useState, type ReactElement } from "react";
import { openDataDir } from "./api";
import type { Field, UiCommand } from "./types";

interface Props {
  field: Field;
  /** 联动禁用（如总开关关着）。与 `field.available` 是两回事：这里灰显但不解释原因。 */
  disabled?: boolean;
  onCommand: (command: UiCommand) => void;
  /** 用户挑的主题色键（`orange`…）。只有「自定义」磁贴的预览点会用到它。 */
  accent?: string;
}

/**
 * 一个非布尔设置项：滑块 / 颜色 / 下拉。
 *
 * 三种控件都用原生表单元素，没有自定义绘制——原生控件自带键盘操作、高对比度
 * 与输入法行为，自绘一个"更好看"的滑块要额外把这些补回来，不值得。
 */
export function FieldRow({ field, disabled = false, onCommand, accent }: Props): ReactElement {
  const locked = !field.available || disabled;
  // 路径行独占两行：标签与说明占第一行，路径与按钮占第二行。
  // 单行时说明会被路径控件挤成窄条，地址也显示不全（用户 2026-12-02 反馈）。
  const classes = ["row"];
  if (disabled) {
    classes.push("row-disabled");
  }
  if (field.control.kind === "path") {
    classes.push("row-path");
  }
  // 磁贴也要整行：四个预览块挤在右半边会把说明文字压成一条缝。
  if (field.control.kind === "tiles") {
    classes.push("row-tiles");
  }
  return (
    <div className={classes.join(" ")}>
      <div className="row-main">
        {!field.hideLabel && <div className="row-label">{field.label}</div>}
        {field.hint !== null && <div className="row-hint">{field.hint}</div>}
        {!field.available && field.unavailableReason !== null && (
          <div className="row-reason">{field.unavailableReason}</div>
        )}
      </div>
      <div className="row-ctl">
        {field.control.kind === "number" && (
          <NumberControl field={field} disabled={locked} onCommand={onCommand} />
        )}
        {field.control.kind === "color" && (
          <ColorSwatch field={field} disabled={locked} onCommand={onCommand} />
        )}
        {field.control.kind === "choice" &&
          (field.id === "appearance.accent" ? (
            <AccentSwatches field={field} disabled={locked} onCommand={onCommand} />
          ) : (
            <ChoiceControl field={field} disabled={locked} onCommand={onCommand} />
          ))}
        {field.control.kind === "segmented" && (
          <SegmentedControl field={field} disabled={locked} onCommand={onCommand} />
        )}
        {field.control.kind === "tiles" && (
          <ThemeTiles
            field={field}
            disabled={locked}
            accent={accent ?? "orange"}
            onCommand={onCommand}
          />
        )}
        {field.control.kind === "path" && (
          <PathControl field={field} disabled={locked} onCommand={onCommand} />
        )}
      </div>
    </div>
  );
}

/** 拖动的过程中只动本地显示，松手才发命令——否则一次拖动会打出几十条命令。 */
export function NumberControl({ field, disabled = false, onCommand }: Props): ReactElement {
  if (field.control.kind !== "number") {
    return <span />;
  }
  const { value, min, max, step, unit, scale, decimals } = field.control;
  const [local, setLocal] = useState(value);
  // 内部值保持整数（毫秒），界面按 scale 折算——例如 500ms 显示为 0.5s。
  const shown = (local / scale).toFixed(decimals);

  // 外部值变了（托盘改了、另一处改了），跟过去。
  useEffect(() => setLocal(value), [value]);

  const commit = (): void => {
    if (local !== value) {
      onCommand({ kind: "setNumber", id: field.id, value: local });
    }
  };

  return (
    <div className="number-ctl">
      <input
        type="range"
        min={min}
        max={max}
        step={step}
        value={local}
        disabled={!field.available || disabled}
        aria-label={field.label}
        onChange={(e) => setLocal(Number(e.target.value))}
        onPointerUp={commit}
        onKeyUp={commit}
        onBlur={commit}
      />
      <span className="number-val mono">
        {shown}
        {unit}
      </span>
    </div>
  );
}

/**
 * `0xAARRGGBB` ↔ `#rrggbb`。alpha 一律按不透明处理，透明度是单独一项。
 *
 * 取色器在拖动时会连续触发 `input`（Windows 上实测一次拖动几百次）。原样转发
 * 等于把几百条命令、几百次落盘打给后端——日志里能看到同一秒几十行"已保存"。
 * 所以：本地即时显示，停手 350 ms 才下发一次，失焦时立即补一次。
 */
export function ColorSwatch({
  field,
  disabled = false,
  onCommand,
  caption,
}: Props & { caption?: string }): ReactElement {
  if (field.control.kind !== "color") {
    return <span />;
  }
  const argb = field.control.argb;
  const propHex = `#${(argb & 0x00ff_ffff).toString(16).padStart(6, "0")}`;
  const [local, setLocal] = useState(propHex);
  const pending = useRef<number | null>(null);

  // 外部值变了（另一处改的、托盘改的），跟过去。
  useEffect(() => setLocal(propHex), [propHex]);

  const toArgb = (hex: string): number =>
    (0xff00_0000 | Number.parseInt(hex.slice(1), 16)) >>> 0;

  const flush = (hex: string): void => {
    if (pending.current !== null) {
      window.clearTimeout(pending.current);
      pending.current = null;
    }
    const next = toArgb(hex);
    if (next !== argb) {
      onCommand({ kind: "setColor", id: field.id, argb: next });
    }
  };

  const input = (
    <input
      type="color"
      className="color-ctl"
      value={local}
      disabled={!field.available || disabled}
      aria-label={caption === undefined ? field.label : `${field.label} · ${caption}`}
      onChange={(e) => {
        const hex = e.target.value;
        setLocal(hex);
        if (pending.current !== null) {
          window.clearTimeout(pending.current);
        }
        pending.current = window.setTimeout(() => {
          pending.current = null;
          const next = toArgb(hex);
          if (next !== argb) {
            onCommand({ kind: "setColor", id: field.id, argb: next });
          }
        }, 350);
      }}
      onBlur={(e) => flush(e.target.value)}
    />
  );

  if (caption === undefined) {
    return input;
  }
  // 并排两格时标签只剩「暗底 / 亮底」，行标题在左侧统一给出元素名。
  return (
    <label className="swatch">
      {input}
      <span className="swatch-caption">{caption}</span>
    </label>
  );
}

/**
 * 路径：只读展示 + 「打开」/「更改」。
 *
 * 打开的是产品自己的数据目录（`ui_open_data_dir`）；「更改」只发 `pickPath`，
 * 具体弹框与搬家由后端负责——前端不知道"路径项"背后是什么。
 */
function PathControl({ field, disabled = false, onCommand }: Props): ReactElement {
  if (field.control.kind !== "path") {
    return <span />;
  }
  const locked = !field.available || disabled;
  return (
    <div className="path-ctl">
      <span className="path-val mono" title={field.control.value}>
        {field.control.value}
      </span>
      <button
        type="button"
        className="btn"
        disabled={locked}
        onClick={() => {
          void openDataDir().catch(() => {
            // 打开失败不打断设置页；用户还能手动去资源管理器里找。
          });
        }}
      >
        打开
      </button>
      <button
        type="button"
        className="btn"
        disabled={locked}
        onClick={() => onCommand({ kind: "pickPath", id: field.id })}
      >
        更改
      </button>
    </div>
  );
}

/**
 * 主题色：五个纯色圆角按钮。
 *
 * 视觉上只有颜色，不写文字；`aria-label` / `title` 保留颜色名，键盘与读屏用户
 * 仍能分辨。选中态用描边而不是文字或勾，保持"只有颜色"的观感。
 */
function AccentSwatches({ field, disabled = false, onCommand }: Props): ReactElement {
  const control = field.control;
  if (control.kind !== "choice") {
    return <span />;
  }
  return (
    <div className="accent-picker" role="group" aria-label={field.label}>
      {control.options.map((option) => (
        <button
          key={option.value}
          type="button"
          className="accent-swatch"
          data-swatch={option.value}
          aria-label={option.label}
          title={option.label}
          aria-pressed={option.value === control.value}
          disabled={!field.available || disabled}
          onClick={() => onCommand({ kind: "setChoice", id: field.id, choice: option.value })}
        />
      ))}
    </div>
  );
}

/**
 * 主题磁贴：一排带预览缩略图的按钮。
 *
 * 语义与下拉完全一致——点一下发 `setChoice`，后端不区分"磁贴"和"下拉"的命令。
 * 预览图全部由 CSS 画（深浅底色 + 圆点 + 卡片块），不加载任何图片：换主题、
 * 换缩放都不会糊，也不给 exe 增加一字节。
 *
 * 「自定义」磁贴的圆点用**用户当前挑的主题色**，否则四档预览里有两档长得一样，
 * 看不出自定义到底改了什么。
 */
function ThemeTiles({
  field,
  disabled = false,
  accent,
  onCommand,
}: Props & { accent: string }): ReactElement {
  const control = field.control;
  if (control.kind !== "tiles") {
    return <span />;
  }
  return (
    <div className="theme-grid" role="group" aria-label={field.label}>
      {control.options.map((option) => (
        <button
          key={option.value}
          type="button"
          className="theme-tile"
          data-theme-choice={option.value}
          aria-pressed={option.value === control.value}
          disabled={!field.available || disabled}
          onClick={() => onCommand({ kind: "setChoice", id: field.id, choice: option.value })}
        >
          <span
            className="theme-preview"
            aria-hidden="true"
            data-accent-dot={option.value === "custom" ? accent : undefined}
          />
          <span className="theme-name">{option.label}</span>
        </button>
      ))}
    </div>
  );
}

/**
 * 分段控件：2~4 个短选项平铺成一条，点一次就选中。
 *
 * 语义就是"从 N 项里选一项"，所以命令仍是 `setChoice` —— 与下拉、磁贴共用一条通路，
 * 后端不区分画法。键盘按 radiogroup 的惯例走：只有选中项进 Tab 序列，左右箭头切换并
 * 把焦点带到新选项上，避免"按了没反应"。
 *
 * 只适合短文案 + 少量选项；文案长或选项多时仍应用下拉（否则按钮会挤成一条缝）。
 */
function SegmentedControl({ field, disabled = false, onCommand }: Props): ReactElement {
  // 钩子必须在任何提前返回之前：控件种类理论上可能在同一位置变化。
  const group = useRef<HTMLDivElement>(null);
  if (field.control.kind !== "segmented") {
    return <span />;
  }
  const { value, options } = field.control;
  const locked = !field.available || disabled;

  const move = (dir: number): void => {
    const index = options.findIndex((option) => option.value === value);
    const next = options[(index + dir + options.length) % options.length];
    if (next === undefined) {
      return;
    }
    onCommand({ kind: "setChoice", id: field.id, choice: next.value });
    group.current
      ?.querySelector<HTMLButtonElement>(`[data-seg="${next.value}"]`)
      ?.focus();
  };

  return (
    <div
      ref={group}
      className="segmented"
      role="radiogroup"
      aria-label={field.label}
      onKeyDown={(e) => {
        if (e.key === "ArrowRight" || e.key === "ArrowDown") {
          e.preventDefault();
          move(1);
        } else if (e.key === "ArrowLeft" || e.key === "ArrowUp") {
          e.preventDefault();
          move(-1);
        }
      }}
    >
      {options.map((option) => (
        <button
          key={option.value}
          type="button"
          role="radio"
          className="segmented-item"
          data-seg={option.value}
          aria-checked={option.value === value}
          tabIndex={option.value === value ? 0 : -1}
          disabled={locked}
          onClick={() => onCommand({ kind: "setChoice", id: field.id, choice: option.value })}
        >
          {option.label}
        </button>
      ))}
    </div>
  );
}

function ChoiceControl({ field, disabled = false, onCommand }: Props): ReactElement {
  if (field.control.kind !== "choice") {
    return <span />;
  }
  return (
    <select
      className="choice-ctl"
      value={field.control.value}
      disabled={!field.available || disabled}
      aria-label={field.label}
      onChange={(e) => onCommand({ kind: "setChoice", id: field.id, choice: e.target.value })}
    >
      {field.control.options.map((option) => (
        <option key={option.value} value={option.value}>
          {option.label}
        </option>
      ))}
    </select>
  );
}
