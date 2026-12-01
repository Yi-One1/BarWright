import type { SectionId } from "./types";

/**
 * 导航项的小图标。
 *
 * 自己画几何图形，不引图标库：四个图标加起来不到 1 KB，也不必为 4 个图标多一个依赖。
 * 统一 16×16、`currentColor`、1.6 线宽，随文字颜色走。
 */
const SIZE = 16;

function Frame({ children }: { children: React.ReactNode }) {
  return (
    <svg
      width={SIZE}
      height={SIZE}
      viewBox="0 0 16 16"
      fill="none"
      stroke="currentColor"
      strokeWidth={1.5}
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
      focusable="false"
    >
      {children}
    </svg>
  );
}

/** 任务栏：一条横栏 + 两个按钮。 */
function TaskbarIcon() {
  return (
    <Frame>
      <rect x="1.8" y="3.2" width="12.4" height="9.6" rx="2.2" />
      <path d="M4.4 10.2h2.6M8.6 10.2h3" />
    </Frame>
  );
}

/** 颜色：一滴水/一管颜料。 */
function ColorIcon() {
  return (
    <Frame>
      <path d="M8 2.2c2.2 2.4 3.6 4.1 3.6 5.8a3.6 3.6 0 1 1-7.2 0c0-1.7 1.4-3.4 3.6-5.8Z" />
      <path d="M6.5 8.6a1.7 1.7 0 0 0 1.7 1.7" />
    </Frame>
  );
}

/** 程序：两条滑杆。 */
function AppIcon() {
  return (
    <Frame>
      <path d="M2.4 5.2h11.2M2.4 10.8h11.2" />
      <circle cx="6" cy="5.2" r="1.5" fill="currentColor" stroke="none" />
      <circle cx="10.4" cy="10.8" r="1.5" fill="currentColor" stroke="none" />
    </Frame>
  );
}

/** 关于：圆圈里的 i。 */
function AboutIcon() {
  return (
    <Frame>
      <circle cx="8" cy="8" r="5.8" />
      <path d="M8 7.4v3.4" />
      <circle cx="8" cy="5.3" r="0.85" fill="currentColor" stroke="none" />
    </Frame>
  );
}

/** 外观：调色板，一圈轮廓加两个色点。 */
function AppearanceIcon() {
  return (
    <Frame>
      <path d="M8 2.6a5.4 5.4 0 0 0 0 10.8c.9 0 1.3-.6 1.3-1.2 0-.7-.6-.9-.6-1.5 0-.5.4-.9 1-.9h.9c1.6 0 2.8-1.2 2.8-2.8C13.4 4.4 11 2.6 8 2.6z" />
      <circle cx="6.1" cy="6.3" r="0.8" fill="currentColor" stroke="none" />
      <circle cx="9.2" cy="5.6" r="0.8" fill="currentColor" stroke="none" />
    </Frame>
  );
}

/** 按节 ID 取图标。新增节时这里补一个分支，`Record` 保证漏不掉。 */
export const SECTION_ICON: Record<SectionId, () => React.ReactElement> = {
  taskbar: TaskbarIcon,
  color: ColorIcon,
  appearance: AppearanceIcon,
  app: AppIcon,
  about: AboutIcon,
};

/** 返回：左箭头。设置窗口左上角用。 */
export function BackIcon() {
  return (
    <Frame>
      <path d="M9.8 3.6 5.4 8l4.4 4.4" />
    </Frame>
  );
}

/** 搜索：放大镜。 */
export function SearchIcon() {
  return (
    <Frame>
      <circle cx="7.1" cy="7.1" r="3.9" />
      <path d="m10.1 10.1 3.1 3.1" />
    </Frame>
  );
}

/** 设置：齿轮。主页面左下角的入口用它。 */
export function GearIcon() {
  return (
    <Frame>
      <circle cx="8" cy="8" r="2.4" />
      <path d="M8 2.2v1.6M8 12.2v1.6M2.2 8h1.6M12.2 8h1.6M3.9 3.9l1.1 1.1M11 11l1.1 1.1M12.1 3.9 11 5M5 11l-1.1 1.1" />
    </Frame>
  );
}
