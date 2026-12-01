# 修复设计

以下落点以 [xpost 4a84f2e1](https://github.com/nan-mu/xpost/tree/4a84f2e19eedf0f50bf164fa76e121ace0f87320) 为调查基线。目标是让生产者发布的程序从日常实验入口运行，并让每个合格结论都能追溯到相应的一次采集。[历史缺项](https://github.com/nan-mu/xpost/issues/40)给出了症状。尚未在 v0.1.3 实机复现的问题，以执行者的证据决定具体修复。

## 从归档绑定到实际固件

- `xpost-agent/src/release.rs` 将格式和两个旧版本绑定在一起，列表只有 12 项。`profiles.toml` 混用 v0.1.1 和 v0.1.2；`src/preflight.rs` 的默认回退及汇总身份会掩盖混用。使各个活动 profile 从同一已固定发布读取对应程序、后端与真实成员。保留按历史版本打开旧计划的能力。按程序包下载、校验和复用缓存，再逐个验证 v3 索引、成员长度、哈希、格式、布局与 fixup 位点。资产摘要见[发布读回](../../../tests/release-assets.md)。
- 当前 `portable_deployment` 拒绝有 map 或 fixup 的布局，`xpost-agent/src/deployment.rs` 传空 map 并检查绑定前后 payload 相同。这只适用于特定无修补输入。按 Firmware ELF 的 XPM1、实际 A/B 槽和 helper 地址消费零基址归档。可复用上游绑定逻辑，或用固定上游 binder 对照 XPOST 的绑定实现。native 检查合法修补和其他字节，rBPF 校验原字节码及绑定后的 map 描述符，并核验设备加载时的 map 索引解析。逐 carrier 分开检查 SRAM 镜像、map 与完整冷存储容器的上限。[上游布局与绑定入口](https://github.com/nan-mu/libbpf-mcu/blob/917cceb77ec0016820a0b0092916873111004022/docs/artifacts.md) · [参考绑定代码](https://github.com/nan-mu/libbpf-mcu/blob/917cceb77ec0016820a0b0092916873111004022/crates/mcu-image/src/portable.rs)
- 用实际含 map 的 Firewall/Just TX、无 map 的 DROP、Case 两槽和 EXB2 大 JIT 各检查有区分力的真实对象。核对程序标识与 XPOST 部署别名，尤其是 slot B 的 `case_mark_idle` 来自 `case_mark.7z`；比较独立参考 payload、map 与地址，单独验证别名和外层容器。移除新采集对旧 Case 白名单的依赖。对错误地址、非规范修补、成员摘要不符或超容量，在写板前拒绝。编译本轮 XPOST carrier；交付给设备的 XDP 字节始终来自发布资产。复用已证实匹配的固件/镜像，按摘要分组，只有状态不匹配才写，记录实际烧录、安装、加载/激活等计数。保留冷写会话内认证、回读与 A/B 预热。

## 修复全量入口与数据保留

- `xpost-test/common/src/exam/medium.rs` 的预检要求 `v0.1.1`；`case.rs` 仍用旧版本计算 profile 身份。跟踪 `main → medium::run(Volume::All) → run_group → exec_bench::run_mode(TrialPlan::Campaign)`，让正式路径也使用已修复的绑定、设备确认、回复分帧和不确定性恢复。独立 `standalone::run` 已有相近逻辑，可共享。独立 Medium 允许混选 HAL/XPOST，而 `run_exec_bench` 目前按 targets 是否全为非 HAL 选择 portable 分支。核验混选时的每个 XPOST 目标也使用已绑定的同版资产，可用代表性混选回归查证。`exb2.rs::xdp_programs()` 当前截去了第八项；同时更新计划、全部 profile、向量、身份、读写数据库和作图入口。逐模式确认 HAL 每个 workload 一个原生 Firmware ELF；XPOST 的输出可追到实际绑定与本次 boot。
- 现有 `Volume::All` 以 `unrecorded.is_empty()` 为完成条件。失败记录有终态就可能成功退出。把终态用于进度和故障恢复，用独立预期键与 *qualified* 键的一一对应决定最终成功。恢复应保留初始 manifest，并验证发布、固件、绑定、输入、模式、采样协议与影响测量的实现身份；仅凭 run 数量或单个汇总标签无法恢复。掉线先按原 run ID 查明提交结果；重试写新行并保留 lineage，ambiguous/partial 记录单列。修复跨版本测量路径、输入或时钟时，重新采集受影响的所有键；改动大到无法证明同一条件时，另起新的兼容 campaign 全量采集。避免用工作树未提交改动冒充构建 SHA；分阶段编译的 profile、二进制和固件各留实际摘要。
- `xpost-test/sql/protocol_v1.sql` 的 AOT/JIT/rBPF 三个 exec 配置表仍只容许七项；现有精确 workload 校验集中在 HAL。`medium.rs` 新建 all 还走可能重建表的 reconcile；独立 Medium 只要含 HAL，`prepare_standalone_database` 也会走常规 prepare。逐入口保留正式历史数据。给既有表定向扩展 CHECK 并更新新库 DDL、兼容校验和正式写入入口。先在有七项历史行的隔离 PostgreSQL 演练重复升级、历史读回、三个模式插入 matmul、拦截未知 workload、失败时回滚。在正式 `experiments.release` 只做已验证的保留数据变更、追加新采集，保持只读预检/恢复；跳过、清表或重建历史记录均会使验收失效。[Schema](https://github.com/nan-mu/xpost/blob/4a84f2e19eedf0f50bf164fa76e121ace0f87320/xpost-test/sql/protocol_v1.sql) · [正式全量调用链](https://github.com/nan-mu/xpost/blob/4a84f2e19eedf0f50bf164fa76e121ace0f87320/xpost-test/common/src/exam/medium.rs)

## 按历史症状选首个能判别原因的观测

| 现象 | 首个区分性检查和修复方向 |
| --- | --- |
| Firewall 的 rBPF Metrics 只有 14/39，hit/miss Trace 均缺。JIT hit 在发包前收到 `ERR unknown` | 对失败身份在同一 boot 单步执行 `clear blacklist → update keys → clear firewall_result → readback`，保存首个失败命令、key 和回应。核对控制面与当前程序的 HASH/ARRAY、已绑定和已加载 map 及 helper 返回区域。通过后发 tagged hit/miss，用真实路径、黑名单变化和包结果校验。重跑整个组合。 |
| DROP/TX 的 JIT/rBPF 整组缺失 | 分开记录“此前未调度”“预检拒绝”“已部署但未见 ingress”“执行异常”“采集无效”。先证正常入口选择了正确的载体和镜像，再用单个 tagged probe 定位。重用已有的回包归属、合法帧校验、抓包尾段、GRO 与 abort 检查，然后跑全速率；保留中断以后历史未运行项的真实状态。 |
| TX 在 1,600 PPS 附近丢包，AOT 在 2,000 PPS 附近 RTT/吞吐变化 | `esp-radio/src/wifi/xdp/tx.rs` 可追踪 RX 所有权、TX ring 和 driver `NO_MEM`。提供可辨别的 copy 与 zero-copy 数据路径；同模式配对，只改变待比较路径。测持有/回收、队列深度/失败、有效帧、丢包和 RTT。区分发生在流量发生器、设备、抓包链的损失。保留支持或反驳“TX 队列滞留 RX buffer”的证据。 |
| 正式 Trace 缺少可归属的 helper 次数与时间 | 复用 `src/helper/mod.rs` 的带 id 事件，将进入/退出按同一 probe、boot/epoch、helper 和时钟配对；同步固件导出、runner 的严格事件解码、存储和分析。对完整 IPv4 hit 和 miss，发布版 Firewall 各执行一次 lookup，只有 hit 递增并丢包。DROP 无 lookup；HAL 原生路径单列适用性。保留主路径原有事件、无样本状态、时钟频率和未配对错误。 |
| EXB2 请求超时、串口回包边界不清或 ACK 丢失 | 按 upload / invoke / read / Metrics release 记录阶段与分母。分段读 header 和定长 body，对迟到的同长度应答、断线或 ACK 不明验证真实恢复。一个结局不明的 invoke 不可在同一采样槽盲发第二次；作废该次，重新核验设备身份、boot 与窗口，安全开启新尝试。以 DUT invoke tick 计时，串口耗时单列。 |
| 首批尖峰、奇偶波动及 1 MHz 量化 | 固定固件与输入，在同一 boot 比较首批、后续批、重复 arm/空闲间隔；对 strcmp、matmul 保留按索引排列的数据，可用调整 pacing 区分周期性干扰。用已知持续时间评估计时分辨率与开销，必要时对照已校准的硬件周期计数，保留原 tick、频率、绕回处理与跨模式相同的测量边界。 |
| 矩阵大输入与 Case 热切换 | 分清指令预算、传输 deadline、SRAM/cold 容量和算法错误。上游软件实验证实固定矩阵可在 200,000 步内完成，而 n=26 单轮已超限。需要扩大测试台载体预算时，依据目标输入选择有限上界，保留 verifier、逐访问权限验证和常规网络运行的边界。Case 先预热并验证 A/B、恢复 A active/B staged、持久化 publish intent，再带连续流量发布一次；ACK 不确定先查原 run 的状态和 Trace。[生产者边界证据](https://github.com/nan-mu/libbpf-mcu/blob/917cceb77ec0016820a0b0092916873111004022/.audit/taskbook/mcp/libbpf-mcu/28cf2ffdb9e99b51e63b748b0a602eada63250e9.md) |

网络取数从 [medium_network.rs](https://github.com/nan-mu/xpost/blob/4a84f2e19eedf0f50bf164fa76e121ace0f87320/xpost-test/common/src/exam/medium_network.rs)、[Case](https://github.com/nan-mu/xpost/blob/4a84f2e19eedf0f50bf164fa76e121ace0f87320/xpost-test/common/src/exam/case.rs) 和[发布程序的行为](https://github.com/nan-mu/libbpf-mcu/blob/917cceb77ec0016820a0b0092916873111004022/docs/benchmarks.md)交叉核对。各缺口在 v0.1.3 若未复现，记录旧症状、本轮同条件输出与完整样本；只有可证实的实现缺陷才修改代码。
