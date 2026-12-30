# LexLedger Core

跨平台学习逻辑、词书导入、FSRS 调度和 SQLite 存储。Rust 入口为 `service::Core::open(user_db, lexicon_db)`，通过 `call_json` 交换 JSON。用户库与只读内置词库使用不同路径，首次打开时创建词库。桌面和移动端的原生绑定负责传递字符串及管理 Core 生命周期。

## 离线发音索引

在仓库根目录执行以下命令。构建器只读本地的 Reza2kn/wiktionary-ipa-audio-en 数据集和内置词库，用临时文件构建并校验索引，成功后再替换旧索引。准备数据时保留原始 `metadata.jsonl` 和 `audio/` 目录结构。导出时还需将 B 版生成器的完整 `index.sqlite` 放到 `单词发音/us-b-v1/`。仓库已包含两个运行时索引，正常编译无需重新生成，也无需下载录音。原始数据集和 SQLite 不随代码提交。

```powershell
cargo run --locked --manifest-path crates/lexledger-core/Cargo.toml --example index_audio -- "单词发音/wiktionary-ipa-audio-en" "单词发音/发音索引.sqlite"
python scripts/build-pronunciation-index.py
cargo test --locked --manifest-path crates/lexledger-core/Cargo.toml --example index_audio -- --include-ignored
```

- `words` 收录三个内置来源的词形并集，保留大小写，沿用 `stable_id("global-word", key)`。不同词书的学习记录仍按原有的 membership ID 分开。
- `audio` 以文件内容的 SHA-256 小写十六进制值生成 `stable_id("audio-sha256", hash)`，相同内容共用 UUID。`files` 保存原文件相对路径与来源链接。移动整个目录无需重建索引，改动单个文件名需更新路径。
- v2 的 `recordings` 以单词 UUID 和口音为主键，每词每种口音最多一个文件。只看录音的英美口音标签，标签为空才识别原始文件名中的 `En-us-`、`En-uk-` 前缀。优先原拼写。仅首字母大写且原词未收录时尝试小写词条。相同拼写优先通用口音，其次地区口音、文件名推断，优先级相同按相对路径排序。音标和词性不参与选择。
- `audio::AudioIndex::open` 只读打开 v2 索引。`by_id(id, accent)` 和 `lookup(word, accent)` 仅返回所选口音（`us` 或 `uk`）的录音。缺失返回 `None`。旧版构建库需要先用上方命令重新生成。
- 导出脚本同时生成 `单词发音/索引报告/` 下的录音匹配明细、美式缺口和英式缺口 CSV。缺口按内置词条逐口音统计，包含没有音标的词条，并非经人工审校的合成任务。

