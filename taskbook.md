# xpost PR50 · 补齐网络与计时验收，修复数据库契约检查

继续在 [nan-mu/xpost PR50](https://github.com/nan-mu/xpost/pull/50) 的 `agent/dev-exb2-repair` 分支交付。审核对象是 [7f456fed](https://github.com/nan-mu/xpost/tree/7f456fed62edc4eea0e58b9410e8dc5067ef780b)。首轮审计采用 Gitea `c1f680ac`，遗漏了[上一版完整任务书 f808e3de](https://gitea.nas.nan-mu.cc/mcp/xpost/src/commit/f808e3ded0054ae59a13df2a71e8cd515dc677fc/taskbook.md)的历史逐批分析和网络验收。这一轮在现有 PR 上修代码、补证据，并更新英文 PR 正文和现有审计记录。

沿用同一个 worktree 或从当前 PR head 继续。任务书分支为 Gitea `mcp/xpost:pr50`。已有板测直接复用，正式矩阵、计划键、调度与正式库保留原状。档位 4 对应 `run = ["all"]`；本轮使用历史数据和隔离 PostgreSQL 夹具，正式实验新增与执行均为零。绘图另开 PR，PR50 保持开放，由维护者决定并执行合并。[项目术语](https://gitea.nas.nan-mu.cc/mcp/xpost/src/commit/e903a456a8017af6390f5471448a4f887c0c627e/GLOSSARY.md) · [项目决定](https://gitea.nas.nan-mu.cc/mcp/xpost/src/commit/e903a456a8017af6390f5471448a4f887c0c627e/decisions.md)

## 1. 让三个数据库入口识别测量契约变化

用 `diagnosing-bugs` 和 `tdd` 从现有 PostgreSQL 集成夹具开始。当前普通 CHECK 匹配器比较约束涉及的列，workload 白名单另行解析。审核发现一个可独立裁决的反例，旧版数据库实测留给本轮完成。[校验位置](https://github.com/nan-mu/xpost/blob/7f456fed62edc4eea0e58b9410e8dc5067ef780b/xpost-test/common/src/db/protocol_v1.rs#L152-L181) · [规范 DDL](https://github.com/nan-mu/xpost/blob/7f456fed62edc4eea0e58b9410e8dc5067ef780b/xpost-test/sql/protocol_v1.sql#L748-L776)

1. 在隔离库建立规范 schema，保留一条可识别的历史记录。仅把 `release.hal_exec_batch.actual_bytes` 的长度约束从 `octet_length(actual_bytes) = 8258` 改成 `<= 8258`。保留列定义、其他约束和原行，使唯一差异是短响应现在满足长度谓词。记录旧版从正常入口的实际表现。
2. 修复生产共用的校验路径。分别经新采集准备、只读 preflight、resume 访问同一夹具。三者均须在接受不兼容存储或写入采集结果之前返回可定位的错误，说明受影响实验须在兼容定义下新采。核对旧记录和已有约束仍在。另用规范定义验证合法收集和同契约续跑。保留 PR48 已识别的七项 workload CHECK 扩展，核对 preflight、准备、resume 各自原有行为。
3. 沿规范 DDL 检查同类完整性约束，覆盖其他执行模式和 EXB2 输入、期望、实际响应长度的对应定义。实现方式由执行者决定。PostgreSQL 会重写谓词文本，验收以数据库实际定义及行为为准；正常生成的规范库应通过。只匹配列、约束名或硬编码 HAL 单例都不能解决同类缺陷。给出实际运行的夹具、命令和修复前后结果。正式库只读。

## 2. 按真实发送窗口交付网络结果

在 PR 的 `analysis/` 交付可从入选 run 复算的网络分析，用 `diagnosing-bugs` 追踪源记录到结果。复用[网络基线](tests/network-baseline.md)定位数据；[本次审核抽样](tests/pr50-review.md)给出独立对照。沿用现有导出及统计程序，交付复算入口、run ID 或可还原入选集合的索引、字段和单位。查实统计或采集错误时修对应路径，用归档输入或隔离夹具复验。

- Firewall、Just TX 全负载档逐 run 用成功提交数除以该 run 主机发送窗口，给出目标与实际包率的偏差。正文集中展示 4,000 包/s 的四模式比较，每格为三个负载 run 的等权平均。Firewall 合法送达以唯一匹配合法探针数除以已提交合法数，目标键计数增量除以已提交非法数。Just TX 说明回收截止、去重、捕获资格，给出有效回包数除以发送窗口的吞吐，以及相对于已提交数的丢失比例。分别陈述主机提交、设备观测和接收端回包；没有同探针证据的损失位置保留为未知。
- Just DROP 逐 run 对齐带标签入口与正常 DROP 计数。对 16 条网络 Trace 按 run、boot、probe、时钟和事件字典核对 Firewall hit/miss、Just DROP 和 Just TX 的动作。用同一条 Trace 内的事件差报告可比区间，标明 HAL 的 socket 起点和 XPOST 的 driver 起点。单探针结果只解释该次路径，负载统计取独立负载 run。可引用现有只读解码结果和归档摘要，保留让审阅者能定位原字节的 run ID。

## 3. 写清 HAL 修复解释了哪些时间差

复用[PR48 计时基线](tests/hal-exb2-baseline.md)和[本轮审核记录](tests/pr50-review.md)。保留全部样本的主结果。按 run 和 sample_index 单列首批、后续奇偶批，给出含首批与去首批时各 run 均值的样本标准差，说明奇偶编号从哪一批开始。将固定输入 Full 与 scale 分开。在 2×2、4×4、8×8 三档用同输入对照，量出首批对小矩阵差距的贡献，并检查其余批次是否仍然倒挂。

结合现有计时边界、校验、循环、结果发布及反汇编，分别回答均值、run 间波动和排序。注明历史 HAL 重建 ELF 与原件的摘要差异。对四组 DEV 条件报告单 boot、首批权重和计时步长。把可观测的收益归到实际测过的构建组合。屏蔽中断后仍出现慢批，历史记录缺少逐批 ISR 计数；各组件的独立耗时及跨 boot 稳定性按证据限度报告。已有修复经过正常 HAL 固件路径和完整 golden 复验，直接引用。

## 独立模型验证要求

将本版、上一版完整目标、最终 GitHub head、原始数据路径和夹具入口交给未参与实现的 Reviewer 执行 `code-review`。先核对分析的一个原始发送窗口、一条 hit 和一条 miss Trace、历史批次及数据库单变量反例，再核对覆盖范围。配置包率、目标键汇总、首批剔除后的均值或绿色单元测试各自只能回答对应的问题。若修改了原始证据涉及的逻辑，说明影响哪些旧结论，复验受影响的部分。

用 `pr` 更新开放的英文 PR，附代码位置、可复算数表、红绿夹具、独立审查对象与结论。按最新任务书提交逐项标明已经复用、本轮验证和仍未知的结论。沿用原审计中已经核实的 DEV/正式分派、完整响应、两个零批失败及各自重试、322 键仅回执丢失的对账，注明各自证据来源。遇到数据与参考值不符，追到具体 run、分母、窗口或版本并报告原因，不按参考数值调整原始样本。
