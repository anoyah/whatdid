# whatdid

**DevTools for your terminal.**

Understand what happens when you run a command.

终端里的开发者工具，帮你看清一条命令运行时发生了什么。[English](README.md) · [命令行](docs/CLI.md) · [工具对比](docs/COMPARISON.md) · [稳定性契约](docs/STABILITY.md) · [AI 与 MCP](docs/AI.md) · [分发模板](docs/DISTRIBUTION.md) · [路线图](ROADMAP.md)

## 产品方向

- **资源分析**：查看 CPU、内存、I/O 和资源趋势。
- **文件系统影响**：比较命令前后的快照，查看文件增删改、逻辑字节变化和可选文本差异。
- **执行时间轴**：查看采样进程树、并发时段、资源汇总和耗时最长的子进程。
- **可视化报告**：提供终端摘要、独立离线 HTML 报告和实时 TUI。

项目暂用 whatdid，正式发布前再统一评估名称。

命令结束后查看耗时、平均 CPU 使用率、CPU 时间、峰值驻留内存、I/O 计数和趋势图。单个可执行文件，默认无需配置、联网、管理员权限或后台服务，不写项目日志。

安装 Rust Stable 后，在仓库根目录执行

```sh
cargo install --path crates/whatdid-cli --locked
whatdid cargo build
whatdid --low-overhead -- git status
whatdid --ascii -- git status
whatdid --json -- cargo test > report.json
whatdid --all --diff --html report.html -- cargo test
```

默认摘要写入 stderr，保留 stdout 管道和命令退出码。JSON 模式独占 stdout，子命令的两路输出都写入 stderr。报告不含命令参数和环境变量，子命令自身仍可能输出敏感信息。支持 NO_COLOR。缺失指标显示 N/A 或 null。

## 基准测试、Markdown、JSON Schema 与自动补全

```sh
whatdid --bench --runs 10 --warmup 2 -- cargo build --release
whatdid --bench --baseline baseline.json --max-regression 10 -- cargo test
whatdid --bench --markdown -- cargo test > bench.md
whatdid --schema report > report.schema.json
whatdid --completions zsh > _whatdid
```

基准测试期间按 Ctrl+C 可停止后续轮次。测试中断后以状态码 130 退出，不输出未完成的统计结果。

Homebrew、Scoop、crates.io 与 GitHub Releases 分发模板详见 [docs/DISTRIBUTION.md](docs/DISTRIBUTION.md)。

## AI 会话摘要与只读 MCP

