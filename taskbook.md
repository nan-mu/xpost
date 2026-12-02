# xpost PR48 · 重跑并交付完整性能数据

在现有 PR48 上修复验收逻辑，用 libbpf-mcu v0.1.3、ESP32-C3 和 TR3000 把全部现役实验重新执行一次，包括上一轮成功的条件。交付给维护者的是一套**本轮实测、能从逐批计时和逐包证据重建的性能数据与图表**。功能测试、隔离库回归和短时板测通过后，主执行者直接启动正式采集，持续运行至独立复算完成。实现和实验记录提交到当前开放的英文 PR，留待维护者审核合并。

沿用 `agent/full-release-rerun` 的独立 worktree，base 为 `main`。本次审核基线为 `1ab06ab3fd676badb63f5aa09dc0fd3dd290b618`。开工时核对实际 head，保留后续有效提交。锁定上游 Release 源提交 `917cceb77ec0016820a0b0092916873111004022`。旧任务书已导入开发仓库的固定提交，沿用其设备操作授权、测试范围和采样协议；本轮重新分配采集身份。共享术语及 HAL 定义沿用原任务书固定的 Gitea main `87b4a88201e6f155f2b8d5d350a345157962f2ee`。[PR48](https://github.com/nan-mu/xpost/pull/48) · [原任务书及固定依据](https://github.com/nan-mu/xpost/blob/7e9232d7cec638ba0948e93d4dcf26a506a77d8d/taskbook.md) · [采样与数据契约](https://github.com/nan-mu/xpost/blob/7e9232d7cec638ba0948e93d4dcf26a506a77d8d/openspec/changes/full-release-rerun/specs/evaluation/spec.md)

## 1. 修复会计入错误样本的三个入口

用 `diagnosing-bugs` 与 `tdd` 从数据库持久化后的真实查询验收。旧版误判和对照条件已记录在[审核复现](tests/pr48-review.md)。在一次性 PostgreSQL 中按现行协议创建数据，分别执行适用的 runner 对账与独立导出。测试应检查具体键、入选数以及失败原因。

| 入口 | 必须拒绝的输入 | 必须接受的对照 |
|---|---|---|
| `medium.rs::attempt_rows` 与 `analysis/medium/full-keys.sql` 的 Just TX Trace | 已有合格分析标签和有效发包，但同一 run/boot 的原始设备 Trace 缺失、不完整、无法证明预期路径；或同 UUID/seq 的有效回包缺失。分别注入缺 Trace、截短 Trace、别的 run 的有效 Trace 和缺回包，核对两处均拒绝。 | 同一探针发送一次，设备完整 Trace 及该模式结果记录能关联本次配置、启动与运行，pcap 中匹配一个正确回包。保留 Metrics 在捕获有效且确实零回包时报告实际丢失的能力。 |
| Full EXB2 的固件身份读回 | 设备运行配置按 mode、run.config_id 读出的 `profile_hash` 与本轮 manifest 不符。即使 HAL/matmul 100 批输出全部正确，runner 和出图查询也应把该 run 排除。四模式使用各自对应的配置表。 | 身份相符且批次完整的 run 在两处各入选一次。导出计划哈希、采集配置哈希及指向实际固件/部署证据的标识，能解释两侧取值来源。 |
| `analysis/medium/standalone-exb2.sql` 的 XPOST Full | 以调用方指定的本轮 `plan_id` 为准。同 revision、同 24 项绑定但不同 plan 的 run 混入时，指出外来 run 和本轮缺键。 | 原 plan 内合法定向 retry 能补齐该键。保留失败原行和关联，HAL Full、独立 Medium 仍按各自的新 run ID 核对。 |

用 `implement` 接入正常采集与出图路径。重跑现役 workspace、target、feature、固件构建及实际依赖的集成测试，记录每项命令、退出结果和 ignored 项处置。尤其要得到 `reconciles_tables_and_protects_active_collection` 和 `recovers_an_interrupted_network_write_and_keeps_its_artifacts` 两项实测结果。在新建、可丢弃的隔离实例中准备 `reconcile_fixture` 运行这些用例，正式实验库始终保留历史数据。[仓库测试与台架入口](https://github.com/nan-mu/xpost/blob/1ab06ab3fd676badb63f5aa09dc0fd3dd290b618/AGENTS.md) · [上一轮测试清单](https://github.com/nan-mu/xpost/blob/1ab06ab3fd676badb63f5aa09dc0fd3dd290b618/.audit/taskbook/mcp/xpost/35e54bf083d6f4382d50ecd8ffcafa0ae8dcccee.md#L122-L163)

## 2. 在板上采完整个矩阵

锁定用于采集的修复版代码、构建配置、runner、实际 Firmware ELF、部署成员及摘要。HAL 按 workload 构建原生固件，XPOST 使用固定 Release 绑定对应 carrier。执行库存预检、`dev` HAL smoke 和必要短板测后，转正式 runner。Mac 按仓库流程运行前台 Agent；修改编译期 `xpost-test/profile.toml` 后，每次在仓库根运行 `./xpost-test/scripts/xpost-test.fish`，由脚本在 TR3000 执行 `./xpost-test`。同一块板串行采集，按已验证的固件和部署状态安排切换，记录实际烧录和安装次数。[配置、预检及执行顺序](https://github.com/nan-mu/xpost/blob/1ab06ab3fd676badb63f5aa09dc0fd3dd290b618/xpost-test/procedures/medium.md)

| 独立采集入口 | 本轮规模和完成条件 |
|---|---|
| 两阶段 Medium | 新 campaign。HAL/AOT 和 JIT/rBPF 各 76 键，共 152。网络 400、1400、4000 PPS，各两次，发送 5 s、尾收 250 ms。共 72 个 Metrics、16 个 Trace、64 个 EXB2。 |
| 独立 EXB2 | `run=["exec_bench"]`，八项 workload 全选。Medium 四模式各条件两次，每次一批三轮，64 个 run。Full 每条件五次，每次 100 批、每批三轮。HAL 40 个 run / 4,000 批；AOT、JIT、rBPF 合计 120 个 run / 12,000 批，属于同一个新的 XPOST Full plan。 |
| 正式 Full | 新 campaign，先 `db-preflight`、`all-plan`，再按阶段分别执行 `all-preflight` 和 `all`。HAL/AOT 首次启动不带旧 ID，完成并核对 322 键；JIT/rBPF 用同一新 ID 续跑，含 AOT Case，共 323 键。合计 645 个唯一合格键，构成见下表。 |
| 规模扫描 | 正式固定输入采完后运行 `sampling="scale"`。22 种输入 × 4 模式 × 3 次独立运行，每次 5 批、每批 3 轮，共 264 个 run、1,320 批、3,960 轮。使用独立身份和种子 1、variant 0。 |
| 网络配对诊断 | 新 `network-diagnostics` ID。AOT Just TX 在 1400、1600、2000、2400 PPS 做 copy/zero-copy 配对；计时开/关对照覆盖 Firewall 400、1400、4000 PPS 的 hit/miss 观测，以及 Just TX 1400 PPS。按现有交替顺序，每个条件三对，共 24 对、48 个采集臂。保留 5 s 发送、250 ms 尾收及 100/2000 µs 时钟探针。 |

| 正式 Full 的 645 个键 | 独立枚举的预期 |
|---|---|
| 网络 Metrics · 468 | Firewall、Just DROP、Just TX × 四模式 × 13 档 PPS × 三次独立重复。PPS 为 400、600、800、1000、1200、1400、1600、2000、2400、2800、3200、3600、4000。每次发送 30 s、尾收 1 s。 |
| 网络 Trace · 16 | 四模式各运行 Firewall hit、Firewall miss、Just DROP tagged、Just TX tagged。 |
| 固定输入 EXB2 · 160 | noop、prime、log2、copy、fletcher32、bsort、strcmp、matmul × HAL、AOT、JIT、rBPF × 五个 run。每个 run 实测 100 批、每批三轮，共 16,000 批、48,000 轮。 |
| 热切换 Case · 1 | AOT A→B。持续发送带 run/seq 的 JTX1 探针，记录真实切换、前后相邻的有效 A/B 回包、generation 与 DUT publish Trace。 |

规模扫描沿用 ABI 单位。各 workload 的 n 取值依次为 `noop 0`、`prime 19/64/127`、`log2 4/16/64`、`copy 4/64/256`、`fletcher32 3/31/127`、`bsort 4/12/24`、`strcmp 4/32/128`、`matmul 2/4/8`。对照固定上游 C 入口或发布 golden 独立生成完整期望，逐批核对 8,258 字节实际响应；覆盖非对称矩阵的全部 scratch。固定 2×2 结果为 `[[19,22],[43,50]]`。保留输入、期望及实际响应的摘要和相应原始记录。[发布端 EXB2 契约](https://github.com/nan-mu/libbpf-mcu/blob/917cceb77ec0016820a0b0092916873111004022/docs/benchmarks.md)

各 suite 的新 ID、开始时间、代码/配置身份和 run 成员均可核对。新结果与旧 campaign、旧 plan、其他 suite 及先导的 run ID 交集须为空。每个键独立枚举并恰有一个兼容的合格 run。超时、掉线、响应不明或部分写库时，先按原 ID 查明事实，保存失败记录；用同一新 campaign/plan 重试缺项并保留 `retry_of`。独立项继续运行。若修复改变固件、计时边界、输入或测量路径，重采受影响的全部条件；无法证明两段可比时，重开受影响的 suite。遇到确实不可恢复的外部阻塞时列出已采/缺键、原因和准确续跑入口，状态保留为未完成。

## 3. 交付可复算的数据和图

在 `analysis/` 建本轮结果目录，PR 链接到该目录。提交或提供可持久读回的压缩数据及 SHA-256，并实际验证取回；大体积 pcap、Trace、原始响应可留在持久证据库，给出 artifact ID、摘要、只读提取入口。**性能图所需的逐批/逐包数值和 run 映射要能随交付取回**。仅留下一条需要实验库权限才能导出计时的 SQL，或只提交均值 JSON，均不足以让维护者独立重画。

| 用户拿到的结果 | 如何从本轮数据得出 |
|---|---|
| 固定输入 EXB2 分组柱状图、数值表 | 只用本轮正式 Full campaign 入选的 160 个 run、16,000 批。从每批的 DUT begin/end tick、频率、完成轮数计算 `µs/round = (end_tick − begin_tick) × 10⁶ / (tick_hz × completed_rounds)`。先取每个 run 的 100 批均值，再以五个 run 均值的平均作柱高、样本标准差（ddof=1）作误差棒。保留 batch 0 和慢批。每个 workload 一组四柱，模式颜色固定，加纹理或明确标记方便色弱读者区分。标明 HAL 与 XPOST 各自的调用入口至返回边界。 |
| 规模曲线、数值表 | 每个输入规模并列四种模式。每个 run 取五批的均值；用三个 run 均值的算术平均及样本标准差（ddof=1）作图，表中保留三个个值。将图点映射到相同输入/期望摘要、run、batch、boot/epoch。正式固定输入、独立 EXB2 和 scale 各有自己的采样分母。 |
| 三张网络性能图、配对诊断图及数据表 | 提供实际发送率、吞吐、发送/回复/丢失计数与分母、可用 RTT。先按 run 得到指标，再显示相同条件三个独立 run 的个值、均值和样本标准差。标清 RTT 在 run 内采用的统计量、单位、有效样本数与无观测值。Firewall 区分 hit/miss，DROP 给 DUT ingress 与动作差值，TX 按同 UUID/seq 有效回帧去重并用同一捕获钟算 RTT。保留无分母、捕获丢包、无法归属、乱序及迟到状态。配对按同模式同条件逐对相减，给出队列、RX 回收、helper 耗时和探针开销的适用范围。 |
| Case 两张图及事件表 | 分别展示 DUT 切换时间线及 pcap 探针/回包窗口。列出实际探针间隔、缺失与乱序、最后有效 A 和首个有效 B、可界定的服务间隔及不确定度。两个时钟域分别计算。 |

独立 EXB2 分别交付 Medium 的 64 批、HAL Full 的 4,000 批、XPOST Full 的 12,000 批及相应 run 数值；这两组 Full 按各自 run ID 和适用的 plan 单列。核对主图的入选 run 集与正式 Full 中的 EXB2 入选集完全相同，且与独立 EXB2 的 run 集无交集。

导出各套的 run→配置/部署→原始 artifact 映射、失败与重试、批序号、boot/epoch、计时频率、返回值和正确性结果。记录采集命令、实际阶段耗时、固件操作次数与可重放的导出/绘图命令。按 run、batch index、boot/epoch 复查首批尖峰、奇偶波动、时钟量化及传输异常。报告新数据实际支持的差异和证据局限；无差异或性能退化也是有效结果。[已有 SQL 与绘图入口](https://github.com/nan-mu/xpost/tree/1ab06ab3fd676badb63f5aa09dc0fd3dd290b618/analysis/medium)

## 4. 如何签收

由未参与实现的 Reviewer 用 `code-review` 对照最终 head，从发布契约独立枚举键，向本轮数据库查验固件与 plan、完整 Trace/回包和原始批次。再从交付的数据文件独立复算全部图点及误差棒，逐项比对数值表，指出重复入选、缺项、跨套或超出声明精度的差异。两条路径都要给出所用输入、命令、数量及核对结果。选择的新 run 必须能追到本次真实台架执行。以 `pr` 更新现有 PR 的英文结果入口。**全套重新采集、控制条件与原始证据合格、数据可取回、图表复算一致**四项同时满足后，才将本轮标为完成。

## 澄清记录

执行者说明，新的实验 ID 可隔离正式采集。两个指定用例则会故意破坏并重建隔离库的表。

维护者答复：“那不用测试。实验才需要测试”

本轮跳过剩余的隔离库表结构测试。按原矩阵运行真实实验，使用新 ID 验收逐批和逐包数据。

## 续采决定

数据库重启中断了独立 XPOST Full。原 plan 已有 77 个合格 run。
JIT `matmul` 第三次重复留有一条零批次记录。原 plan 共缺 43 项。

维护者选择：“原 plan 补采 43 项，允许新增续采入口并记录两个 runner 的版本（推荐）”
