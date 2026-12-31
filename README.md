# 单词簿 · LexLedger

**离线使用的表格式英语单词簿。** 导入自己的词书，按章节浏览，直接在表格里写助记。开始背诵后，中文释义和助记会被遮住。按 `Q` 或 `E` 自测，答案随即揭开，单词簿记录这次判断并安排复习。

**Windows / Android 预览版 · 独立 Rust 核心 · [PolyForm Noncommercial 1.0.0](LICENSE)**

Windows 与 Android 手机、平板共用 [Rust 核心](crates/lexledger-core)。发布版 v0.1.7 提供正序背诵、乱序背诵、快速刷词、实时同步和定时备份。浏览器入口只用于界面开发。

## 第一次使用

Windows 10/11 x64 用户可从 [GitHub Releases](https://github.com/huabuyu233/LexLedger/releases) 获取 `LexLedger_0.1.7_x64-setup.exe` 安装程序；已有便携版时，双击 `单词簿.exe` 并保留同目录的 `portable.flag`。Android 8.0 及以上 64 位 ARM 手机和平板使用同一个 APK：`LexLedger_0.1.7_android.apk`（正式发布签名，可直接覆盖升级 v0.1.6），无需单独的平板安装包。从仓库获取源码的用户请先按[构建说明](#从源码构建)生成程序。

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

Windows 的「学习设置」和 Android 的「设置与同步 → 学习偏好」都有「外观」选项，可选跟随系统、浅色或深色，选择在本机即时生效。Windows 侧栏还可以一键切换明暗。

打开「学习设置」可以切换美式和英式音标，默认为美式。试着切换后再看 `water`，词表与背诵页会同时更新。点击一行的打卡历史可对照两种音标、词书原音标和下次复习日期。

### 使用自己的发音库

1. 在自己的坚果云、OneDrive 应用文件夹、WebDAV 或 SFTP 服务器上创建「单词发音」目录，放入 [Wiktionary 英语发音库](https://huggingface.co/datasets/Reza2kn/wiktionary-ipa-audio-en) 的 `wiktionary-ipa-audio-en/` 文件夹。若有与本版索引配套的 B 版美式女声音频包，将 `us-b-v1/` 放在同一级。两个包各自保留 `audio/` 下的原始文件名和子目录。安装包和 GitHub 发行页只提供匹配索引，不含 MP3。
2. 在「学习设置」添加文件服务器。在「单词发音」选择已保存的服务器，浏览或粘贴「单词发音」目录并保存。坚果云、OneDrive 和 WebDAV 使用相对路径，SFTP 使用绝对路径。已保存的 `wiktionary-ipa-audio-en` 路径可继续使用，软件会在同级查找补充包。
3. 正序背诵、乱序背诵、快速刷词进入下一词时自动播放，点击当前单词可以重播。按内置词条和所选口音播放，每个词最多一条美式、一条英式录音。音标只供显示，多音词也固定播放该口音选定的一条。缺少所选口音或无法下载时跳过，不切换口音。

两个包齐备时，美式覆盖 198,853 个内置词条，其中真人录音 13,092 条，Kokoro 合成女声补充 185,761 条。英式保留 9,855 条真人录音。覆盖数按词形统计，合成读音未经逐条人工审听。只有原始库时，仅播放其中已匹配的录音。

优先读取本机已校验的录音。首次访问会从所选服务器读取原始 MP3 并校验 SHA-256，按学习顺序预取后续最多 20 个词。退出学习停止预取，已缓存的录音保留在本机 `pronunciation-cache`，不计入同步和备份。录音请求仅发送文件路径，服务器可从访问记录推断学习内容。建议使用 HTTPS 或 SFTP。更换设备时需重新配置服务器。

## 导入自己的词书

Windows 与 Android 导入都会统一转成 LexLedger 词书，日常学习无需保留原文件。Windows 可在「学习设置 → 导出当前词书」获取 UTF-8 编码的 `.lexledger.json` 文件。它与同步使用同一种 JSON 结构，包含原书词条、章节、原始释义和音标。助记、个人释义、星标、Anki 历史和打卡记录独立保存。导出当前用户数据副本会包含个人数据，请勿当作词书分享。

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
- Windows 音标依次取自本书明确标注的所选口音、本书未分类音标、离线词库的相应口音和基础词库。表格里的「估」表示规则推算，「原」表示词书提供的未分类音标。词库覆盖和转写准确性有限。

## 学习与复习

Windows 和 Android 词书页把「正序背诵」「乱序背诵」「快速刷词」放在同一组选项中。切换只改变选中项，点击右上角「开始背诵」才进入所选模式。前两项分别显示待复习数，快速刷词显示「不计复习」，没有待复习词时也能使用。

**快速刷词**按词书顺序跳过已斩词，自动保存位置，不计入打卡或复习排期。Windows 用左右方向键换词、空格展开或收起释义、Esc 退出。Android 向左滑动前进，向右滑动回看，点「查看释义」揭晓。两端都可以从头开始。

- **正序背诵**：按到期词、待回炉词和新词的正序安排学习，推进正序 FSRS 排期。
- **乱序背诵**：只考正序中已毕业（正序 FSRS 排期达到 7 天及以上）且未斩的单词，顺序随机。乱序拥有独立的排期、打卡与回炉，不影响正序进度。
- 默认凌晨 4 点换日，可在设置中调整。未作答的词不计入进度。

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

Windows 最近六次作答可以点击结果改判；Android 手机可向左滑动回看本轮已背的单词并改对/改错。答错后，单词会隔三个词回炉一次。剩余不足三个词时排在末尾。回炉只记练习结果，主线打卡才推进 FSRS 排期。换书或退出即结束本轮，下次按已保存的进度重新排队。

| 数据 | 生效范围 |
| --- | --- |
| 进度、复习排期、打卡历史、星标 | 按词书独立保存 |
| 手动释义、私人助记、已斩状态 | 跨词书共享，后续导入也生效 |

**「斩」会让所有词书跳过这个词。** 在「已斩」里复活后，各书的记忆曲线都会重置，历史打卡仍保留。

### Android 客户端

`android/` 是原生 Kotlin + Jetpack Compose 客户端，通过 UniFFI 绑定调用同一 Rust 核心。手机使用单词卡背诵：未揭晓时释义和助记以遮罩隐藏，初始只有「错误 / 正确」两个按钮；选择任一答案后立即揭晓释义和助记并停留在当前词，右侧按钮变为「下一词」，左侧按当前记录显示「错误」或「改对」，可看完解释后改判，再按「下一词」继续；向左滑动可回看本轮已背的单词，回看时左侧按情况显示「改对 / 改错」，右侧固定为「下一词」。改写释义和助记放在已揭晓卡片内。平板横屏使用六列表格，当前学习行高亮并自动滚动跟随；平板竖屏只显示横屏提示，旋转时由 ViewModel 保留当前背诵会话。手机与平板词书页都提供「正序背诵 / 乱序背诵」模式选择及各自待复习数。首次启动可从系统文件选择器导入词书，支持 TXT、CSV、TSV、XLSX、JSON 和 Anki APKG；侧边菜单支持删除当前词书和重学整个词书（清除该书学习进度、排期、打卡、星标和快速浏览断点，保留共享助记、个人释义与已斩状态）。释义、助记、星标、斩词、用户档案与同步记录使用应用私有 SQLite，并与 Windows 共用核心同步协议。

## 本地数据与备份

预览安装版默认使用 `%LOCALAPPDATA%\app.lexledger.preview`。首次运行从空书架开始。试用旧版数据时，请关闭旧程序，复制学习数据目录，再从「学习设置 → 学习数据目录 → 打开已有数据」打开副本。升级会备份旧库，并禁止旧版程序继续向升级后的库写入。

「学习设置 → 用户档案与同步」可新建或切换档案。主用户使用 `user_data.db`，其他用户位于 `user_data.db.profiles`，备份时需一并复制。每次启动默认进入主用户。所有档案共用只读的 `base_lexicon.db`。本地档案仅用于分开管理数据，不带访问密码。

### 云同步

请尽量一次只在一台设备上学习，换设备前先同步。先在设置中添加并命名文件服务器，再选择用途。添加连接不会自动开启同步。

**v0.1.7 新增坚果云和 OneDrive 个人版**。在 Windows 或 Android 打开「设置 → 文件服务器 → 添加文件服务器」。保存后，分别到「实时同步」「定时备份」「单词发音」选择已保存的服务器和目录。添加网盘不会替换已有选择，也不会自动上传本地文件。

- **坚果云**。填写服务器名称、注册邮箱和应用密码。登录坚果云网页版，进入「账户信息 → 安全选项 → 第三方应用管理」，为单词簿生成专用密码。服务地址已预填，无需填写网页登录密码。[坚果云第三方应用说明](https://help.jianguoyun.com/?p=2064)
- **OneDrive 个人版**。填写名称，点击「登录 Microsoft 账号」，在微软页面输入本次显示的登录码，授权后返回保存。只访问[单词簿的应用文件夹](https://learn.microsoft.com/zh-cn/graph/onedrive-sharepoint-appfolder)，已有发音库需先放入该文件夹下。Windows 和 Android 共用单词簿的应用注册，普通用户只需登录自己的账号。请勿将登录码发给他人。

**目录与同步规则**

- WebDAV 填服务根地址和相对目录。SFTP 使用绝对路径，Windows 也可选择本机 SSH 配置。目录可浏览、新建或粘贴。同步和备份的目录留空时，首次使用会自动创建 `单词簿/同步` 和 `单词簿/备份`。坚果云从网盘根目录开始，OneDrive 从单词簿的应用文件夹开始，WebDAV 从服务根目录开始，SFTP 从登录主目录开始。单词发音需另选已有音频库的目录。
- 实时同步只选一台服务器，所有词书共用。启动后立即在后台静默检查，之后约每 30 秒检查一次。已确认的目录自动同步无冲突改动。首次上传若仍待确认，请在设置中点「立即检查」。背诵时推迟接收，遇到冲突时可以选择保留本地、云端或暂不同步。
- 定时备份可选多个服务器。各自保存完整的 SQLite 压缩副本（.db.gz），仅清理本机登记的过期备份。可解压为数据库后离线核验。应用下次运行时补做已到期的备份。
- Windows 使用 DPAPI，Android 使用 Android Keystore 加密保存连接。服务端可读取同步内容。应用退出或被系统挂起时不会定时同步。详见[同步协议及限制](crates/lexledger-core/README.md#增量同步)。

| 运行方式 | 存储位置 |
| --- | --- |
| Windows 安装版（默认） | `%LOCALAPPDATA%\app.lexledger.desktop\user_data.db` |
| Windows 便携版（默认） | 程序同目录的 `data/user_data.db` |
| Android | 应用私有目录 `filesDir/lexledger-user.db`（卸载应用会清除） |
| 浏览器版 | 当前浏览器和站点的 IndexedDB |

桌面版在「学习设置 → 学习数据目录」中可选择本地目录。「迁移当前数据」复制数据库并保留原目录，目标已有数据库时拒绝覆盖。「打开已有数据」可切换至包含 `user_data.db` 的旧目录，例如从便携版切换到安装版。切换后重新加载应用，旧数据完整保留。安装版也兼容此前保存在 `%APPDATA%\app.lexledger.desktop` 的数据。请避免同时启动多个使用同一数据库的实例。

备份前请完全退出桌面程序，一起复制 `user_data.db` 和同目录下存在的 `user_data.db-wal`、`user_data.db-shm`。设置中可以导出 JSON 数据副本，目前没有 JSON 一键恢复功能。浏览器数据与桌面数据独立。

**不要把日常使用的整个 `release/` 目录发给别人。** 首次运行后其中会包含个人数据库和 WebView2 用户资料。分享程序时请从干净的构建目录取文件，并遵守下方许可要求。

## 从源码构建

Windows 环境使用 PowerShell 7、Node.js 22.23（含 npm）、Rust MSVC 工具链、Visual Studio C++ 构建工具和 Windows SDK。桌面运行需 WebView2，界面自动化测试需 Edge。首次安装依赖和编译时需要联网。

源码默认使用单词簿的公开 OneDrive 客户端 ID。独立发行的分支可在 Microsoft Entra 目录中[注册自己的应用](https://learn.microsoft.com/zh-cn/entra/identity-platform/quickstart-register-app)，选择「仅个人 Microsoft 帐户」，在「身份验证」启用「允许公共客户端流」。使用设备代码登录，无需重定向 URI 或客户端密钥。配置 Microsoft Graph 委托权限 `Files.ReadWrite.AppFolder` 与 `offline_access`。如需覆盖默认值，在编译 Windows 程序和 Android 两个 ABI 的 Rust 库前设置同一个公开 ID，例如 `$env:LEXLEDGER_ONEDRIVE_CLIENT_ID = '<客户端 ID>'`。变更后须重新编译原生库，仅重打包前端或重跑 Gradle 不会更新该值。不同应用注册对应不同的 OneDrive 应用文件夹。

在仓库根目录执行以下命令生成便携版。

```powershell
pwsh -NoProfile -File ./dev.ps1 setup
# 独立预览安装包，输出到 release/preview
pwsh -NoProfile -File ./dev.ps1 preview
# 常规安装版
pwsh -NoProfile -File ./dev.ps1 installer
# 如需便携版
pwsh -NoProfile -File ./dev.ps1 release
```

安装包输出为 `release/LexLedger_0.1.7_x64-setup.exe`（NSIS）。便携版输出为 `release/单词簿.exe`，保留已有的 `release/data/`。构建便携版前请关闭正在运行的同路径程序。安装程序按当前 Windows 用户安装，支持选择安装目录。

Android 客户端在 `android/`，使用 Android Studio 或 Gradle 构建；需要先生成 UniFFI Kotlin 绑定与 `arm64-v8a`、`x86_64` 两个 ABI 的 `liblexledger_bindings.so`，分别放入 `.local/android/generated` 和 `.local/android/jniLibs`。最低 API 26，仅包含 64 位 ABI。发布包需要签名证书；Gradle 从环境变量 `LEXLEDGER_KEYSTORE_PATH`、`LEXLEDGER_KEY_ALIAS`、`LEXLEDGER_KEYSTORE_PASSWORD`、`LEXLEDGER_KEY_PASSWORD` 读取发布签名配置，证书和密码不提交到仓库。未配置发布签名时生成的是调试签名或未签名包，不应作为正式发布包分发。

只开发前端时，完成 `setup` 后执行 `pwsh -NoProfile -File ./dev.ps1 dev`。浏览器单文件构建使用 `pwsh -NoProfile -File ./dev.ps1 web`，输出到 `dist/index.html`。

脚本将 npm 缓存、Cargo 依赖和编译产物、临时文件放在项目的 `.local/`，前端依赖放在 `node_modules/`。常规构建直接使用仓库中的压缩词库，无需 Python 或重新下载原始词典。

### 验证

```powershell
pwsh -NoProfile -File ./dev.ps1 test
pwsh -NoProfile -File ./dev.ps1 cargo test --manifest-path crates/lexledger-core/Cargo.toml --locked
pwsh -NoProfile -File ./dev.ps1 cargo test --manifest-path src-tauri/Cargo.toml --locked
# 前两项需先构建 dist，桌面测试需便携版或设置 LEXLEDGER_TEST_EXE
pwsh -NoProfile -File ./dev.ps1 node scripts/ui-smoke.mjs
pwsh -NoProfile -File ./dev.ps1 node scripts/study-smoke.mjs
pwsh -NoProfile -File ./dev.ps1 node scripts/desktop-smoke.mjs
```

临时文件与验收截图放入 `.local/tmp/`，本机交接文档统一放入 `.local/handoff/`。桌面测试在 `.local/tmp/` 生成独立副本，通过临时本机调试端口验证窗口关闭和重启后的数据。可选的 `python -B scripts/audit-lexicons.py` 用于只读检查离线词库。

### 代码结构

| 路径 | 职责 |
| --- | --- |
| [src/main.tsx](src/main.tsx) | Windows React 词表、背诵和设置界面 |
| [src/apiClient.ts](src/apiClient.ts) | 前端调用入口 |
| [crates/lexledger-core](crates/lexledger-core) | 所有平台共用的 Rust 核心：词书、词典、SQLite 双库、学习排期、档案与同步 |
| [crates/lexledger-bindings](crates/lexledger-bindings) | Rust 核心的 UniFFI 绑定，Android 通过 `liblexledger_bindings.so` 调用 |
| [src/desktopLedger.ts](src/desktopLedger.ts) | Windows 界面缓存与 Rust 接口调用 |
| [android](android) | 原生 Android Kotlin + Jetpack Compose 客户端（手机/平板共用） |
| [src/core](src/core) 与 [src/importers.ts](src/importers.ts) | 浏览器开发预览使用的 TypeScript 逻辑，不参与 Windows/Android 正式使用 |
| [src/storage.ts](src/storage.ts) | 数据目录调用及浏览器预览的 IndexedDB 存储 |
| [src-tauri/src](src-tauri/src) | Windows 桌面窗口、IPC、学习数据目录切换与 Rust 核心接入 |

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
