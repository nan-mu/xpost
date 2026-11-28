# EXB2 发布镜像部署与测量

## 产物绑定

在 EXB2 profiles 固定 [libbpf-mcu v0.1.2](https://github.com/nan-mu/libbpf-mcu/releases/tag/v0.1.2) 和其提交 `ce6693a5aa8c8dea259e28e5aa4521a162f7f671`。其他 profiles 继续解析各自的已配置来源。当前 [profiles](https://github.com/nan-mu/xpost/blob/c6d14bdd4083b1ab4b34d568ccd4bbf6b4ccef72/profiles.toml#L138) 的 `exec-bench-aot` 供 AOT 和 JIT 复用，`exec-bench-rbpf` 带解释器。保持这一布局。

复用 v0.1.2 的[索引和 binder 契约](https://github.com/nan-mu/libbpf-mcu/blob/ce6693a5aa8c8dea259e28e5aa4521a162f7f671/docs/artifacts.md#bind-a-release-image)。用[已记录的 Release 归档 SHA](../../../tests/v0.1.2-archives.md)固定输入，再按索引的成员路径、长度、SHA 验证内容。AOT、JIT、rBPF 分别选择 `llvm-aot`、`jit`、`ebpf`。从实际 Firmware ELF 的 XPM1 与目标 slot section 取得地址和容量。根据 layout 和 fixup 表绑定。将生成的 XDP ELF 与 profile 别名、Firmware ELF SHA、slot 和冷区容量核对，再将同一份已校验字节交给安装。七个 EXB2 workload 的已发布布局均无 map 或 fixup，原始 payload 可以按该布局原样携带，绑定后的容器元数据仍须验证。rBPF 执行发布的解释器 payload。

## 减少设备写入与准备时间

先按 Firmware ELF 身份排程，把 AOT 与 JIT 放在同一 native carrier 阶段，rBPF 作为另一阶段。在同一镜像下完成连续 repeats。把 Firmware ELF SHA、XDP ELF SHA 与当前 boot 和 slot/generation 绑定，或以同等的安装至启用证据确认执行身份。冷区内容相符只能证明其已安装。对启动或恢复时未知的设备状态，复用 [Agent attestation](https://github.com/nan-mu/xpost/blob/c6d14bdd4083b1ab4b34d568ccd4bbf6b4ccef72/xpost-agent/src/ops.rs#L322) 与有效的运行态证据。attestation 本身会进下载模式并重启，只在有必要重新确认身份时调用。

现有 firmware profiles 默认 co-flash `noop`，独立 runner 随后又绑定第一个镜像。首次 Firmware ELF 写入如已附带第一个计划镜像，消费已验证的返回信息并直接复用。首次目标为其他镜像时，直接准备该目标，省去占位 `noop`。Firmware ELF 仍匹配而 XDP ELF 改变时，只更换必要的 XDP ELF。使用现有单镜像冷安装和验证契约。身份检查失败、设备会话失效或设备状态改变时，重新确认身份再复用。用 Agent 在实际设备操作处产生的结构化证据分别统计 firmware write、XDP 冷写、下载模式进入或重启、SRAM 镜像装载和部署切换，以及各动作的主机耗时。计入失败和恢复尝试。主机耗时只用于解释准备成本。固件每次 invocation 对同一已驻留镜像的 `enable_xdp_stamped` 和 `disable_xdp` 仍属于原有调用租约，单独于部署操作统计。

## 保持串口帧完整并恢复失败 run

保留已合入的 flush 前回复下界与唤醒修复。当前 [UART 读循环](https://github.com/nan-mu/xpost/blob/c6d14bdd4083b1ab4b34d568ccd4bbf6b4ccef72/xpost-serial/src/client/port/uart.rs#L160) 在 2 ms 轮询超时后清空部分行。改为累计字节直至换行，再解析回复头并收完声明长度的二进制体。短轮询只唤醒线程。上传、调用和读回仍保留各自的请求超时与失败信息。

现有 [EXB2 回复](https://github.com/nan-mu/xpost/blob/c6d14bdd4083b1ab4b34d568ccd4bbf6b4ccef72/xpost-serial/src/server/reply.rs#L131) 没有可验证的请求序号，读回头也没有 offset。真正的传输失败后，停止该 run 的 EXB2 命令，保留可归属的证据。调用回复超时保留执行结果未知。同一 epoch 内不得重发未知结果的 invoke 或靠同类回包补齐批次。

确认仍在完整帧边界且 epoch 状态可知时，尝试 freeze、取证和释放。现有 [release](https://github.com/nan-mu/xpost/blob/c6d14bdd4083b1ab4b34d568ccd4bbf6b4ccef72/xpost-perf/src/session.rs#L323) 只接受 Frozen 状态。发送过命令并不能证明其生效。若分帧或 Metrics 状态无法确认，采用现有 Agent 的设备恢复路径。可通过进入下载模式进行只读 attestation 后复位，确认新的 boot、串口帧边界与 Metrics 可用性，再继续测量。仅重新打开串口或 ping 成功不足以证明恢复。无法确认时报告阻塞，保留已采集证据。确认部署身份匹配后复用，优先省去重新烧录。

旧实验记录到上传、调用及读回超时。它们是故障基线。分片丢失从当前代码可推导，既有回包竞态另有重放证据。旧记录不足以逐一归因。复用 [AOT 记录](https://github.com/nan-mu/xpost/pull/23#issuecomment-7163664899)、[JIT/rBPF 记录](https://github.com/nan-mu/xpost/pull/23#issuecomment-7171303618)和[串口修复](https://github.com/nan-mu/xpost/commit/4cb2c6fa0eb3d16fd21c63ac7464a661a35d4145)。

持久化本轮采集计划身份。复测按计划和 `(mode, workload, repeat)` 定位缺项，再核对 Release、Firmware ELF 与 XDP ELF 身份。复测使用新 run ID，通过 `retry_of` 联系所重跑的失败记录。复测再次失败时，该计划项仍可继续按失败记录定向重跑。一次显式复测对每个指定缺项最多再执行一次。其他采集计划的结果可以用于比较，计数时使用当前计划的结果。

## DUT 计数与计时

沿用 [非 HAL 固件的 invoke 测点](https://github.com/nan-mu/xpost/blob/c6d14bdd4083b1ab4b34d568ccd4bbf6b4ccef72/examples/exec_bench/src/bin/main.rs#L166) 和 [DUT Metrics](https://github.com/nan-mu/xpost/blob/c6d14bdd4083b1ab4b34d568ccd4bbf6b4ccef72/examples/exec_bench/src/exec_metrics.rs#L16)。固件在调用已装载执行引擎的紧邻边界取 begin 和 end。区间包括完整 EXB2 buffer 上的一次 invocation 及其内部三轮。上传、读回、引擎准备、固件和镜像写入、slot 装载、Metrics 操作均处于区间外。固件在同一 boot 下对 invocation 和 action 计数，runner 校验 arm/freeze 差值和 batch 归属。

沿用已有的 64 位 1 MHz DUT 时钟作为与 HAL 对照的基准。报告 tick 单位、测点边界、可解释的分辨率及首批位置。每轮均值由 DUT batch 时间除以实际完成的轮数，精度受原始 tick 限制。保留原始有序样本，包括第一批。若为部署正确性发送诊断调用，将其放在正式 Metrics 窗口外并明确计入准备耗时。UART 和 HTTP 转交固件已经生成的二进制证据。Host 时间用于准备耗时和传输诊断。
