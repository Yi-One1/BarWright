// 随影 ShadeBar — 宿主 ⇄ 载荷 共享内存协议
//
// 宿主（Rust）与载荷（C++）必须严格保持同一二进制布局。
// 任何字段增删都必须同时提升 SHADEBAR_IPC_VERSION，并在宿主侧做版本校验。

#ifndef SHADEBAR_IPC_H
#define SHADEBAR_IPC_H

#include <windows.h>

#define SHADEBAR_IPC_NAME    L"Local\\ShadeBar.Ipc.v1"
#define SHADEBAR_IPC_MAGIC   0x53425231u   /* "SBR1" */
#define SHADEBAR_IPC_VERSION 1u

/* 扩展映射：主结构保持 80 字节不变，四态图标背景与图标边框放在这里。
 * 宿主在主结构 reserved[5] 写 SHADEBAR_IPC_PROTOCOL_V2 表示扩展有效；
 * 载荷据此判断新能力是否可用，旧宿主（不写标记）走原悬停逻辑。 */
#define SHADEBAR_IPC_EXT_NAME    L"Local\\ShadeBar.Ipc.ext.v2"
#define SHADEBAR_IPC_EXT_MAGIC   0x53425832u   /* "SBX2" */
#define SHADEBAR_IPC_EXT_VERSION 1u
#define SHADEBAR_IPC_PROTOCOL_V2 0x00020000u

#define SHADEBAR_STATUS_IDLE    0
#define SHADEBAR_STATUS_READY   1
#define SHADEBAR_STATUS_FAILED  2

#pragma pack(push, 4)
struct ShadeBarIpc {
    unsigned int magic;              /* 0  */
    unsigned int version;            /* 4  */
    volatile LONG seq;               /* 8    宿主每次下发 +1 */
    volatile LONG enabled;           /* 12   1=应用配色 0=还原 */
    /* shutdown: 1=还原并退出载荷（偏移 16）。
     * 不变量：任何写 shutdown=1 的一方必须先写 enabled=0（宿主 Ipc::shutdown()
     * 已按此顺序：enabled=0 → seq+1 → shutdown=1）。载荷据此区分正常退出与陈旧值：
     * 因正常退出必 enabled=0，故 enabled=1 && shutdown=1 只能是旧线程的陈旧值/竞态残留，
     * 载荷忽略之并清 shutdown=0（见 ShadeBarTap.cpp::IsStaleShutdown）。
     * 破坏此顺序会导致新宿主已接管、enabled=1 时旧 shutdown=1 使载荷永久待命、颜色不更新。 */
    volatile LONG shutdown;          /* 16   1=还原并退出载荷 */
    volatile LONG heartbeat;         /* 20   载荷每轮 +1（存活心跳） */
    volatile LONG status;            /* 24   载荷回报状态 */
    volatile LONG tapSeq;            /* 28   载荷已应用的 seq */
    unsigned int timeColor;          /* 32   0xAARRGGBB */
    unsigned int dateColor;          /* 36 */
    unsigned int trayGlyphColor;     /* 40 */
    unsigned int indicatorNormalColor;   /* 44 */
    unsigned int indicatorSelectedColor; /* 48 */
    /* reserved[0] = 元素掩码：bit0 时间 / bit1 日期 / bit2 托盘字形 / bit3 指示条 /
     *                bit4 图标背景·悬停。
     * 未置位的元素会被写回系统原色（不是清空），从而让设置开关即时生效。
     * reserved[1] = 载荷代际（后注入者 +1，旧副本退位）。
     * reserved[2] = HitTest 只读探针触发位：宿主写非 0 触发一次，载荷读取后立即清零。
     *              默认恒为 0；只用于冷开机取证，不参与染色。
     * reserved[3] = 隐藏任务栏标签（1=隐藏，0=显示）。
     *              由栏匠的「隐藏标签」开关写入；随影不写，恒为 0。
     *              与 enabled 无关：着色关着也能单独隐藏标签，所以载荷不能
     *              把它放在 `if (enabled)` 分支里处理。
     * reserved[4] = 图标背景·悬停色（0xAARRGGBB），透明度由宿主统一叠加。
     * reserved[5] = 协议标记：等于 SHADEBAR_IPC_PROTOCOL_V2 时，扩展映射有效，
     *               载荷按四态背景与图标边框处理；否则退回旧悬停逻辑。
     * reserved[6] = 载荷活跃计数（主循环每轮 +1，宿主注入前探测）。 */
    unsigned int reserved[7];        /* 52..79 */
};
#pragma pack(pop)

/* 扩展映射（64 字节）：四态图标背景与图标边框。
 * 所有颜色均为宿主算好的最终 0xAARRGGBB（背景透明度已叠加）。 */
#pragma pack(push, 4)
struct ShadeBarIpcExt {
    unsigned int magic;              /* 0   SHADEBAR_IPC_EXT_MAGIC */
    unsigned int version;            /* 4   SHADEBAR_IPC_EXT_VERSION */
    unsigned int defaultBg;          /* 8   图标背景·默认 */
    unsigned int selectedBg;         /* 12  图标背景·选中 */
    unsigned int attentionBg;        /* 16  图标背景·通知 */
    unsigned int borderHover;        /* 20  图标边框 · 悬停 */
    unsigned int borderSelected;     /* 24  图标边框 · 选中 */
    unsigned int flags;              /* 28  bit0 = 图标边框开关；bit1 = 图标背景总开关 */
    unsigned int reserved[8];        /* 32..63 */
};
#pragma pack(pop)

#endif /* SHADEBAR_IPC_H */
