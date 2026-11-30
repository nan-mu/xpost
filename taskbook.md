# xpost 使用 libbpf-mcu v0.1.3 修复缺项并全量重跑

在 `nan-mu/xpost` 完成修复，使用正式 Release v0.1.3，在 ESP32-C3 和 TR3000 上重新执行全部现役测试与实验。包括过去已合格、失败、只跑了一部分及从未启动的项。HAL 使用本轮构建并实测的原生固件。所有 XPOST 实验使用同一上游发布。主交付是可以从数据库、原始样本和代码独立复算的一组新结果。

**本轮执行授权。** 维护者一次性委托执行者决定修复方案、修改 xpost、构建所需固件、部署到现有测试台架、写入新的实验记录，在修复与预检通过后直接开跑。失败时继续诊断、修复、复验并补齐；阶段间自行推进。交付开放的英文实现 PR，由维护者决定合并。这次授权仅适用于本任务。

**实现起点。** 新建独立 worktree 和 `agent/` 分支。起草时 [PR #47](https://github.com/nan-mu/xpost/pull/47) 尚开放，其 [head](https://github.com/nan-mu/xpost/tree/4a84f2e19eedf0f50bf164fa76e121ace0f87320) 含 portable EXB2、串口恢复和定向重试，main 为 `c6d14bdd4083b1ab4b34d568ccd4bbf6b4ccef72`。若该实现已合入，从更新的 main 起步并以 main 为 base；若仍开放，基于最新兼容的 #47 head，开一个以其工作分支为 base 的堆叠 PR，可立即实施。若已关闭而实现尚未整合，从 main 在本分支引入所需改动。保持 #47 原分支独立。本轮承接尚未实现的矩阵三后端接入，统一更新整套发布输入。上游推进时核对实际差异，记清最终 base、实现 SHA 和采集身份。共享语义以 Gitea main `87b4a88201e6f155f2b8d5d350a345157962f2ee` 的[术语](https://gitea.nas.nan-mu.cc/mcp/xpost/src/commit/87b4a88201e6f155f2b8d5d350a345157962f2ee/GLOSSARY.md)及 [HAL 基线约定](https://gitea.nas.nan-mu.cc/mcp/xpost/src/commit/87b4a88201e6f155f2b8d5d350a345157962f2ee/decisions.md#exb2-native-hal-baseline-2026-11-28)为准。

## 从修复到全部测试完成

1. 读[修复设计](openspec/changes/full-release-rerun/design.md)，用 `diagnosing-bugs` 将既有失败定位到实际阶段。用 `implement` 和 `tdd` 把修复接入正常 Agent、runner、设备和数据库。先锁定[本次正式发布](tests/release-assets.md)。用主机或隔离 PostgreSQL 验证坏输入、旧 schema、恢复和全量假通过，再用最短代表性板测区分部署、执行和采集故障。先导取得自己的实验标识。
2. 建立测试清单，逐项注明入口、target/feature 和实际结果。从各现役 workspace 的 Cargo 配置、测试目录、[仓库规则](https://github.com/nan-mu/xpost/blob/4a84f2e19eedf0f50bf164fa76e121ace0f87320/AGENTS.md)、既有 PR 运行记录及本轮 diff 枚举全套。包括 runtime、ELF/绑定、构建、rBPF、Agent、Serial、runner 的单元/集成测试、带真实依赖的 PostgreSQL 测试、现役固件配置的构建与设备检查，及修复涉及的 feature。遍历实际 target/workspace；根目录单次 `cargo test` 无法覆盖全部。Mac 主机测试使用实际 host target，串口覆盖 `dev,client,server`，核对 dispatcher 并执行 `bash xpost-test/docker-toolchain-resolve.sh`。在隔离环境显式运行需依赖的 ignored 测试，报告筛选、失败及原因。模拟器可用于定位。设备合格样本由真实台架产生。
3. 从各现役入口重跑。在 `dev` 运行 HAL smoke，留命令、设备身份和数据面结果，保持正式数据库不变。两阶段 Medium 使用一个新的 Medium campaign 并单独对账。独立 `exec_bench` 走 Medium 与 Full 两档，分别记录本轮 HAL 与 XPOST 的运行；保留 XPOST Full 的新 plan UUID，其他路径按新 run ID 清单读回。另为正式 `all` 建一个新 campaign。各自对照[采样规格](openspec/changes/full-release-rerun/specs/evaluation/spec.md)验收。已有通过记录只供对比；次优先级的输入规模实验排在主采集之后，本轮一并交付。
4. 在对应 worktree 配好 Wi-Fi 构建输入、依赖、TR3000 的 `/root/.db` 与隔离测试库。Mac 在 `examples/exec_bench_hal` 执行 `cargo build-hal-all`，按现有 profiles 构建其余需要的 Firmware ELF。准备 Docker dispatcher；在仓库根运行 `cargo run --manifest-path xpost-agent/Cargo.toml -- preflight --inventory` 及相关 profile 预检。在 `xpost-agent` 目录以前台 `cargo run --release --locked -- serve --bind 0.0.0.0:9240` 服务于可信台架网，保持设备独占。以 [runner 流程](https://github.com/nan-mu/xpost/blob/4a84f2e19eedf0f50bf164fa76e121ace0f87320/xpost-test/procedures/medium.md)为入口，使用修复后的版本身份和计划。预检只读，正式库有历史数据，保留原记录与原计划恢复语义。
5. **正式触发。** 修改 `xpost-test/profile.toml` 的编译期选择。每次选择或阶段变化，在仓库根执行 `./xpost-test/scripts/xpost-test.fish`，脚本负责构建、上传并在 TR3000 运行裸命令 `./xpost-test`。先走 `db-preflight`，再走 `all-plan`；阶段一 `medium_stage="hal-aot"`，先 `all-preflight` 后 `all`，首次不设置 resume ID。记录、对账并发布阶段一证据；阶段二 `medium_stage="jit-rbpf"`，用阶段一新建的 `medium_resume_id`，重做本阶段预检并运行 `all`，含单独的 AOT Case。已审过的旧版本、当前默认的独立 `exec_bench`、短时 smoke 都不能代替此入口。仅正式 Full 的网络发送与观察窗口就需要约四小时，预留部署、采集及恢复时间。
6. 发生故障时先保存原 run，再核查写库结果、boot/epoch、绑定和设备状态，同一新 campaign 对缺键定向重试。失败点不妨碍独立项时继续其余项。若改动影响测量，按设计判定哪些结果失效并重采。最终版本重新执行受影响套件，并核实全部结果来自本轮兼容实现。只有真实外部依赖已无法在授权范围内恢复，才交付阻塞清单、已尝试的修复、缺键、原始证据与精确续跑入口。阻塞状态不构成完成。

## 独立模型验证要求

交由未参与实现的 Reviewer 用 `code-review` 读取本任务固定版本、最终 diff、Release 和数据库原始事实。先从 `./xpost-test` 追到设备实际执行与数据库写入，再从库中选取 run 反查实际代码、固件、发布成员、条件和计时。独立形成期望键和 oracle，验证规格中每组要求，尤其是以下三个反例。

- 旧 HAL 或 v0.1.2 的 run，加上本轮三份 matmul 后数量恰好正确。按采集身份、版本、输入和唯一 accepted run 重算时必须失败。
- 全部逻辑键都有终态，但一个是部分批次、一个来自错误镜像或一次捕获无法归因。独立验收应指出具体键，重试不得挤掉原始证据。
- `matmul` 只写两个角元素，或 Case 只在命令答复中显示成功。分别用完整缓冲 golden 和同 run 的连续封包、Trace、generation 与有效 A/B 回复判定。

逐项记通过、失败或阻塞，并引用实际模型/角色、受审 head、命令、查询及原始证据。修复后复核受影响结论。主代理在现有审计记录引用独立结论，用 `pr` 提交英文 PR 和可复算的当轮结果；任务书、设计附件和历史决策副本保留在交付仓库。开发仓库只保留有用的实施、测试、英文分析与审计证据。