客户端的真人录音使用 `lexicons/pronunciation.tsv.gz`，不加载构建时的 SQLite。每行依次包含词形 UUID、口音、录音 UUID、原始相对路径、SHA-256 和字节数。Windows 和 Android 的原生库都需在生成索引后重新编译。匹配依据是元数据，未逐条听辨。原数据版本为 [6fddef7](https://huggingface.co/datasets/Reza2kn/wiktionary-ipa-audio-en/tree/6fddef704d13100a74e908872e339ea22a8aaaa6)。源词条和文件归属可通过原始 metadata.jsonl 的 source_page 和 audio_url 查找。录音授权按各 Commons 文件分别核实。

补充索引 `lexicons/us-b-v1.bin` 只包含未匹配真人美音的词条。导出时校验 UUID、口音、目录、字节数及覆盖范围。按词形 UUID 升序排列，每条 52 字节，依次为 UUID 的 16 个网络序字节、SHA-256 的 32 个字节和小端 u32 文件长度。运行时二分查找并还原音频 UUID 和 `us-b-v1/audio/前两位/无连字符词形UUID.mp3`。英式没有合成回退。两种来源使用同一缓存和内容校验流程。

`pronunciation` 接收 bookId、wordId、owner、target 和 directory。返回校验后的本地缓存路径或空对象。调用 `stop_pronunciation` 时携带最后一次的 owner，可停止对应预取任务。远程传输在数据库锁外进行。同步和发音在相同连接配置下共享短期连接池，目录分别解析，池中最多保留两台服务器，空闲 35 秒后释放。

## 请求与响应

请求包含 `apiVersion`、`method`、`params`。当前版本为 1。

```json
{"apiVersion":1,"method":"list_books","params":{}}
```

成功返回 `{"apiVersion":1,"ok":true,"result":...}`。失败返回 `{"apiVersion":1,"ok":false,"error":{"code":"...","message":"..."}}`。不支持的版本返回 `unsupported_version`，格式错误返回 `invalid_request`。参数使用 camelCase，方法名使用 snake_case。时间使用 Unix 毫秒，时区偏移为 UTC 以东分钟数。

## 方法

| 方法 | 参数 |
| --- | --- |
| list_profiles | 无，返回 active 和 profiles |
| create_profile | name，可选 profileId 用于另一设备配对。创建后需显式选择 |
| select_profile | profileId，切换后旧背诵会话失效 |
| sync_check | target，可选 startup、background 或 decision。新客户端使用此接口 |
| list_ssh_hosts | 仅 Windows，返回本机 OpenSSH 配置的可选别名 hosts |
| sync_now | 兼容旧版，profileId、target。该接口直接发布无冲突改动 |
| quick_browse | bookId、action，可选操作见下文 |
| list_books | 无 |
| get_book_index | bookId，按原顺序返回词条编号、单词、章节和原书音标的紧凑索引 |
| get_session_index | sessionId，返回队列、已回答行索引和剩余新词数，不含释义 |
| prepare_text / prepare_file | text 或 name、content，生成临时导入草稿并返回样例、词数和 draftId |
| commit_import | draftId、name、includeAnki，提交当前草稿并分配新词书编号 |
| discard_import | draftId，丢弃匹配的未提交草稿 |
| export_book | bookId，导出不含个人数据的词书 |
| get_settings | 无 |
| update_settings | changes |
| select_book | bookId |
| delete_book | bookId，删除词书及其学习进度；共享的助记、个人释义和已斩状态保留 |
| reset_book | bookId，清空该书学习排期、打卡历史、星标和速刷位置；词书与共享个人记录保留 |
| query_words | bookId，query、filter、chapter、offset、limit 可选 |
| preview_text | text，extension 可选 |
| preview_file | name，content 为字节数组 |
| import_book | name，entries，includeAnki 可选 |
| get_word | bookId，wordId |
| set_personal | wordKey，field 为 note 或 definition，value |
| set_star | bookId，wordId，starred |
| set_cut | wordKey，cut |
| plan_study | bookId，nowMs，timezoneOffsetMinutes |
| start_session | bookId，mode，nowMs，timezoneOffsetMinutes，minIntervalDays、seed 可选 |
| get_session | sessionId |
| get_session_window | sessionId，offset、limit 可选 |
| answer | sessionId，taskId，ok，atMs |
| correct_answer | sessionId，answerId，ok |
| end_session | sessionId |
| export_data | 无 |
| backup_database | destination |

查询 filter 支持 all、starred、wrong、cut。分页默认 80 条，最多 250 条。entries 至少包含 word，可附 meaning、phonetic、us、uk、note、unit、anki。先预览导入内容，再使用预览的 rows 导入。

## 数据与学习

`wordId` 标识词书内词条，`globalId` 和 `wordKey` 标识共享词汇。词形按 NFC 和空白规范化，大小写保留。笔记、个人释义和斩词状态跨词书共享，星标与学习历史按词书保存。导入不会覆盖已有笔记。

`main` 模式依次安排到期、重练和新词。答错后插入重练，近期作答可通过 correct_answer 改判。重复提交相同答案具有幂等性，冲突返回 `answer_conflict`。过期会话或非当前任务分别返回 `stale_session` 和 `stale_task`。

`shuffled` 模式仅选择已有学习卡、达到 minIntervalDays 且未斩的词。提供 seed 可复现顺序。答错会更新该词的调度并留下重练标记，随后主模式可安排重练。会话仅保存在内存，重启后需重新开始；学习历史持久化在用户库。

快速刷词使用独立接口 `quick_browse`。传入 `resume`、`previous`、`next`、`peek` 或 `restart`。全书顺序跳过已斩词，首尾停留，重开后按词书恢复。返回 `current`、`previous`、`next`、从零开始的 `index`、`total`、`canPrevious`、`canNext`。只有 `peek` 的 `details` 显示释义等完整详情。没有可浏览的词时 current 和 index 为 null。只记位置，不改 FSRS、错题或打卡记录。

## 用户与词库

所有导入格式均通过 Rust 归一化，SQLite 是日常查询用的结构化存储。分享和同步均使用 `lexledger.book` 第 1 版文档。载体为通用 UTF-8 JSON，字段约定由 LexLedger 定义。导入本地副本时会重新分配 UUID，同步时沿用原 UUID。旧词书格式和普通 JSON 数组仍可作为输入。

```json
{"format":"lexledger.book","version":1,"id":"2116e65e-b12e-43bc-8105-1d9f5e24fbf5","name":"示例","words":[{"id":"30b3ca00-39d4-4ee1-8a25-529ee9360f33","key":"bank","word":"bank","unit":"Unit 01","meaning":"银行、岸"}]}
```

词条的可选音标字段为 phonetic、us、uk。同步将个人数据及 Anki 时间戳放在独立记录里。新草稿覆盖当前未提交草稿，切换用户会清空草稿。

主用户沿用调用方指定的用户数据库，每次启动默认打开该用户。其他用户位于其同级的 `<主库文件名>.profiles/<UUID>.db`，各有独立的词书、助记、标星、排期、设置和同步记录。共享的 `base_lexicon.db` 只读。导入助记只在该用户首次没有助记时写入个人词条，显式清空后再导入也不会恢复。显示释义依次采用个人覆盖、词书释义、内置词典。音标优先使用词书中所选口音的音标，其次为词书未标注口音的音标，再用内置词典补充。用户档案用于数据分开存放，不提供密码登录或磁盘加密。

## 增量同步

原生端在工作线程调用 `sync_check`。默认词库在首次确认上传时创建 `lexledger-library-v1.json`，另一台设备选择同一个专用目录即可。凭据由客户端按设备加密保存，日志中请勿记录请求正文。

`startup` 与 `background` 默认为 false。按可同步字段的 SHA-256 比较共同基线和两端更改。仅云端改变时直接合入。手动或启动检查需要上传时返回 `confirm`，同一记录有不同修改时返回 `conflict`。客户端展示本地变更时间和云端提交文件时间。时间只辅助选择。确认时带上原始 target 和 `decision` 对象，其 token 取上次返回值，choice 为 `local` 或 `cloud`。核心重验两端版本，过期选择无法覆盖新进展。取消时不提交选择。

运行中的客户端空闲时约每分钟调用一次，传 `background: true`。只有已校验过的当前生效目录可以自动上传无冲突改动。启动和手动检查仍需确认。Windows 的另一种 target 为 `{"type":"openssh","alias":"my-nas","directory":"/data/lexledger"}`。从 `~/.ssh/config` 和目录内的 Include 文件提取明确的 Host 别名，连接时使用 Windows OpenSSH、已有的主机信任和非交互认证。

```json
{"apiVersion":1,"method":"sync_check","params":{"target":{"type":"webdav","url":"https://dav.example.org/lexledger/","username":"me","password":"<应用密码>"}}}
```

WebDAV 使用 Basic 认证，省略协议时默认 HTTPS，禁止自动重定向。HTTP 必须同时使用 http:// 地址和 `allowHttp: true`，会明文传输凭据和数据。服务端需支持 GET、PUT 和拒绝覆盖的 MOVE。建议使用 HTTPS 或 SFTP。

```json
{"apiVersion":1,"method":"sync_check","params":{"target":{"type":"sftp","host":"sftp.example.org","port":22,"directory":"/data/lexledger","username":"me","hostKeySha256":"SHA256:<从可信渠道核对的服务器公钥指纹>","privateKey":"<OpenSSH 私钥正文>","passphrase":"<私钥口令>"}}}
```

SFTP 默认端口为 22。普通私钥省略 passphrase。使用密码时把 privateKey 和 passphrase 都换成 password。必须提供准确的服务器主机密钥 SHA256 指纹。

- 仅同步当前用户。首次同步导入后的词书内容，包括选择保留的 Anki 时间戳。后续按新增词书、助记、个人释义、斩词、分书标星、单词学习状态及速刷断点发送变更。每个发生学习变化的词附带其打卡历史。内置词典、原始导入文件、设备设置、连接资料、实时答题队列和缓存留在本机。
- 每次有修改才追加一个 gzip 数据包和一个提交索引，先写临时文件再发布，按序拉取，校验后以 SQLite 事务保存。返回 sent、received、sequence、pulled 和压缩包字节数 uploadedBytes、downloadedBytes。文件未做端到端加密，服务器管理者可读。请勿单独删除或改名远端历史文件。
- 背诵中返回 study_active。不同字段可合并，冲突的 FSRS 历史需要选择要保留的一端。删除本地词书不会删除其他设备的副本。网络中断可以重试，失败上传可能遗留未被索引引用的文件。
- 单包压缩后上限 16 MiB，单轮拉取解压总量和单轮提交原始数据各限 64 MiB。尚未做历史压缩整理和大库分块。

## 测试

在仓库根目录运行 `pwsh -NoProfile -File ./dev.ps1 cargo test --manifest-path crates/lexledger-core/Cargo.toml --locked`。服务回归测试使用临时目录中的数据库。各平台原生桥接及端到端集成需单独验证。FSRS 调度参考 ts-fsrs 5.4.2，MIT 许可见 [TS-FSRS-LICENSE.txt](TS-FSRS-LICENSE.txt)。

本机网络集成测试使用独立 Python 3.12+ 环境中的 asyncssh、bcrypt 和 wsgidav。测试仅监听本机回环地址，由临时密钥和临时数据驱动。

```powershell
$env:LEXLEDGER_TEST_PYTHON = "$PWD\.local\sync-test-env\Scripts\python.exe"
./dev.ps1 -Task cargo -Options @("test","--locked","--manifest-path","crates/lexledger-core/Cargo.toml","--test","sync","--","--ignored","--nocapture")
```
