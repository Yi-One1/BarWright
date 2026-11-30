import { useEffect, useState, type ReactElement } from "react";
import type { Field, UiCommand } from "./types";

interface Props {
  field: Field;
  onCommand: (command: UiCommand) => void;
}

/**
 * 一个非布尔设置项：滑块 / 颜色 / 下拉。
 *
 * 三种控件都用原生表单元素，没有自定义绘制——原生控件自带键盘操作、高对比度
 * 与输入法行为，自绘一个"更好看"的滑块要额外把这些补回来，不值得。
 */
export function FieldRow({ field, onCommand }: Props): ReactElement {
  return (
    <div className="row">
      <div className="row-main">
        <div className="row-label">{field.label}</div>
        {field.hint !== null && <div className="row-hint">{field.hint}</div>}
        {!field.available && field.unavailableReason !== null && (
          <div className="row-reason">{field.unavailableReason}</div>
        )}
      </div>
      <div className="row-ctl">
        {field.control.kind === "number" && (
          <NumberControl field={field} onCommand={onCommand} />
        )}
        {field.control.kind === "color" && (
          <ColorControl field={field} onCommand={onCommand} />
        )}
        {field.control.kind === "choice" && (
          <ChoiceControl field={field} onCommand={onCommand} />
        )}
      </div>
    </div>
  );
}

/** 拖动的过程中只动本地显示，松手才发命令——否则一次拖动会打出几十条命令。 */
function NumberControl({ field, onCommand }: Props): ReactElement {
  if (field.control.kind !== "number") {
    return <span />;
  }
  const { value, min, max, step, unit } = field.control;
  const [local, setLocal] = useState(value);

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
        disabled={!field.available}
        aria-label={field.label}
        onChange={(e) => setLocal(Number(e.target.value))}
        onPointerUp={commit}
        onKeyUp={commit}
        onBlur={commit}
      />
      <span className="number-val mono">
        {local}
        {unit}
      </span>
    </div>
  );
}

/** `0xAARRGGBB` ↔ `#rrggbb`。alpha 一律按不透明处理，透明度是单独一项。 */
function ColorControl({ field, onCommand }: Props): ReactElement {
  if (field.control.kind !== "color") {
    return <span />;
  }
  const hex = `#${(field.control.argb & 0x00ff_ffff).toString(16).padStart(6, "0")}`;
  return (
    <input
      type="color"
      className="color-ctl"
      value={hex}
      disabled={!field.available}
      aria-label={field.label}
      onChange={(e) => {
        const rgb = Number.parseInt(e.target.value.slice(1), 16);
        onCommand({ kind: "setColor", id: field.id, argb: (0xff00_0000 | rgb) >>> 0 });
      }}
    />
  );
}

function ChoiceControl({ field, onCommand }: Props): ReactElement {
  if (field.control.kind !== "choice") {
    return <span />;
  }
  return (
    <select
      className="choice-ctl"
      value={field.control.value}
      disabled={!field.available}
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