[RTK 集成](docs/AI.md#optional-rtk-integration)可选。运行 `whatdid track rtk` 检查本机注册情况。用 `whatdid track report SESSION --ai` 生成精简 JSON，加上 `--rtk` 可附带整个项目累计的 Token 节省估算。常规运行和 Hook 不会自动调用 RTK。

按会话或基线生成 [AI 开发报告](docs/AI.md#ai-development-reports)，分别汇总 Git 快照、工具调用、实测资源消耗和性能变化。用 `track list` 返回的会话标识替换 SESSION，或用 `track before` 返回的编号替换 RUN_ID。

```sh
whatdid track report SESSION
whatdid track report SESSION --markdown > ../task.md
whatdid track report --baseline RUN_ID --json
```

在项目根目录运行 `whatdid track install codex` 或 `whatdid track install antigravity`，在客户端审查并启用 Hook 后，可用 `whatdid track list` 和 `whatdid track show SESSION` 查看会话与命令记录。若要实测性能，修改代码前运行 `whatdid track before -- cargo test`，修改后运行 `whatdid track after RUN_ID -- cargo test`。Hook 时间间隔可能包含审批等待。

在任意目录运行 `whatdid track list --all`，可查看本地历史库中所有项目仍保留的 AI 会话。`project` 字段是项目路径的哈希值。查看详情或生成报告仍需回到对应项目根目录。

在目标仓库执行 `whatdid init codex` 或 `whatdid init antigravity`，然后重新加载 MCP。配置会固定到该目录，详见[接入与观测范围](docs/AI.md)。

```sh
whatdid --ai --all -- cargo test
whatdid --session --ai
whatdid --session
whatdid --session --json
whatdid --mcp --root .
```

`--session` 以只读方式汇总 Git 工作区状态、逐文件行数增删及语言分布。`--mcp` 通过标准输入/输出（JSON-RPC 2.0）提供 6 个严格只读工具供 AI 助手调用。Claude Code 与 Codex CLI 配置示例见 [docs/AI.md](docs/AI.md)。

## 本地历史、性能对比与趋势分析

```sh
whatdid --record --tag ci -- cargo build
whatdid --history --program cargo
whatdid --compare prev..latest --program cargo
whatdid --trends --tag ci --since 7d
whatdid --prune --keep-days 30
```

历史记录默认关闭，仅在传入 `--record` 时写入本地 SQLite 数据库（Unix 下自动设置 `0600` 权限并开启 `secure_delete = ON`）。数据库绝不保存命令参数、环境变量、工作目录、文件路径、哈希或差异内容；使用 `--private` 还可隐藏可执行文件名。详见[历史与对比说明](docs/CLI.md#history-comparisons-and-trends)。

## 实时 TUI 与独立观察会话

```sh
whatdid --live --all -- cargo build
whatdid --watch --pid 12345
whatdid --watch --root ./src
whatdid --watch --pid 12345 --root ./src --html session.html
```

需要从同一终端读取输入的命令请用普通模式。观察会话最多保留最近 512 条元数据事件。平台验证范围和测量限制见 [v0.6.1 审计报告](docs/AUDIT.md)。

`--live` 在备用屏幕中显示实时 CPU、RSS 和 I/O 趋势图、动态进程树以及最近文件事件（`1-3`/`Tab` 切换视图，`Space`/`p` 暂停，`j`/`k` 滚动，`q` 退出界面）。`--watch` 支持以只读方式附加观察已有 PID 和/或目录，不会启动或终止目标进程。详见[实时与观察模式说明](docs/CLI.md#live-tui-and-observer-sessions)。

## 独立离线 HTML 报告

```sh
whatdid --html report.html -- cargo build
whatdid --all --diff --html run.html -- npm test
whatdid --json --html run.html -- cargo test > report.json
```

`--html PATH` 生成单个无需联网、不含 JavaScript 的离线 HTML 文件，包含按真实时间戳排列的 SVG 资源趋势图、可选的进程时间轴以及可筛选的文件变更和差异。目标文件已存在时拒绝覆盖，也不会影响子命令退出码或 JSON stdout 隔离。详见[HTML 报告说明](docs/CLI.md#html-reports)。

## 查看进程树与执行时间轴

窗口宽度允许时，进程树上方会标明时间轴起点、终点和时长列（Span）。窄屏优先保留 PID，方便区分同名进程。

```sh
whatdid --processes -- cargo build
whatdid --json --processes -- cargo test
whatdid --all -- npm install
```

`--processes` 按时间顺序显示父子进程的重叠区间，`--all` 同时开启文件快照。两者均需采样，不能和 `--low-overhead` 同用。默认命令行为不变。

每条横线共用同一时间刻度，`~` 表示估算时长。采样可能漏掉短命进程，进程离开观察范围也不代表已经退出。命令结束后停止观察。树级 RSS 是各采样时刻驻留内存之和的最大值，共享页可能重复计算。Linux 不累加可能包含后代用量的 I/O 计数。详见[时间轴示例](README.md#which-processes-ran-together)与[统计口径](docs/CLI.md#execution-timeline)。

## 查看文件变化

宽屏会展开新增、修改、删除和净变化量（net）。长路径优先省略中间目录，保留文件名。

```sh
whatdid --files -- cargo build
whatdid --hash --root src -- cargo fmt
whatdid --diff --root src --exclude '*.generated.rs' -- cargo fmt
whatdid --json --files -- npm install
```

默认不扫描。使用 `--files` 按大小和修改时间比较普通文件，`--hash` 改用 BLAKE3 校验，`--diff` 另附有限长度的文本差异。后两项会读取文件内容。默认观察当前目录，`--root` 只改变观察范围，子命令仍在原目录运行。默认遵守范围内的嵌套 .gitignore 规则，可用 `--no-gitignore` 关闭。可重复传入 `--exclude` 排除路径。

报告中的 `+`、`~`、`-` 分别表示新增、修改、删除。空间变化按文件逻辑字节计算。大目录在终端折叠，JSON 保留完整变化清单。快照无法判断改动来源，也可能漏掉执行期间创建后又删除的文件。分享报告前请检查路径、哈希和差异中的敏感信息。详见[范围和限制](docs/CLI.md#filesystem-impact)。

## 如何阅读资源报告

摘要会根据终端宽度自动排列。趋势图旁的 `max` 表示直接启动进程在保留样本中的最大值。RSS 采样最大值可能与操作系统报告的 Peak RSS 不同。

单个 CPU 核心满载为 100%，多线程可以超过 100%。趋势图从左到右显示直接启动进程的 CPU、驻留内存、读写速率。默认从 100 ms 间隔开始，长任务自动降低采样频率。短命令样本不足时不绘图。`--low-overhead` 跳过周期采样和 I/O 探测，保留最终资源统计。

I/O 受系统记账和缓存影响，Windows 还包含非磁盘传输。`~Read` 和 `~Write` 表示只能取得退出前的计数。JSON 的 `resources.samples` 最多保留 512 个带时间戳的样本。详见[实测报告示例](README.md#reading-a-resource-report)。

参见 [命令说明](docs/CLI.md)、[平台限制](docs/STATUS.md) 和 [路线图](ROADMAP.md)。可选用 [MIT](LICENSE-MIT) 或 [Apache-2.0](LICENSE-APACHE) 许可。
