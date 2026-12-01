# PR48 审核复现 · 验收查询会接受哪些缺证据的样本

受审 xpost 提交为 `1ab06ab3fd676badb63f5aa09dc0fd3dd290b618`。以下三组对照在隔离 PostgreSQL 16.2 下按该版本的 `xpost-test/sql/protocol_v1.sql` 建库。执行该版本的导出 SQL 和从 `medium.rs::attempt_rows` 提取的对账 SQL。这里记录旧行为，供回归测试设计使用。

| 对照 | 实际观察 |
|---|---|
| Just TX Trace 写入一次有效 JTX1 发包、TX/RX 捕获元数据和一条已通过的分析记录，同一 pcap 仅包含该次发包。设备原始 Trace 关联、模式 Trace 数据行、RX 包事实数均为 0。 | Full 查询给出 `qualified_count=1`，runner 对账 SQL 也接受。证明这两条读回路径可接受缺证据样本。 |
| HAL/matmul 使用发布端 2×2 输入及期望、100 批 × 3 轮、匹配的时钟和运行配置。先确认两侧接受，再仅改 `hal_exec_bench_config.profile_hash`。 | runner 对账拒绝。Full 查询仍计 1，仍显示计划哈希前缀 `4c93f69a060e`，运行配置前缀为 `ad9d457d9e9b`。 |
| 独立 XPOST Full 按相同 revision 和 24 项绑定创建两个 UUID 不同的 plan。对照组用同 plan 的 AOT/matmul 重复 1、2，再将重复 2 替换为第二个 plan 的完整 run。 | 两次调用独立 SQL，两个键的合格数都分别为 1。混用后两个入选记录的 plan UUID 不同。旧导出中实际列出的 plan 只有一个。 |

上一轮 Formal Full 的 645 个导出键与预期枚举吻合。以 160 个已导出的 run 均值复算 32 个柱高及样本标准差，结果与 PR 数值表一致。另以固定 libbpf-mcu v0.1.3 的 C 源码在主机生成规模扫描的 22 种完整响应，与 1,320 批的输出摘要相符。这些是旧数据及旧行为的审核记录。此次审核未重跑硬件，也未连接正式台架库。新任务的样本均须由修复后的一轮板上执行产生。[受审查询](https://github.com/nan-mu/xpost/tree/1ab06ab3fd676badb63f5aa09dc0fd3dd290b618/analysis/medium) · [受审采集器](https://github.com/nan-mu/xpost/blob/1ab06ab3fd676badb63f5aa09dc0fd3dd290b618/xpost-test/common/src/exam/medium.rs#L905-L988)
