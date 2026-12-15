在 Git Bash 中构建 Rust 注入载荷（宿主编译前必须先做）：

    bash payload/build.sh

等价命令（直接跑 cargo）：

    cargo build --profile release-inject -p shadebar-inject --target x86_64-pc-windows-msvc
    copy target\x86_64-pc-windows-msvc\release-inject\shadebar_inject.dll payload\build\ShadeBarTap.dll

产物：

    build/ShadeBarTap.dll   着色 + 隐藏标签载荷（crates/shadebar-app/build.rs 与
                            crates/barwright-app/build.rs 各自内嵌，两产品共用同一份）

载荷源码在 crates/shadebar-inject（Rust cdylib，运行时全 Rust）。
产物为 x64 + 静态 CRT，无需安装 VC++ 运行库。构建中间物已在 .gitignore 中排除。
