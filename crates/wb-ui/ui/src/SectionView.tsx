import type { ReactElement } from "react";
import { ColorSwatch, FieldRow, NumberControl } from "./FieldRow";
import type {
  ChoiceCondition,
  Control,
  Field,
  Row,
  Section,
  Toggle,
  ToggleId,
  UiCommand,
} from "./types";

/**
 * 「从 N 项里选一项」的控件当前值；其它控件返回 `undefined`。
 *
 * 下拉、磁贴、分段只是画法不同，语义都是选一项，`choiceWhen` 必须能读到它们。
 * 写成穷举的 `switch` 而不是 `kind === "choice" || ...` 串：**新增控件种类时
 * 漏写这里会编译不过**（`never` 兜底会报错）。2026-12-08 就是因为只列了前两种，
 * 分段控件一上线「判定粒度」的值读不到，三个区全被灰掉。
 */
function choiceValue(control: Control): string | undefined {
  switch (control.kind) {
    case "choice":
    case "tiles":
    case "segmented":
      return control.value;
    case "number":
    case "color":
    case "path":
      return undefined;
    default: {
      const unreachable: never = control;
      return unreachable;
    }
  }
}

interface Props {
  section: Section;
  busy: ToggleId | null;
  onToggle: (id: ToggleId, on: boolean) => void;
  onCommand: (command: UiCommand) => void;
  /** 用户挑的主题色键（`orange`…），「自定义」磁贴的预览点用它上色。 */
  accent: string;
}

/**
 * 一节的内容：若干组，每组一个标题 + 一张卡片。
 *
 * 界面不出主意：有没有组、组叫什么、行怎么排、开关灰不灰，全来自 Rust 侧的
 * `Model`。前端连"哪些行该显示 / 该不该能点"都只按 `visibleWhen` / `enabledWhen`
 * 机械过滤——不做任何"这个开关打开所以那个该亮"的推断，那属于业务，属于后端。
 */
export function SectionView({ section, busy, onToggle, onCommand, accent }: Props): ReactElement | null {
  if (section.groups.length === 0) {
    return null;
  }

  // 关着的开关 ID 集合：`visibleWhen` 指向它们时整行隐藏。
  const off = new Set<string>();
  // 每个"从 N 项里选一项"控件的当前值：`choiceWhen` 用它判断"主题是不是自定义"
  // "判定粒度是不是分区独立"这类联动。三种画法（下拉 / 磁贴 / 分段）都要收进来，
  // 少收一种就等于把依赖它的那一组设置永久灰掉。
  const choices = new Map<string, string>();
  for (const group of section.groups) {
    for (const row of group.rows) {
      if (row.kind === "toggle" && !row.on) {
        off.add(row.id);
      }
      if (row.kind === "field") {
        const value = choiceValue(row.control);
        if (value !== undefined) {
          choices.set(row.id, value);
        }
      }
    }
  }
  const shown = (field: Field): boolean =>
    field.visibleWhen === null || !off.has(field.visibleWhen);
  // 联动禁用：`enabledWhen` 里的开关**全部打开**、且 `choiceWhen` 里的下拉
  // 全部等于指定值时，才可操作（灰显但不隐藏）。
  // 与 `visibleWhen` 是两回事：那个决定显不显示，这个只决定能不能操作。
  const enabled = (when: string[], conditions: ChoiceCondition[] = []): boolean =>
    when.every((id) => !off.has(id)) &&
    conditions.every((condition) => choices.get(condition.id) === condition.value);

  return (
    <>
      {section.groups.map((group) => (
        <section className="group" key={group.id}>
          {/* 小标题在卡片**外面**：卡片是"一组设置"，标题是它的名字。
              标题总是有值（模型里 `Group.title` 非空），所以头部总是渲染。 */}
          <header className="group-head">
            <h2 className="group-title">{group.title}</h2>
          </header>
          <div className="card">
            {group.rows.map((row) => (
              <RowView
                key={rowKey(row)}
                row={row}
                busy={busy}
                onToggle={onToggle}
                onCommand={onCommand}
                shown={shown}
                enabled={enabled}
                accent={accent}
              />
            ))}
          </div>
        </section>
      ))}
    </>
  );
}

function rowKey(row: Row): string {
  // 颜色行有两个控件 ID，用行自己的 id 做 key，避免和控件命名空间混在一起。
  return row.kind === "colors" ? `colors:${row.id}` : row.id;
}

interface RowProps {
  row: Row;
  busy: ToggleId | null;
  onToggle: (id: ToggleId, on: boolean) => void;
  onCommand: (command: UiCommand) => void;
  shown: (field: Field) => boolean;
  enabled: (when: string[], conditions?: ChoiceCondition[]) => boolean;
  accent: string;
}

function RowView({ row, busy, onToggle, onCommand, shown, enabled, accent }: RowProps): ReactElement | null {
  if (row.kind === "toggle") {
    return (
      <ToggleRow
        toggle={row}
        busy={busy === row.id}
        disabled={!enabled(row.enabledWhen, row.choiceWhen)}
        onChange={(next) => onToggle(row.id, next)}
      />
    );
  }
  if (row.kind === "field") {
    return shown(row) ? (
      <FieldRow
        field={row}
        disabled={!enabled(row.enabledWhen, row.choiceWhen)}
        onCommand={onCommand}
        accent={accent}
      />
    ) : null;
  }
  // 两个颜色并排：分两行时用户要来回扫两行才能确认"这是一对"。
  if (!shown(row.dark) || !shown(row.light)) {
    return null;
  }
  const disabled = !enabled(row.dark.enabledWhen, row.dark.choiceWhen);
  return (
    <div className={disabled ? "row row-disabled" : "row"}>
      <div className="row-main">
        <div className="row-label">{row.label}</div>
      </div>
      <div className="row-ctl swatch-pair">
        {row.alpha !== null && (
          <NumberControl field={row.alpha} disabled={disabled} onCommand={onCommand} />
        )}
        <ColorSwatch field={row.dark} disabled={disabled} onCommand={onCommand} caption="暗底" />
        <ColorSwatch field={row.light} disabled={disabled} onCommand={onCommand} caption="亮底" />
      </div>
    </div>
  );
}

interface ToggleRowProps {
  toggle: Toggle;
  busy: boolean;
  disabled: boolean;
  onChange: (on: boolean) => void;
}

function ToggleRow({ toggle, busy, disabled, onChange }: ToggleRowProps): ReactElement {
  return (
    <div className={disabled ? "row row-disabled" : "row"}>
      <div className="row-main">
        <div className="row-label">{toggle.label}</div>
        {toggle.hint !== null && <div className="row-hint">{toggle.hint}</div>}
        {!toggle.available && toggle.unavailableReason !== null && (
          <div className="row-reason">{toggle.unavailableReason}</div>
        )}
      </div>
      <Switch
        on={toggle.on}
        available={toggle.available && !disabled}
        busy={busy}
        label={toggle.label}
        onChange={onChange}
      />
    </div>
  );
}

interface SwitchProps {
  on: boolean;
  available: boolean;
  busy: boolean;
  label: string;
  onChange: (on: boolean) => void;
}

/**
 * 开关。`aria-checked` 是唯一的状态来源，样式表也读它，
 * 所以视觉与无障碍不会走偏。
 */
function Switch({ on, available, busy, label, onChange }: SwitchProps): ReactElement {
  return (
    <button
      type="button"
      role="switch"
      className="switch"
      aria-checked={on}
      aria-disabled={!available}
      aria-label={label}
      data-busy={busy ? "true" : "false"}
      disabled={!available || busy}
      onClick={() => onChange(!on)}
    />
  );
}
