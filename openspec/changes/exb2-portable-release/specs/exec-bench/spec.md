# 独立 XPOST EXB2 采集

## ADDED Requirements

### Requirement: 以指定 Release 部署三个后端

Agent SHALL 使用 `libbpf-mcu v0.1.2` 正式归档的已验证 payload 和布局，按目标 Firmware ELF 绑定 XDP ELF。使用发布产物完成部署，workload 的编译仍由生产者负责。

#### Scenario: 从正常入口计划并装载 workload

- **WHEN** 独立 EXB2 为三个模式预检七个 workload。
- **THEN** 21 个组合各有可核对的 Release commit、归档 SHA、Firmware ELF SHA、最终 XDP ELF SHA 和目标 slot。设备端采集关联实际使用的身份。

#### Scenario: 发布输入或目标布局不符

- **WHEN** 归档或索引成员校验失败，或目标 slot、容量、后端与计划不符。
- **THEN** 预检报告具体的 mode、workload 和不符项，设备写入计数为零。

### Requirement: 只写入已变化的部署内容

Runner 和 Agent SHALL 根据已证实的设备、固件和镜像身份复用部署，并分别报告准备动作的次数与耗时。

#### Scenario: 从空的或不匹配的设备状态运行三个模式

- **WHEN** 执行一轮正常采集，设备始终处于该采集的独占操作范围，且未发生部署失败。
- **THEN** 两种 carrier 各至多写一次。AOT 切 JIT 复用 native Firmware ELF。同一计划镜像若已随 Firmware ELF 安装，runner 直接复用。准备过程不写入未计划的占位镜像。连续 repeats 期间身份持续有效时，复用部署，不重复进入下载模式、重启、装载或切换已驻留镜像。每次 invocation 仍可按现有协议取得调用租约。

#### Scenario: 恢复和设备身份变化

- **WHEN** 复测时已有经确认的匹配 Firmware ELF 和 XDP ELF。
- **THEN** 复用两者。仅 XDP ELF 不匹配时保留匹配的 Firmware ELF。若冷区匹配而当前执行镜像不同，先确认目标镜像已装载并将被调用。设备会话或身份无法确认时，先恢复并核对身份，再决定需要的操作。计数区分固件写、冷区写、下载模式进入或重启、SRAM 镜像装载和部署切换。

### Requirement: 性能证据由 DUT 生成

Firmware SHALL 记录单次 EXB2 invocation 的执行区间与计数。Runner SHALL 以固件证据和独立期望缓冲区验收 batch。

#### Scenario: 完整 batch 和主机传输延迟

- **WHEN** 固件接收完整的固定 workload 请求，执行一次 invocation 并返回响应。
- **THEN** 结果包括固件产生的起止 tick、时钟域、频率、boot 和原始计数证据。区间在引擎调用前后取值，覆盖内部三轮，部署和传输在区间外。延后主机读取同一次 invocation 的回复，不改变 DUT 时间。一次成功结果要求 `XDP_PASS` 和逐字节匹配 8,258 字节期望输出。按样本顺序校验区间在同一 boot、epoch 和 Firmware ELF 的 arm/freeze 窗口内，起止有序、区间不重叠。

### Requirement: 分帧错误可诊断，失败项可安全恢复

串口读线程 SHALL 保留同一行的所有分片。Runner SHALL 保留失败证据，以新的 run 复测可恢复的缺项。

#### Scenario: 回复头跨越一次读轮询超时

- **WHEN** 普通回复行或 EXB2 二进制回复头在两段之间遇到读轮询超时。
- **THEN** 主机在完整行到齐后正确匹配回复。二进制回复的 body 按声明长度完整归属到该帧。

#### Scenario: 真正超时或迟到回复

- **WHEN** 上传、调用或读回未在请求期限内完成，或一个超时命令的回复随后到达。
- **THEN** 记录失败阶段及适用的 batch 编号和 offset。调用超时保留未知结果。停止该 run 的 EXB2 命令。迟到回复不能充当后续 batch 的证据，即使回复类型和长度匹配。恢复并确认串口、部署与 Metrics 状态后，只复测当前计划的缺失项，保留原记录和 `retry_of` 链接。复测失败仍保留该项为缺失。

### Requirement: 所有计划项均有合格的数据库结果

本任务沿用已有 Full 口径进行 HAL 对照。AOT、JIT 和 rBPF 的每个七项 workload 均采五个合格 run，每 run 100 batches，每 batch 三轮。Runner SHALL 使用 Protocol V1 的 append-only 准备路径。采集结果追加到 `experiments.release`。

#### Scenario: 预检发现已有表不兼容

- **WHEN** 正式采集前发现非空 schema 中有不兼容的表或写入契约。
- **THEN** 报告具体冲突，在任何设备写入前停止。已有表和数据保持原样。空 schema 仍可按现有 append-only 流程初始化。

#### Scenario: 正常采集和读回

- **WHEN** 从普通 `./xpost-test` 入口完成采集并读回数据库。
- **THEN** 按持久化采集计划读回 105 个 `(mode, workload, repeat)`。每项对应一个身份匹配的合格 run，共 10,500 个合格 batch。每个合格 run 的同一 boot 与 Metrics 窗口内，实际调用及 PASS 数各为 100，其他动作数为零。证据保留原始 ticks、clock 元数据、预期与实际缓冲区及实际部署身份。已有 HAL 数据仍可读。

#### Scenario: 计划项仍缺结果

- **WHEN** 任一计划项只有失败记录、未采集、产物不符或存在多条合格结果。
- **THEN** 汇总报告列出具体缺项或冲突，采集不会报告整体验收成功。历史失败及其他已合格的结果仍可读。
