import type { ReactElement } from "react";
import { FieldRow } from "./FieldRow";
import type { Section, ToggleId, UiCommand } from "./types";

interface Props {
  section: Section;
  busy: ToggleId | null;
  onToggle: (id: ToggleId, on: boolean) => void;
  onCommand: (command: UiCommand) => void;
}

/**
 * 一节的内容：若干张卡片，每张卡片若干行开关。
 *
 * 界面不出主意：有没有组、组叫什么、开关灰不灰，全来自 Rust 侧的 `Model`。
 * 前端一个判断系统状态的 if 都不写——那是后端的活。
 */
export function SectionView({ section, busy, onToggle, onCommand }: Props): ReactElement | null {
  if (section.groups.length === 0) {
    return null;
  }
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
          {group.toggles.map((toggle) => (
            <div className="row" key={toggle.id}>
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
                busy={busy === toggle.id}
                label={toggle.label}
                onChange={(next) => onToggle(toggle.id, next)}
              />
            </div>
          ))}
          {group.fields.map((field) => (
            <FieldRow key={field.id} field={field} onCommand={onCommand} />
          ))}
          </div>
        </section>
      ))}
    </>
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
