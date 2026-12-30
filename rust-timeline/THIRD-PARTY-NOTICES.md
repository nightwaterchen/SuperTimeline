# 第三方声明

本项目原创代码采用 GPL-3.0-only。第三方材料沿用各自许可。

## 界面字体

Noto Sans SC © 2014–2021 Adobe，以 SIL Open Font License 1.1 发布。由可变字体导出 Regular 和 Bold，去掉未使用的排版表并调整行高。[字体许可](assets/fonts/OFL.txt)随包提供。eframe、egui 和 epaint 的附带字体另见发行包内的第三方材料。

## 演示图

克利夫兰艺术博物馆（The Cleveland Museum of Art）开放馆藏提供 85 张带 CC0 标记的图像。见[馆方政策](https://www.clevelandart.org/open-access)、[作品及原图链接](fixtures/photos/README.md)和[单件记录](fixtures/photos/sources.json)。博物馆未参与本软件的开发。

## Rust 依赖

桌面端使用 eframe、egui、image、rfd，规划助手和后端使用 rmcp、tokio、ureq、feed-rs、sha2、uuid、chrono、serde、serde_json 和 windows 等。版本和校验值见 Cargo.lock。

Windows 压缩包的 `licenses/dependencies.json` 列出锁定的第三方包和对应材料，`licenses/packages/` 收录随包取得的许可、版权和声明，也包括其他目标平台的依赖。非 Windows 依赖 dispatch 0.2.0 的材料中仅查到作者和 MIT 许可标记，随附的是 MIT 标准文本，详情见索引。
