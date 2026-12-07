/**
 * 窗口数据的 TypeScript 镜像。
 *
 * 这些类型必须与 `crates/wb-ui/src/model.rs` 一一对应——那边有 `json_shape_is_stable`
 * 与 `command_json_shape_is_stable` 两条测试锁住字段名，改 Rust 字段时那两条会红，
 * 提示你同步改这里。
 */

export type SectionId = "taskbar" | "color" | "appearance" | "app" | "about";

/**
 * 开关 ID。**是开集，不是联合类型**：窗口层服务两个产品，不知道任何功能名，
 * 所以键由各产品自己定（栏匠的见 `barwright-app/src/ui.rs` 的 `Key`）。
 * 拼错的兜底在后端：`dispatch` 会拒绝模型里不存在的 ID。
 */
export type ToggleId = string;

export interface Toggle {
  id: ToggleId;
  label: string;
  hint: string | null;
  on: boolean;
  available: boolean;
  /** `available === false` 时必有值：界面要能回答"为什么它是灰的"。 */
  unavailableReason: string | null;
  /** 只有这些开关全部打开时才可操作（灰显但保持可见）；空数组 = 不受影响。 */
  enabledWhen: ToggleId[];
  /** 只有这些下拉都等于指定值时才可操作（灰显但保持可见）。 */
  choiceWhen: ChoiceCondition[];
}

export type Control =
  | {
      kind: "number";
      value: number;
      min: number;
      max: number;
      step: number;
      unit: string;
      /** 显示除数：内部值 500、scale 1000 时显示 0.5。 */
      scale: number;
      /** 显示保留的小数位。 */
      decimals: number;
    }
  | { kind: "color"; argb: number }
  | { kind: "choice"; value: string; options: ChoiceOption[] }
  /** 磁贴选项：与 `choice` 同一套命令（`setChoice`），只是画成一排带预览的按钮。 */
  | { kind: "tiles"; value: string; options: ChoiceOption[] }
  /** 分段控件：2~4 个短选项横向平铺，同样发 `setChoice`。 */
  | { kind: "segmented"; value: string; options: ChoiceOption[] }
  /** 只读路径 + 「打开」/「更改…」按钮。 */
  | { kind: "path"; value: string };

export interface ChoiceOption {
  value: string;
  label: string;
}

/** 「某个下拉当前等于某个值」的条件。 */
export interface ChoiceCondition {
  id: string;
  value: string;
}

export interface Field {
  id: string;
  label: string;
  hint: string | null;
  available: boolean;
  unavailableReason: string | null;
  /** 只有这个开关打开时才显示（只影响显示，值仍然保存）。 */
  visibleWhen: string | null;
  /** 只有这些开关全部打开时才可操作（灰显但保持可见）。 */
  enabledWhen: string[];
  /** 只有这些下拉都等于指定值时才可操作（灰显但保持可见）。 */
  choiceWhen: ChoiceCondition[];
  /** 隐藏左侧标题：卡片标题已经说明的事不再重复（标签仍供读屏使用）。 */
  hideLabel: boolean;
  control: Control;
}

/** 一行两个颜色：暗底 / 亮底。 */
export interface ColorPair {
  id: string;
  label: string;
  dark: Field;
  light: Field;
  /** 行内透明度滑块（四种图标背景才有），渲染在暗底色块左侧。 */
  alpha: Field | null;
}

/** 卡片里的一行。顺序即显示顺序。 */
export type Row =
  | { kind: "toggle"; id: string; label: string; hint: string | null; on: boolean; available: boolean; unavailableReason: string | null; enabledWhen: string[]; choiceWhen: ChoiceCondition[] }
  | ({ kind: "field" } & Field)
  | ({ kind: "colors" } & ColorPair);

export interface Group {
  id: string;
  /** 卡片上方的子标题。**每张卡片都有**，没有名字的卡片只能靠猜。 */
  title: string;
  rows: Row[];
}

export interface Section {
  id: SectionId;
  title: string;
  /** 标题下面那行说明。 */
  subtitle: string;
  groups: Group[];
  /** 本节没有可调项目时的提示，否则 `null`。 */
  emptyNote: string | null;
  /** 本节设置是否全部等于默认值；为 true 时「恢复默认设置」置灰。 */
  atDefaults: boolean;
}

export interface ProductInfo {
  name: string;
  version: string;
  dataDir: string;
}

/** 自动更新状态。产品没有更新器时接口返回 null，不渲染更新卡片。 */
export interface UpdateInfo {
  /** `idle` / `checking` / `up-to-date` / `available` / `downloading` / `error` */
  state: string;
  current: string;
  latest: string | null;
  /** 当前是不是安装版；只有安装版能一键替换。 */
  installed: boolean;
  /** 给用户看的一行说明。 */
  note: string | null;
  /** 新版本的更新内容（纯文本）；拿不到时为 null。 */
  notes: string | null;
  canInstall: boolean;
}

export interface Model {
  product: ProductInfo;
  sections: Section[];
  /**
   * 窗口强调色：`orange` / `pink` / `green` / `blue` / `purple`。
   * 只在主题=`custom` 时生效；其余主题下前端用 `system`。
   */
  accent: string;
  /** 窗口主题：`follow`（跟随系统）/ `light` / `dark` / `custom`（固定浅色 + 强调色）。 */
  theme: string;
}

/** 窗口能发的命令。语义是"设为"，不是"取反"。 */
export type UiCommand =
  | { kind: "setToggle"; id: ToggleId; on: boolean }
  | { kind: "setNumber"; id: ToggleId; value: number }
  | { kind: "setColor"; id: ToggleId; argb: number }
  | { kind: "setChoice"; id: ToggleId; choice: string }
  /** 弹出系统「选择文件夹」并改这个路径项。 */
  | { kind: "pickPath"; id: ToggleId }
  /** 把某一节恢复成出厂默认值；只动这一节。 */
  | { kind: "resetSection"; section: SectionId };
