# 单词簿 · LexLedger

**离线使用的表格式英语单词簿。** 导入自己的词书，按章节浏览，直接在表格里写助记。开始背诵后，中文释义和助记会被遮住。按 `Q` 或 `E` 自测，答案随即揭开，单词簿记录这次判断并安排复习。

**v0.1.1 · Windows 安装版 / 便携版 / 浏览器版 · [PolyForm Noncommercial 1.0.0](LICENSE)**

## 第一次使用

Windows 10/11 x64 用户可从 [GitHub Releases](https://github.com/huabuyu233/LexLedger/releases) 获取 `LexLedger_0.1.1_x64-setup.exe` 安装程序。已有便携版时，双击 `单词簿.exe` 并保留同目录的 `portable.flag`。从仓库获取源码的用户请先按[构建说明](#从源码构建)生成程序。

首次打开时书架为空。可以把下面几行粘贴到「粘贴词表」，确认预览后点击「新建词书」。

```text
# Unit 01
water
apple
take off

# Unit 02
schedule
tomato
```

打开「学习设置」可以切换美式和英式音标，默认为美式。试着切换后再看 `water`，词表与背诵页会同时更新。点击一行的打卡历史可对照两种音标、词书原音标和下次复习日期。当前版本只显示音标，没有音频播放。

## 导入自己的词书

| 来源 | 识别规则 |
| --- | --- |
| TXT | UTF-8，每行一个单词或短语。单独一行 `# 章节名` 可分章 |
| CSV、TSV、带制表符的 TXT | CSV 使用逗号，TSV 和多列 TXT 使用真正的 Tab。推荐提供表头 |
| Excel | 读取 `.xlsx` 的首个工作表，也可从表格中复制后直接粘贴 |
| 粘贴 | 支持逐行文本、带制表符的表格和 JSON |
| JSON | 支持字符串数组、对象数组，以及包含 `words` 或 `entries` 数组的对象 |
| Anki APKG | 只提取文字，忽略音频和图片。复习时间可选导入，仅供查阅。特殊模板及填空卡可能被跳过 |

表格中只有「单词」必填。没有表头时建议依次排列「单词、释义、音标、助记、章节」。要同时提供两种音标，请用带表头的表格，增加「美式音标」和「英式音标」两列。JSON 也支持 `us` 和 `uk` 字段。

```json
{
  "words": [
    {"word": "water", "meaning": "水", "us": "/ˈwɔtɚ/", "uk": "/ˈwɔːtə/", "unit": "Unit 01"},
    {"word": "take off", "meaning": "起飞、脱下", "note": "结合上下文区分", "unit": "Unit 01"}
  ]
}
```

- 每次导入都新建一本词书。同名重导保留原书及其进度。
- 同书内跨章节去重，保留首次出现的位置，合并不同释义。匹配区分大小写，忽略首尾空白，连续空白合并。未分章时每 80 词一组。
- 没有释义的词也能参加背诵。手动释义优先，其次为本书释义，再由本机词库补充。清空手动释义可恢复原义。
- 音标依次取自本书明确标注的所选口音、离线词库的相应口音、本书未分类音标和基础词库。表格里的「估」表示规则推算，「原」表示词书提供的未分类音标。词库覆盖和转写准确性有限。

## 学习与复习

「开始背诵」按当前整本书安排任务。先复习到期词，再接续待回炉的词和新词。默认凌晨 4 点换日，可在设置中调整。未作答的词不计入进度。

进入背诵后，章节目录默认收起。高亮行先往下移动，到达表格约 60% 的高度后，每次作答滚动一行。跨章时在首词上方显示章节号和名称。可以滚动回看本轮记录，也可以展开目录跳到本轮包含的章节，点「回到当前」继续。表格仅渲染可见行和附近的少量行。

「学习设置 → 界面动效」默认开启，也可以选择跟随系统或关闭。

在「学习设置 → 背诵快捷键」中点击操作，再按一个字母或数字即可改键，已占用的键会互换。背诵时也可点「快捷键」直接设置。右上角的「退出背诵」随时可用。

| 默认按键 | 操作 |
| --- | --- |
| `Q` | 忘了 |
| `W` | 把刚答对的上一词改成忘了。如果上一词已经答错，按键无效 |
| `E` | 记得 |
| `S` | 切换当前词的星标 |
| `N` | 编辑上一词的助记 |
| `Ctrl + Enter` | 结束编辑 |
| `Esc` | 退出编辑、关闭对话框或结束背诵 |

最近六次作答可以点击结果改判。答错后，单词会隔三个词回炉一次。剩余不足三个词时排在末尾。回炉只记练习结果，主线打卡才推进 FSRS 排期。换书或退出即结束本轮，下次按已保存的进度重新排队。

| 数据 | 生效范围 |
| --- | --- |
| 进度、复习排期、打卡历史、星标 | 按词书独立保存 |
| 手动释义、私人助记、已斩状态 | 跨词书共享，后续导入也生效 |

**「斩」会让所有词书跳过这个词。** 在「已斩」里复活后，各书的记忆曲线都会重置，历史打卡仍保留。

## 本地数据与备份

| 运行方式 | 存储位置 |
| --- | --- |
| Windows 安装版（默认） | `%LOCALAPPDATA%\app.lexledger.desktop\user_data.db` |
| Windows 便携版（默认） | 程序同目录的 `data/user_data.db` |
| 浏览器版 | 当前浏览器和站点的 IndexedDB |

桌面版在「学习设置 → 学习数据目录」中可选择本地目录。「迁移当前数据」复制数据库并保留原目录，目标已有数据库时拒绝覆盖。「打开已有数据」可切换至包含 `user_data.db` 的旧目录，例如从便携版切换到安装版。切换后重新加载应用，旧数据完整保留。安装版也兼容此前保存在 `%APPDATA%\app.lexledger.desktop` 的数据。请避免同时启动多个使用同一数据库的实例。

备份前请完全退出桌面程序，一起复制 `user_data.db` 和同目录下存在的 `user_data.db-wal`、`user_data.db-shm`。设置中可以导出 JSON 数据副本，目前没有 JSON 一键恢复功能。浏览器数据与桌面数据独立。

**不要把日常使用的整个 `release/` 目录发给别人。** 首次运行后其中会包含个人数据库和 WebView2 用户资料。分享程序时请从干净的构建目录取文件，并遵守下方许可要求。

## 从源码构建

Windows 环境使用 PowerShell 7、Node.js 22.23（含 npm）、Rust MSVC 工具链、Visual Studio C++ 构建工具和 Windows SDK。桌面运行需 WebView2，界面自动化测试需 Edge。首次安装依赖和编译时需要联网。

在仓库根目录执行以下命令生成便携版。

```powershell
pwsh -NoProfile -File ./dev.ps1 setup
pwsh -NoProfile -File ./dev.ps1 installer
# 如需便携版
pwsh -NoProfile -File ./dev.ps1 release
```

安装包输出为 `release/LexLedger_0.1.1_x64-setup.exe`（NSIS）。便携版输出为 `release/单词簿.exe`，保留已有的 `release/data/`。构建便携版前请关闭正在运行的同路径程序。安装程序按当前 Windows 用户安装，支持选择安装目录。

只开发前端时，完成 `setup` 后执行 `pwsh -NoProfile -File ./dev.ps1 dev`。浏览器单文件构建使用 `pwsh -NoProfile -File ./dev.ps1 web`，输出到 `dist/index.html`。

脚本将 npm 缓存、Cargo 依赖和编译产物、临时文件放在项目的 `.local/`，前端依赖放在 `node_modules/`。常规构建直接使用仓库中的压缩词库，无需 Python 或重新下载原始词典。

### 验证

```powershell
pwsh -NoProfile -File ./dev.ps1 test
pwsh -NoProfile -File ./dev.ps1 cargo test --manifest-path src-tauri/Cargo.toml --locked
# 以下两项需要先完成 release 构建
pwsh -NoProfile -File ./dev.ps1 node scripts/ui-smoke.mjs
pwsh -NoProfile -File ./dev.ps1 node scripts/study-smoke.mjs
pwsh -NoProfile -File ./dev.ps1 node scripts/desktop-smoke.mjs
```

桌面测试在 `.local/` 生成独立副本，通过临时本机调试端口验证窗口关闭和重启后的数据。可选的 `python -B scripts/audit-lexicons.py` 用于只读检查离线词库。

### 代码结构

| 路径 | 职责 |
| --- | --- |
| [src/main.tsx](src/main.tsx) | React 词表、背诵和设置界面 |
| [src/apiClient.ts](src/apiClient.ts) | 前端调用入口 |
| [src/core](src/core) | 词条归一化、词典查询、学习状态及 FSRS 调度 |
| [src/importers.ts](src/importers.ts) | 本地词书文件解析 |
| [src/storage.ts](src/storage.ts) | Tauri IPC 和 IndexedDB 存储适配 |
| [src-tauri/src](src-tauri/src) | 桌面窗口、SQLite 事务和写入版本检查 |

## 使用许可与商业授权

Copyright © 2026 huabuyu233

LexLedger 的原创代码和文档采用 [PolyForm Noncommercial License 1.0.0](LICENSE)（SPDX 标识符 `PolyForm-Noncommercial-1.0.0`）。仓库访问权限单独管理。以下是使用说明，具体条款以[许可原文](https://polyformproject.org/licenses/noncommercial/1.0.0.txt)为准。

- **个人与非商业用途**可以在许可范围内使用、构建、复制和修改软件，例如自学英语、研究代码或开展非商业实验。
- **特定机构的使用**另有明确许可。慈善组织、教育机构、公共研究机构、公共安全或卫生组织、环保组织及政府机构的使用均属于许可用途，不受其资金来源或由资助产生的义务影响。
- **分发副本**时，须向接收者提供许可全文或许可原文网址，并一并传递许可方提供的所有以 `Required Notice:` 开头的纯文本声明。
- **商业授权**由权利人另行提供。若计划将软件用于许可范围之外的商业产品、付费托管或其他商业服务，请在使用前联系 [@huabuyu233](https://github.com/huabuyu233) 取得授权。权利人保留自行商业化和另行许可的权利。

### 第三方材料与用户数据

第三方依赖和数据适用各自的许可。详见[词库来源及改编说明](lexicons/NOTICE.txt)、[CMUdict 条款](lexicons/LICENSE-CMUdict.txt)、[MFA 的 CC BY 4.0](lexicons/LICENSE-MFA.txt) 和[中文维基词典改编数据的 CC BY-SA 4.0](lexicons/LICENSE-Wiktionary.txt)。项目的非商业限制不适用于这些独立授权的材料。

自行导入的词书及个人学习数据不随项目分发。请仅导入和分享你有权使用的内容。
