在 Git Bash 中构建注入载荷（宿主编译前必须先做）：

    cd payload && bash build.sh

产物：

    build/ShadeBarTap.dll   随影着色载荷（crates/shadebar-app/build.rs 内嵌）
    build/GlomTap.dll       栏匠隐藏标签载荷（crates/barwright-app/build.rs 内嵌）

两个 DLL 均为 x64 + 静态 CRT，无需安装 VC++ 运行库。构建中间物已在 .gitignore 中排除。
