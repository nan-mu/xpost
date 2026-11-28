# 跑通三个 XPOST EXB2 模式

开发仓库为 `nan-mu/xpost`。从最新 `origin/main` 创建独立 worktree 和分支，交付以 `main` 为 base 的新 GitHub PR。调查基线为 [XPOST c6d14bd](https://github.com/nan-mu/xpost/commit/c6d14bdd4083b1ab4b34d568ccd4bbf6b4ccef72)。任务书仓库的 `main` 基线为 `87b4a88201e6f155f2b8d5d350a345157962f2ee`。使用该版本的[术语](https://gitea.nas.nan-mu.cc/mcp/xpost/src/commit/87b4a88201e6f155f2b8d5d350a345157962f2ee/GLOSSARY.md)与[可比性决定](https://gitea.nas.nan-mu.cc/mcp/xpost/src/commit/87b4a88201e6f155f2b8d5d350a345157962f2ee/decisions.md#exb2-native-hal-baseline-2026-11-28)。

## Goal

从现有 `xpost-test` 的独立 EXB2 入口，用 `libbpf-mcu v0.1.2` 跑完 ESP32-C3 上的 AOT、JIT 和 rBPF。结果应能与既有 HAL 数据按相同 workload、请求与计时口径对照。[变更范围](openspec/changes/exb2-portable-release/proposal.md)界定本轮影响。[验收规格](openspec/changes/exb2-portable-release/specs/exec-bench/spec.md)定义完成条件。[设计](openspec/changes/exb2-portable-release/design.md)说明产物绑定、设备复用、串口故障恢复与 DUT 计时的实现路径。

## 执行顺序

1. 用 `implement` 接通发布产物到正常 Agent 预检、绑定和部署路径。复用[归档检查](tests/v0.1.2-archives.md)以及[宿主 C 输入与期望值检查](tests/v0.1.2-host-vectors.md)。以相同归档与向量作输入，验证剩余的绑定和真机行为。
2. 用 `diagnosing-bugs` 修复设计中指出的串口半行问题和 run 恢复缺口。用 `tdd` 从现有串口和独立 runner 入口覆盖分片超时、迟到回复、Metrics 会话清理和失败项复测。先复用现有测试工具，再补现有测试会漏过的反例。
3. 用 `implement` 接通独立 Full 采集、部署复用和 DUT 证据留存。从 `xpost-test/profile.toml` 选 `exec_bench`，在 `xpost-test/config/exec_bench.toml` 选 `aot`、`jit`、`rbpf` 与 Full。按仓库流程构建并部署 runner，在 TR3000 上运行裸 `./xpost-test`。先完成预检和代表性真机验证，再正式采集。复用 [Full 的 append-only 路径与数据库回归](https://github.com/nan-mu/xpost/blob/c6d14bdd4083b1ab4b34d568ccd4bbf6b4ccef72/xpost-test/common/src/exam/exec_bench.rs#L228)。

## 独立模型验证要求

让独立 Reviewer 用 `code-review` 从最终 head、正式入口和原始证据核对下列问题。用同一份规格判断 Spec 和 Standards。实施者提供归档及绑定摘要、设备操作计数、原始 DUT 证据与数据库读回结果。Reviewer 对每项给出通过、失败或阻塞，记录所审版本、角色和可定位依据。

- **产物确实被执行。** 从 Release 归档追到 Agent 生成的 XDP ELF、实际装载的镜像和运行记录。若只改版本字符串、重新编译 workload、只校验独立工具输出或把 AOT/JIT/rBPF 的证据混用，产物验收失败。
- **设备写入由身份变化触发。** 检查同一 Firmware ELF 从 AOT 切到 JIT、同一镜像连续取样和恢复时的写入计数。匹配身份仍重复烧录，或仅凭 profile 名跳过写入，都不合格。
- **证据来自 DUT。** 从固件测点追到 PostgreSQL 的 ticks、频率、boot、epoch 和计数。用串口或 HTTP 往返时间充当执行时间、由上传次数推算调用次数、把预热计入样本，这些实现均不满足验收。
- **失败路径可区分。** 对照分片头、迟到的同长度结果、invoke 超时与 Metrics 清理 ACK 丢失。核对执行者如何确认恢复与何时复用部署。读回数据库，检查同一 workload 和 repeat 在两个模式均失败、复测再次失败及存在旧采集记录时的行为。旧记录和迟到回复均不能补足本次矩阵。

## 交付

用 `pr` 方法提交一个开放、待维护者审核的英文 PR。给出实现摘要、目标设备与产物身份、实际采集结果、部署操作计数及耗时、DUT 时钟口径和独立复核结论。基于数据库读回，为七个共同 workload 提供与现有 HAL 数据可比的 DUT 计时结果，标出计时边界和适用的 run ID。使用仓库现有审计位置记录原始证据。交付 PR 由维护者审核并决定合并。

## 澄清记录

### 2026-11-29 HAL 对照

**问题**

既有 HAL 计时包含 EXB2 校验和响应发布。
XPOST Full 只测引擎调用。
交付可否按各自边界并列七项结果？
是否需要追加匹配计时边界的 HAL 采集？

**答复**

并列现有结果。
注明各自的计时边界。
注明对应的 run ID。

### 2026-11-29 PR 发布渠道

**问题**

宿主要求使用 T3 的 PR 工具。
技能要求使用 Magpie 的 PR 工具。
本轮可否使用 T3 的 PR 工具？

**答复**

使用 Magpie 发布 PR。
