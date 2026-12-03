# xpost PR50 · 验证 DEV 固件身份和 EXB2 数据库写入契约

继续在 [nan-mu/xpost PR50](https://github.com/nan-mu/xpost/pull/50) 的 `agent/dev-exb2-repair` 分支交付。审核基线和交接时的 GitHub head 均为 [bdfa917](https://github.com/nan-mu/xpost/tree/bdfa91747adb338ae7434179b31d161c48144ad9)。Gitea 任务书接续 [pr50 的 a7ba3cc](https://gitea.nas.nan-mu.cc/mcp/xpost/src/commit/a7ba3ccfd0cebef72aac1ea76d452ab90808eb53/taskbook.md)。从当前 PR head 核对增量，已修的项目直接验证，其余在这轮修完。沿用 Gitea main `e903a456a8017af6390f5471448a4f887c0c627e` 的[项目术语](https://gitea.nas.nan-mu.cc/mcp/xpost/src/commit/e903a456a8017af6390f5471448a4f887c0c627e/GLOSSARY.md)和[维护者决定](https://gitea.nas.nan-mu.cc/mcp/xpost/src/commit/e903a456a8017af6390f5471448a4f887c0c627e/decisions.md)。

本轮交付三项结果。离线重放能识别跑错固件或缺批的记录；数据库三个入口能在上板前识别会拒收合法批次的长度约束；英文 PR 正文能将读者带到对应 workload 的实测与重建 ELF。已提交的 482 批板测和 PR48 网络归档通过独立复核。本轮应先修校验、重放数据并实跑隔离 PostgreSQL 夹具。具体复现和证据限度见[本轮审核实测](tests/pr50-bdfa917-review.md)。

## DEV 重放应能验证一组时间来自哪次构建

用 `diagnosing-bugs` 和 `tdd` 从报告中已有的重放命令进入。按条件清单确定入选 run、固件 SHA-256、boot、run 数和每 run 的批数。每个入选 run 恰好消费一次。四个主条件各为一个 boot、五个 run、每 run 24 批，两个单批 pilot 单列。校验从归档事实一直追到最终条件分组和计时行。[重放与分组](https://github.com/nan-mu/xpost/blob/bdfa91747adb338ae7434179b31d161c48144ad9/analysis/medium/pr50_replay.py#L231-L251) · [条件清单](https://github.com/nan-mu/xpost/blob/bdfa91747adb338ae7434179b31d161c48144ad9/analysis/dev/hal-strcmp/timing.json)

- 解码同一 run 的两份 NMS1 快照，将 run、boot、固件与清单和采集记录交叉核对。验证起止快照的 epoch、时钟、调用计数及每批在窗口中的次序。沿用采集端对完整响应、通过计数和故障的判据。用既定固定向量独立核对请求摘要、golden 和每批的完整输出摘要。记录里的 `complete`、`golden_match` 和自报批数只能作为一致性检查。[设备快照与校验](https://github.com/nan-mu/xpost/blob/bdfa91747adb338ae7434179b31d161c48144ad9/xpost-test/common/src/exam/exec_bench.rs#L739-L819) · [采集记录格式](https://github.com/nan-mu/xpost/blob/bdfa91747adb338ae7434179b31d161c48144ad9/xpost-test/common/src/exam/exec_bench/dev.rs#L61-L106)
- 在原始档案的独立副本中，分别重现审核记录里的两项反例。补上能区分“读取了快照”和“确实核对了快照”的反例，例如把另一 run 的有效快照放入当前记录。另用两份副本检验固定向量：一份仅改请求摘要，另一份将同一 run 的 golden 和所有批次的输出摘要一起改为同一错误值，保留原有成功标志。每次从正常重放入口确认失败，可定位到 run 和不符字段。失败记录不得进入合格条件统计。用完整归档确认全部主条件及 pilot 正常通过。保留能抓住本次缺陷的回归用例。

## 三个数据库入口必须在采集前识别冲突

用 `diagnosing-bugs`、`tdd` 扩展已有隔离库夹具，实际经新采集准备、只读 preflight、resume 验收。保留规范 DDL 和可识别的历史合格行，正常写入沿用 EXB2 持久化入口。使用正式库时仅限只读。[规范字节长度与行约束](https://github.com/nan-mu/xpost/blob/bdfa91747adb338ae7434179b31d161c48144ad9/xpost-test/sql/protocol_v1.sql#L748-L776) · [共用校验器](https://github.com/nan-mu/xpost/blob/bdfa91747adb338ae7434179b31d161c48144ad9/xpost-test/common/src/db/protocol_v1.rs#L152-L184) · [已有夹具](https://github.com/nan-mu/xpost/blob/bdfa91747adb338ae7434179b31d161c48144ad9/xpost-test/common/src/exam/exec_bench.rs#L1590-L1686)

| 同一 EXB2 字节列上的定义 | 从正常入口应观察到的行为 |
| --- | --- |
| 规范的已验证等式 `= 8258`；另有 `< 8258 NOT VALID` | 该附加约束仍约束新行。三个入口在采样前拒绝，指出受影响的表和约束，并提示用兼容定义新采。原行和两条约束都保留。 |
| 规范等式保留；另有 `<= 8258 NOT VALID` | 所有规范长度都满足附加条件。三个入口通过，新的 8,258 字节合格批次能实际写入，原行保留。 |
| 仅将规范等式替换为 `<= 8258` | 继续拒绝允许短响应的定义。复用上一版四模式、三字段夹具。 |
| 规范库、同契约续跑、已识别的七项 workload CHECK 扩展 | 规范写入与续跑成功；沿用已有 preflight 识别、准备时扩展和扩展前 resume 拒绝的行为。 |

覆盖 HAL、AOT、JIT、rBPF 的 `input_bytes`、`expected_bytes`、`actual_bytes`。本轮处理这些列上直接比较字节长度与整数的附加 CHECK，依实际写入约束和比较语义判断。用一个代表列再改变阈值。规范等式与附加条件同时存在时，附加条件为 `< 8259 NOT VALID` 应能写入合法新行，换成 `<= 8257 NOT VALID` 则三个入口都应提前拒绝。换列、换模式、换约束名或反转等价的比较写法仍应给出相同判断。已有行未扫描与新写入是否受约束是两个不同属性。保留规范中的其他行校验以及兼容附加约束。实现方式和测试组织由执行者决定；此处的验收范围无需通用 SQL 等价证明。

在修前或等价的旧版本夹具上实跑已发现的冲突，记录三个生产入口的各自表现；此前审核实测的是 PostgreSQL 写入失败。修后再验证冲突、兼容正例及旧回归，保留旧行身份、实际写入和失败位置的证据。

## 修正 PR 正文中的固件身份

用 PR48 的 workload、模式、实测 Firmware ELF 和重建记录核对英文正文、机器码说明及其链接。HAL `matmul` 原件为 `9fdc311b…`，重建件为 `c4228bf9…`；正文误用的 `d4f25486…`、`48ac5a08…` 属于 `strcmp`。区分 Firmware ELF 和 AOT workload payload。保留原件与重建件不同对历史反汇编地址的限制。以实际 PR 页面读回为准。[摘要依据](tests/pr50-bdfa917-review.md#固件摘要)

## 哪些数据要重跑

| 触发条件 | 执行与交付 |
| --- | --- |
| 本轮已知三项修复 | 修改后用最终代码从原始归档重放四个输出，在新目录与已提交表比较。逐 run 的身份、计数、时钟与摘要精确核对。记录 Python 版本；浮点标准差的末位差异逐项解释，正文展示精度和排序必须能从样本复算。运行受影响的分析回归、runner 测试和上述数据库集成夹具。预计新增板测为零。 |
| 汇总错误、导出缺件或重放报告身份不符 | 先定位第一个不同的 run、字段和来源。核对固件或条件清单、原始快照、固定输入及可用的只读原件；按查明的原因修复读取、导出或派生表。保留原始观测与旧 run 身份，重新计算全部受影响的统计和结论。 |
| 确认必需的 HAL `strcmp` DEV 原始证据无法恢复，或修复实际改变了被测固件、输入或计时边界，使现有板测不能回答原问题 | 在原有 DEV 入口执行受影响条件所需的最小复测，记录触发证据、条件、构建、输入、boot、新 run、样本结构及完整 golden。验证五个 run 均值间的波动时须保留足以复算该条件的完整重复；一个冒烟批次只能验证连通性和功能。按构建和 boot 分开报告，保留历史 run 和失败尝试。 |
| 发现正式测量契约或正式原始证据失效，且只读恢复后仍需要重采 | 在开放 PR 列明受影响的 suite、模式、workload、计划键、失效理由、可复用数据、所需采样量、执行入口与验收条件，交维护者单独安排。PR50 正式实验新增数和执行数均为零；`run = ["all"]` 对应档位 4。 |

[原始完整目标](https://gitea.nas.nan-mu.cc/mcp/xpost/src/commit/f808e3ded0054ae59a13df2a71e8cd515dc677fc/taskbook.md)中的 DEV 与正式分派、正常 HAL 修复、完整响应、网络窗口及 Trace、Full 与 scale 首批/奇偶分析、两个零批失败的关联重试、322 键回执对账，沿用其[已有验收与证据范围](https://github.com/nan-mu/xpost/blob/bdfa91747adb338ae7434179b31d161c48144ad9/.audit/taskbook/mcp/xpost/a7ba3ccfd0cebef72aac1ea76d452ab90808eb53.md)。若本轮改动触及其依据，复验受影响部分。跨 boot 方差、逐包损失位置和组件独立耗时继续按现有观测边界表述。绘图另开 PR。

## 独立模型验证要求

交给未参与实现的 Reviewer，在最终 GitHub 代码提交上执行 `code-review`。提供本版、前两版任务书、原始档案和隔离夹具入口。让 Reviewer 独立重建一个 RAM run 的清单、两份快照、固定 golden 与计时；从正常重放入口检查固件、缺批、快照以及请求或 golden 摘要不符的反例。从实际数据库入口核对同表附加冲突、兼容正例、改变阈值的判定及上一版单项替换。确认英文 PR 正文中的两对固件身份、来源和正确的 workload。

用 `pr` 更新同一条英文 PR 及现有审计记录，给出实际命令、运行版本、反例修前修后结果、四表比较、复用证据、实际重采数及原因。逐项报告通过、失败或阻塞。执行者直接修复本轮发现的同类问题并复验受影响部分，直至交付条件成立，或记录具体阻塞和可继续的工作。发布前核对最后一次相关修改已经过独立复核。PR50 保持开放，合并由维护者决定并执行。
