# xpost PR50 · 用 DEV 修复已有实验

PR50 通过 DEV 排查和修复现有实验。唯一新增的板上诊断对象是 ESP32-C3 上固定输入的 HAL `strcmp`。用 PR48 的历史 HAL 和 AOT 作对照，同时解释 `strcmp`、`matmul` 在小输入上出现的倒挂。本轮正式实验新增数、运行数均为零。

## 从 DEV 开工

从 [nan-mu/xpost](https://github.com/nan-mu/xpost) 最新 `main` 建独立 worktree 和分支，交付目标是开放的 PR50。历史基线为 PR48 合并提交 `8496634aaf3f48b0683b590f02ced013f25aa087`。PR49 已关闭，未合入。其[临界区实现](https://github.com/nan-mu/xpost/blob/9e66607fb64f7c59d93d34ab0132c2b5ce21e014/examples/exec_bench_hal/src/firmware.rs)可供参考。

维护者所称“4”是触发全部正式实验的档位。已核实的 runner 源码使用 `run = ["all"]` 分派到 `Volume::All`；配置解析器没有数字 `4` 这个选择值。TR3000 的入口为编译时选定配置后运行裸命令 `./xpost-test`。[配置校验](https://github.com/nan-mu/xpost/blob/8496634aaf3f48b0683b590f02ced013f25aa087/xpost-test/common/src/config.rs) · [入口分派](https://github.com/nan-mu/xpost/blob/8496634aaf3f48b0683b590f02ced013f25aa087/xpost-test/common/src/main.rs)

- 在原有 `run = ["dev"]` 入口实现可单独选中的 HAL EXB2 诊断。当前 `run_dev` 固定执行 just_tx、just_drop、firewall 三个 HAL 网络冒烟。保留它们原有的使用方式，让本轮 DEV 只刷所需的 `strcmp` 固件。选择和调度细节由实施者决定。[现有 DEV](https://github.com/nan-mu/xpost/blob/8496634aaf3f48b0683b590f02ced013f25aa087/xpost-test/common/src/exam/dev.rs)
- 在 [profile.toml](https://github.com/nan-mu/xpost/blob/8496634aaf3f48b0683b590f02ced013f25aa087/xpost-test/profile.toml) 选择 DEV，重新构建、部署 runner，实机记录确认选中了 DEV 和正确的 Firmware ELF。复用已有 EXB2 样例、独立 golden 和 Agent 批传输。DEV 证据单独保存，不需要正式 PostgreSQL 写入器。当前 standalone 配置含 Full 和多模式，直接运行会扩大范围。[standalone 配置](https://github.com/nan-mu/xpost/blob/8496634aaf3f48b0683b590f02ced013f25aa087/xpost-test/config/exec_bench.toml)
- 正式矩阵、键和调度保持原有范围。不得给正式档添加诊断、注册新的正式实验、启动或恢复 Full、Medium 或 standalone 正式采集，也不得把 DEV 结果登记为正式合格 run。可以用只读计划、源码差异或分派测试核对计划成员及数量，验证 DEV 不会落入正式路径。

## 定位、修复、复验

1. 取[历史基线及样例摘要](tests/hal-exb2-baseline.md)。对照只读复用。本轮的新增板测仅用 HAL `strcmp`；AOT、普通 HAL 对照、矩阵乘法及网络实验均无需重跑。先用最少的 DEV 批次验证输入身份、计时钟与完整响应，再针对能区分当前解释的观察采样。
2. 建议先验证计时窗口内的可屏蔽中断。让临界区包住“第一次读钟 → 同步 execute → 第二次读钟”，保存并恢复原中断状态。串口收发、日志及诊断计数放在区间外。用固件反汇编检查边界，在板上验证屏蔽期间计时钟仍前进。异步串口服务位于回调外层，先查窗口内的实际切换或抢占路径。保留原任务语义、输入校验和完整结果发布。
3. 用 `diagnosing-bugs` 沿证据选择排查路线。除了中断，可以查定时器和调度、频率与计时分辨率、启动及首批效应、奇偶批、代码布局、额外的校验或重复工作。允许在 DEV 加临时观测、更换隔离手段、做少量必要的定向复验。多项同时变化时，只把观察归于组合效果。若第一种做法无改善，利用已取得的数据继续区分下一项可信原因。
4. 对证实的现有缺陷，本 PR 直接修到实际调用路径，并用 DEV 调用修复后的同一实现。计时边界错误就修计时；实现做了多余工作就修实际工作量，保持完整响应；调度确实污染测量就采用有依据的隔离。更换边界或中断策略时分别标注新旧口径。如果变化仅发生在 DEV 特制快路径、正式使用的实现仍含已知缺陷，不能作为已修复交付。对仍不能归因的现象，给出已排除项、证据限制和下一项可区分原因的观测。
5. 交付紧凑、可复算的 DEV 样本。保留相同固定输入、三轮/批及每批全部 8,258 字节的 golden 核对。用逐 run 均值比较耗时，以多个 run 均值的样本标准差与变异系数比较波动。历史每 run 100 批、共五个 run；DEV 的样本量由排查需要决定，并报告实际 run 数、每 run 批数、boot 以及与基线口径的差异。过短样本不足以判断时可在 DEV 补足。保留首批和慢批，另列首批、后续奇偶批与量化步长。均值下降与波动收窄分别判定，无改善和退化如实记录。

## 解释两种 workload 的排序

从[固定输入和规模数据](tests/hal-exb2-baseline.md)起步，用 `diagnosing-bugs` 分别追踪 `strcmp` 与 `matmul`。HAL 作为原生基线应能代表合理优化的 MCU 实现；小输入的倒挂值得逐项解释。不得以“HAL 必须胜出”筛选样本或改变功能。

- 沿实际测量固件标出两个时钟点，列出其间双方各自执行的输入校验、计算、结果写入、调用与调度开销。AOT 的引擎调用也可执行内部校验和结果发布；从发布程序和目标代码逐项确认。盘点双方计入的实际工作后，再判断哪个时间量可以横向比较。
- 对 `strcmp` 核对两串内容、长度、首次不同字节或终止符、实际访问字节数，以及 Rust 与 AOT RV32 循环、边界检查和调用开销。用新板测回答波动能否收窄、均值差是否仍在，两问分开回答。
- 对 `matmul` 复用现有 2×2、4×4、8×8 的记录。核对输入和完整输出、校验扫描、临时数组初始化、循环顺序、结果发布及对应机器码。比较固定开销与随规模增长的工作量能否解释排序翻转。反汇编需对应已测 ELF 或有依据的可复现构建。若证据仅支持某种解释，写明还缺哪一项观测。两种 workload 的对照直接复用 PR48。本轮不新设对照组，不另跑矩阵乘法，新增采样仅限 HAL `strcmp` 的定向 DEV 复验。

## 实验可靠性、数据库和交付

- 对照 [PR48 实验索引](https://github.com/nan-mu/xpost/blob/8496634aaf3f48b0683b590f02ced013f25aa087/analysis/medium/6d1f8dcd-1b41-4a65-a5cf-990683f69267/README.md)和 [issue 40](https://github.com/nan-mu/xpost/issues/40)。报告每套已覆盖和仍缺的条件，区分首次成功、零批中断后的真实重试、只丢终端回执的对账恢复。保留失败 attempt、retry 关联和已落盘批次。就有证据且属于已有实验的故障完成针对性修复，以 DEV 或隔离夹具验证；留存仍需以后正式采集的清单。
- 找到数据库迁移提示的触发选择、原文及代码分支，用只读证据或隔离环境复现。将“表定义变更后，受影响实验须用新采数据验收，旧行不能迁入充数”作为兼容性规则，在隔离夹具中验证。若需要正式重采，列入后续清单，由维护者另行安排。同一契约下的中断恢复及 PR48 七项 workload CHECK 扩展分别说明。修正已确认会误导使用者迁移旧行的提示或行为，覆盖新采集、preflight 和 resume 中实际受影响的入口。当前不改动正式库结构或数据，不为验证而启动正式采集。
- 开放的英文 PR 中链接原始 DEV 记录、run/boot、固件和输入身份、构建与采集命令、计时边界及可复算数字表。逐项列出复现、根因或证据限度、实际修改、修后验证、未解问题。独立 Reviewer 用 `code-review` 核对正式档零增量、DEV 分派与实机记录、完整响应、失败重试及新旧口径。仅有功能冒烟、编译成功或一份后续修复建议均不足以验收已确认的缺陷。
- 维护者本人决定并执行合并，Agent 交付开放 PR，不启用自动合并。维护者合入后，再审核剩余问题是否值得另开修复 PR。绘图在实验和后续问题处理完成后另开专门 PR。

项目术语与长期决策见固定版本的 [GLOSSARY.md](https://gitea.nas.nan-mu.cc/mcp/xpost/src/commit/e903a456a8017af6390f5471448a4f887c0c627e/GLOSSARY.md) 和 [decisions.md](https://gitea.nas.nan-mu.cc/mcp/xpost/src/commit/e903a456a8017af6390f5471448a4f887c0c627e/decisions.md)。
