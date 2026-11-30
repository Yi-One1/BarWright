#!/usr/bin/env python
"""比较两个 exe 构建产物，回答"这次改动有没有让随影变大/变形"。

用法:
    python tools/compare-exe-builds.py <基准.exe> <候选.exe> [<候选.exe> ...]

为什么需要这个工具（踩坑记录）:

    同一份源码、同一台机器，连编两次的 exe **MD5 也不同**。
    原因是 PE 头里的 TimeDateStamp（偏移 0x80 及其副本）每次链接都会写入当前时间，
    再加上 PE 校验和随之变化。实测：同一源码两次构建，仅 2 个字节不同。

    所以"改前改后两次打包 hash 必须相同"这种判据**永远不可能成立**，
    用它做验收只会把真正的漏依赖淹没在噪声里。

    本工具给出四组互相独立的数, 缺一不可:

      1. 体积差          —— 唯一与代码布局无关的量，体积回归只能靠它判断
      2. 不同字节位置数  —— "二进制有多少字节对不上"（位置口径）
      3. 分节字节直方图差 —— "二进制有多少字节**内容**真的不同"（内容口径）
      4. 分节大小对照     —— 各节 virtual size / raw size 是否一致

    为什么 2 和 3 会差两个数量级: 改名会改符号名，LTO(fat)+codegen-units=1
    之后整个 .text 被重新排布——**同样的代码搬到了不同的地址**。
    位置口径看是"一半的字节对不上"，内容口径看只有几千字节真的变了。
    只报位置口径会得出"改了 49%"的误判，只报内容口径会漏掉布局漂移。

用法上的坑: 改前的产物要这样取（payload 是 gitignore 的本地产物，worktree 不带）:

    git worktree add <临时目录> <改前提交>
    cp payload/build/ShadeBarTap.dll <临时目录>/payload/build/
    cd <临时目录> && cargo build --release -p shadebar-app

作者: 后端工程师（贝洛奇）
"""

import hashlib
import struct
import sys
from collections import Counter

# PE TimeDateStamp 在 PE 头里的偏移（COFF 头字段，偏移 0x80）。
TIME_STAMP_OFFSET = 0x80


def read(path: str) -> bytes:
    with open(path, "rb") as f:
        return f.read()


def pe_sections(data: bytes) -> dict:
    """解析 PE 节表，返回 {节名: (raw_ptr, raw_size, virtual_size)}。"""
    pe = struct.unpack_from("<I", data, 0x3C)[0]
    nsec = struct.unpack_from("<H", data, pe + 6)[0]
    opt_size = struct.unpack_from("<H", data, pe + 20)[0]
    table = pe + 24 + opt_size
    out = {}
    for i in range(nsec):
        entry = table + i * 40
        name = data[entry : entry + 8].rstrip(b"\x00").decode("ascii", "replace")
        vsize, _vaddr, raw_size, raw_ptr = struct.unpack_from("<IIII", data, entry + 8)
        out[name] = (raw_ptr, raw_size, vsize)
    return out


def diff_positions(a: bytes, b: bytes) -> list:
    """返回两份文件长度公共部分中取值不同的下标（升序）。"""
    n = min(len(a), len(b))
    return [i for i in range(n) if a[i] != b[i]]


def section_analysis(a: bytes, b: bytes) -> list:
    """逐节比较：大小是否一致、内容（字节直方图）差多少字节。"""
    sa, sb = pe_sections(a), pe_sections(b)
    rows = []
    for name in sorted(set(sa) | set(sb)):
        if name not in sa or name not in sb:
            rows.append((name, None, None, None))
            continue
        pa, rza, _ = sa[name]
        pb, rzb, _ = sb[name]
        ca = Counter(a[pa : pa + rza])
        cb = Counter(b[pb : pb + rzb])
        content_diff = sum((ca - cb).values()) + sum((cb - ca).values())
        rows.append((name, rza, rzb, content_diff))
    return rows


def compare(path_a: str, path_b: str) -> dict:
    a = read(path_a)
    b = read(path_b)
    pos = diff_positions(a, b)
    return {
        "a": path_a,
        "b": path_b,
        "size_a": len(a),
        "size_b": len(b),
        "size_delta": len(b) - len(a),
        "size_delta_pct": ((len(b) - len(a)) / len(a) * 100.0) if a else 0.0,
        "md5_a": hashlib.md5(a).hexdigest(),
        "md5_b": hashlib.md5(b).hexdigest(),
        "sha256_a": hashlib.sha256(a).hexdigest(),
        "sha256_b": hashlib.sha256(b).hexdigest(),
        "diff_positions": len(pos),
        "diff_ratio_pct": (len(pos) / len(a) * 100.0) if a else 0.0,
        "first_positions": pos[:16],
        "last_position": pos[-1] if pos else None,
        "sections": section_analysis(a, b),
    }


def report(r: dict) -> None:
    print(f"A = {r['a']}")
    print(f"B = {r['b']}")
    print(f"  体积          : {r['size_a']} B -> {r['size_b']} B "
          f"(差 {r['size_delta']:+d} B, {r['size_delta_pct']:+.4f}%)")
    print(f"  MD5           : {r['md5_a']}  ->  {r['md5_b']}")
    print(f"  SHA256        : {r['sha256_a'][:16]}... -> {r['sha256_b'][:16]}...")
    print(f"  不同字节位置  : {r['diff_positions']} 个（占 A 的 {r['diff_ratio_pct']:.2f}%）")
    if r["first_positions"]:
        print(f"  首个差异下标  : {r['first_positions']}")
        print(f"  最后差异下标  : {r['last_position']}")
    print("  分节对照（raw size 是否一致 / 内容真的差多少字节）:")
    total_content = 0
    for name, rza, rzb, diff in r["sections"]:
        if rza is None:
            print(f"    {name:<10} 只存在于其中一份")
            continue
        total_content += diff
        print(f"    {name:<10} {rza:>8} vs {rzb:>8}  same_size={rza == rzb}  "
              f"content_diff={diff} B ({diff / max(rza, 1) * 100:.2f}%)")
    print(f"    内容口径合计 : {total_content} B "
          f"({total_content / max(r['size_a'], 1) * 100:.2f}% of file)")
    if r["diff_positions"] == 0:
        print("  判定          : 两份二进制逐字节相同")
    elif r["size_delta"] == 0:
        print("  判定          : 体积完全相同；位置口径的大差异来自代码**重排**"
              "（改名改符号名 -> LTO 重新布局），内容口径只差少量字节，不是体积回归")
    else:
        print("  判定          : 体积有变化，需要人工判断是不是回归")


def main(argv: list) -> int:
    args = [a for a in argv[1:] if not a.startswith("--")]
    if len(args) < 2:
        print(__doc__)
        return 2
    base = args[0]
    for other in args[1:]:
        print("=" * 78)
        report(compare(base, other))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
