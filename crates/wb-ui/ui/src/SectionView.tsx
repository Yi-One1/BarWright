import type { ReactElement } from "react";
import { ColorSwatch, FieldRow } from "./FieldRow";
import type { Field, Row, Section, Toggle, ToggleId, UiCommand } from "./types";

interface Props {
  section: Section;
  busy: ToggleId | null;
  onToggle: (id: ToggleId, on: boolean) => void;
  onCommand: (command: UiCommand) => void;
}

/**
 * 一节的内容：若干组，每组一个标题 + 一张卡片。
 *
 * 界面不出主意：有没有组、组叫什么、行怎么排、开关灰不灰，全来自 Rust 侧的
 * `Model`。前端连"哪些行该显示"都只按 `visibleWhen` 机械过滤——不做任何
 * "这个开关打开所以那个该亮"的推断，那属于业务，属于后端。
 */
export function SectionView({ section, busy, onToggle, onCommand }: Props): ReactElement | null {
  if (section.groups.length === 0) {
    return null;
  }

  // 关着的开关 ID 集合：`visibleWhen` 指向它们时整行隐藏。
  const off = new Set<string>();
  for (const group of section.groups) {
    for (const row of group.rows) {
      if (row.kind === "toggle" && !row.on) {
        off.add(row.id);
      }
    }
  }
  const shown = (field: Field): boolean =>
    field.visibleWhen === null || !off.has(field.visibleWhen);

  return (
    <>
      {section.groups.map((group) => (
        <section className="group" key={group.id}>
          {/* 小标题在卡片**外面**：卡片是"一组设置"，标题是它的名字。
              标题为空时整块头部不渲染（单卡片的节不需要重复一遍节名）。 */}
          {(group.title !== "" || group.note !== null) && (
            <header className="group-head">
              {group.title !== "" && <h2 className="group-title">{group.title}</h2>}
              {group.note !== null && <p className="group-note">{group.note}</p>}
            </header>
          )}
          <div className="card">
            {group.rows.map((row) => (
              <RowView
                key={rowKey(row)}
                row={row}
                busy={busy}
                onToggle={onToggle}
                onCommand={onCommand}
                shown={shown}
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
}

function RowView({ row, busy, onToggle, onCommand, shown }: RowProps): ReactElement | null {
  if (row.kind === "toggle") {
    return (
      <ToggleRow
        toggle={row}
        busy={busy === row.id}
        onChange={(next) => onToggle(row.id, next)}
      />
    );
  }
  if (row.kind === "field") {
    return shown(row) ? <FieldRow field={row} onCommand={onCommand} /> : null;
  }
  // 两个颜色并排：分两行时用户要来回扫两行才能确认"这是一对"。
  if (!shown(row.dark) || !shown(row.light)) {
    return null;
  }
  return (
    <div className="row">
      <div className="row-main">
        <div className="row-label">{row.label}</div>
      </div>
      <div className="row-ctl swatch-pair">
        <ColorSwatch field={row.dark} onCommand={onCommand} caption="暗底" />
        <ColorSwatch field={row.light} onCommand={onCommand} caption="亮底" />
      </div>
    </div>
  );
}

interface ToggleRowProps {
  toggle: Toggle;
  busy: boolean;
  onChange: (on: boolean) => void;
}

function ToggleRow({ toggle, busy, onChange }: ToggleRowProps): ReactElement {
  return (
    <div className="row">
      <div className="row-main">
        <div className="row-label">{toggle.label}</div>
        {toggle.hint !== null && <div className="row-hint">{toggle.hint}</div>}
        {!toggle.available && toggle.unavailableReason !== null && (
          <div className="row-reason">{toggle.unavailableReason}</div>
        )}
      </div>
      <Switch
        on={toggle.on}
        available={toggle.available}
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
