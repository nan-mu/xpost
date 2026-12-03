# XPOST 用户决策

记录维护者已确认的跨任务设计决定。旧实验和部署决定见开发仓库 [PR #23 的 docs/user-decisions.md](https://github.com/nan-mu/xpost/blob/5e435e083292cb7cb5d592c9406fdf76c791ee92/docs/user-decisions.md) 及对应任务书；本文件不修改那些决定。

## agent-http-cli · 2026-11-25

xpost-agent 采用 HTTP + CLI，完全删除 MCP。Daemon 和 CLI 位于同一个现有 Cargo host workspace 中，共用唯一 xpost-agent 二进制。实验 runner 继续通过 HTTP 访问 Agent。来源：PR27 设计会话，用户选择方案 D 并明确不创建新的可执行工作区。

## agent-on-demand · 2026-11-25

Agent 按需启动，实验或调试期间持续运行，结束后退出。Cargo 负责构建和启动前台 HTTP 服务。执行会话维持服务进程；不需要 Agent 自身的后台常驻管理、start/stop/restart/logs、Unix socket 生命周期协议、PID/实例持久化或运行映像一致性校验。保留设备 CLI、HTTP、设备独占及安全退出保护。取代 PR27 初版任务书的后台生命周期要求。理由：频繁重新编译时直接使用 Cargo 即可，不需要独立重启机制；无使用需求时不常驻。来源：PR27 第二轮审核，用户确认生命周期简化。

## agent-health-board-info · 2026-11-25

Agent 启动时通过 espflash Board Info 确认目标板可访问。成功是硬件可访问性的验收标准；失败不开放健康服务。不要在实验期间因 HTTP health 查询重复进入下载模式。不要增加 USB 权限、异常设备、物理重连或烧录等其他硬件探索与验收。来源：PR27 第二轮审核，用户指定 Board Info 并确认简化设计。

## xdp-clear-explicit · 2026-11-25

只有显式传入 "*" 才允许清除整个 XDP 冷存储区。空名称、空白名称、无效列表必须在写入前被拒绝。来源：PR27 审核问题 1，维护者同意修复。

## agent-experiment-boundary · 2026-11-25

按 PR23 的中量任务书核对 Agent 功能与接口。Agent 负责设备访问、部署及采集控制；xpost-test 负责实验调度、流量、数据校验、入库和结果。保留 PR23 已定的 29 格计划及一次 AOT Trace 热切换，不将性能实验实施混入 PR27。本次用户要求功能审核并更新 PR27 任务书；未授权合并 PR 或改写其他任务分支。

## agent-pr27-rebase · 2026-11-25

维护者要求 PR27 先 rebase 到 PR23 的提交，再修复第二轮审核的问题。替代先前 PR27 独立基于 main、将接口整合推迟至后续的任务安排。保留 PR23 已有实验、协议及证据；PR27 的增量限于 Agent 改造及必要的接口适配。本决定只适用于 PR27 的开发起点和整合顺序，不授权合并或改写 PR23，也不授权 PR27 启动正式实验。来源：本轮用户明确要求“先rebase PR23的提交。然后修复这些问题”。

## runner-db-runtime-config · 2026-11-27

用户决定停止历史实验数据迁移；保留 NAS `postgres` 的历史数据，新采集使用 NAS `experiments`。TR3000 上的 `xpost-test` 在运行时从固定 `/root/.db` 读取 PostgreSQL 地址、端口、用户名、密码和数据库名，凭据不再嵌入编译产物。用户已手动配置该文件并通过 psql 连接 `experiments`，角色为 `experiment_rw`。来源：本次数据库迁移与连接重构会话；适用于后续实验 runner 与数据库配置，不授权清空旧数据或启动正式实验。

## runner-schema-reconcile · 2026-11-27

PR41：连接目标由 /root/.db 指定，不追加全局数据库名硬编码。新采集逐表检查 Protocol V1：缺表创建，字段一致保留表和数据，字段不一致删除该表及数据并重建；不设计版本迁移。保留其他兼容表及数据，外键或其他依赖无法安全恢复时回滚并报告，由用户处理。只读 preflight、resume 和 reconnect 不做破坏性调整。来源：PR41 审核会话，用户明确接受上述冲突处理。

## exb2-native-hal-baseline · 2026-11-28

HAL 以任务语义等价为基准，代表直接开发 MCU 固件的合理最佳实现。不要将 libbpf-mcu 的 C workload 嵌入 HAL 固件作为基线。使用原生 Rust 实现任务，允许针对完整固件优化，不要求复用 eBPF 的算法实现、数据结构或指令序列。每个 EXB2 workload 使用独立 Firmware ELF，或通过编译 Feature 选择唯一 workload。最终 Firmware ELF 只包含对应 workload 的实现，不依赖运行时选择其他 workload。不初始化 XDP runtime 或 map runtime。各 mode 的任务输入、可观察结果与性能计时边界必须可比。

来源：2026-11-28 PR42 设计会话，用户明确指出 HAL 代表任务一致、固件整体最优，并要求逐 workload 开发固件或独立编译 Feature。适用于 EXB2 HAL 基线。通信、采样和正式实验范围继续讨论，本决定不授权启动实现、实机采集或合并 PR。

## exb2-hal-build-and-design · 2026-11-28

PR42 的主目标改为 EXB2 HAL 原生固件基线重构，不再仅为超时调查。将 `examples/exec_bench_hal/exb2/` 的 C 实现路径替换为设计文档目录。文档记录原始源码及其任务语义、原生固件的设计思路、Agent 命令与固件行为的对应关系，不将原 C 源码继续作为编译输入。

七个 workload 分别作为 Cargo 编译 Feature。每份正式 HAL Firmware ELF 只启用一个 workload，不由 Agent 请求在运行时选择算法。提供一个 Cargo 命令构建全部七份固件；各固件在 Cargo release 产物目录独立存放，单独重新编译任一 workload 不得覆盖其他固件。Agent 和 runner 使用正确的 workload 对应固件。该决定进一步明确 `exb2-native-hal-baseline` 的构建方式。

来源：2026-11-28 PR42 设计会话，维护者指定文档替代 C 目录、每个测试项目一个编译 Feature、一个 Cargo 命令构建全部且产物互不覆盖。通信协议改版、正式采样参数及超时修复范围仍未在本次决定中确定。

## exb2-hal-workload-docs · 2026-11-28

保留开发仓库的 `examples/exec_bench_hal/exb2/` 目录名，不改名为 docs。移除该目录的 C 编译输入；以七份独立 Markdown 文档记录对应 workload 的原始源码、任务语义、设计思路、Agent 交互和正确性期望。每份文档的文件名（不含扩展名）与 `src/workloads/` 中对应 Rust 文件一致：noop、prime、log2、copy、fletcher32、bsort、strcmp。共享协议、构建和通用 Agent 交互可在项目 README 单独说明，不把七项任务合并成一个设计文档。任务书仓库以 `references/exb2/` 提供七份可直接移交的参考文档。

来源：2026-11-28 维护者明确要求保留 EXB2 目录名，并按 Rust workload 文件名一一拆分 Markdown 文档。此决定细化 exb2-hal-build-and-design；其他实现与验收范围不变。

## development-document-language · 2026-11-28

任务书及 Gitea 中供维护者审核的 Reference 可以使用中文。提交到实际开发仓库 Git 树的新建和修改文档使用英文，包括 README、设计文档、workload Markdown 和审计报告。执行者将中文参考转换为准确的英文文档，保留技术语义、路径、公式、引用及验收依据。PR 正文继续使用英文。不要求为此单独翻译与任务无关的历史文件。来源：维护者在 PR42 设计会话明确要求实际开发仓库中的文档后续使用英文。适用于后续 XPost 任务书与开发交付。

## exb2-hal-matmul · 2026-11-28

EXB2 增加矩阵乘法 workload，沿用每个 workload 独立 Feature、Firmware ELF 和同名 Markdown/Rust 文件的约定。本轮 HAL 重构的七项扩大至八项。维护者希望了解并尝试 OpenAI 的 9/4 矩阵乘法研究；只有可执行构造适合 MCU 时才采用，不以理论渐近指数冒充实际实现的复杂度。任务书作者给出可实施的整数矩阵乘法契约；PR42 完成 HAL，AOT/JIT/rBPF 的同任务产物由后续 libbpf-mcu 工作承接，不声明四模式对照已经完成。来源：2026-11-28 维护者要求增加矩阵乘法测试项目。具体 ABI 与规模是任务书设计，不是已实测事实。

## exb2-hal-design-review · 2026-11-28

PR42 的共享设计和各 workload 文档为独立模型验证的技术依据。任务书确定目标、交付范围、权限与验收入口，不重复定义同一技术契约。删除当前任务书分支不再需要的 references/baseline.md；历史诊断证据保留于原 Git 提交。来源：维护者要求移除 baseline 附件，并让独立模型直接按 design 验证。

## experiment-table-recollection · 2026-12-03

实验表定义发生变化时，对受影响的实验重新采集。新表使用新 run 的真实测量；历史行保留原采集身份，不能通过复制或转换成为新表的合格测量。同一表定义下中断后的续跑和重试保留原 plan 及 attempt 关联。来源：维护者在 PR48 后续实验讨论中明确要求更新表后重新采集。

## experiment-figures · 2026-12-03

XPOST 实验与后续问题处理完成后，绘图在专门的 PR 中进行。本轮实验可交付原始数据、数值表与分析。来源：维护者对实验和绘图工作顺序的决定。

## pull-request-merge · 2026-12-03

XPOST 开发仓库的 PR 由维护者本人决定是否合并，并由维护者执行合并。Agent 可以按委托提交任务书、实现和审核结果，交付开放 PR；不得代合并或启用自动合并。来源：维护者在安排 PR50 时确认由本人作出合并决定。
