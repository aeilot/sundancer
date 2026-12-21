<p align="center">
  <img src="docs/brand/sundancer.svg" width="100%" alt="Sundancer">
</p>

<p align="center">
  <strong>在一个终端里，调度 Mac 和 Linux 设备一起跑实验。</strong>
</p>

<p align="center">
  <a href="#快速开始">快速开始</a> ·
  <a href="docs/README.md#中文文档">中文文档</a> ·
  <a href="CONTRIBUTING.md">参与贡献</a> ·
  <a href="LICENSE">MIT 许可</a> ·
  <a href="README.md">English</a>
</p>

Sundancer 是一个用 Rust 编写的终端应用。选好要运行的脚本和参数，在每台设备上核对执行范围，确认计划后就可以关闭终端。回来时，Sundancer 会核验原始文件，并把输入、脚本和单位相符的测量结果放在一起比较。

每台设备只需一个可执行文件，通过私有网络直接通信。**调度、等待、恢复和生成报告都不调用模型。** 需要起草脚本或分析数据时，可以选择 Codex 或 Claude Code。

![两台设备各完成 56 个样本，总计 112 个，没有重试和失败](docs/v1-terminal.svg)

*这次[恢复测试](dev/v1/portable.py)中，Mac 和 Linux 容器接收了 100 个样本。控制器停止后，两端各自完成队列。控制器恢复后选出两组参数，追加了 12 个复测样本。*

## 快速开始

当前工作树是 **1.0.0 候选版本**。在 macOS 或 Linux 上准备好稳定版 Rust 和 C 编译工具链。如果已使用 0.1.0，请先[备份工作空间](docs/distribution.md#upgrade-a-010-workspace)。

```sh
git clone https://github.com/aeilot/sundancer.git
cd sundancer
cargo build --locked -p sundancer-cli
./target/debug/sundancer
```

想先熟悉界面，可以运行 `./target/debug/sundancer --demo` 查看模拟数据。要在本机跑真实实验，进入 Sundancer 后逐条输入下面的命令。

```text
/node
/start @local
```

读完[内置脚本](examples/throughput.sh)，按 **Y** 授权，再确认包含 6 个样本的计划。脚本对三种大小的输入分别测量两次哈希吞吐量。完成后输入 `/report`，预期显示 **6 / 6 verified**。用 `/usage` 可以核对模型请求数。

原始文件、`report.md` 和 `report.json` 默认保存在 `~/.sundancer/results/运行ID/`。

> [!IMPORTANT]
> 原生脚本使用执行端账户的文件和网络权限。批准前请核对源码、参数和输出范围。设备配对本身不会授予执行权。详见[权限说明](docs/permissions.md)。

## 加入第二台设备

按[双机指南](docs/v1.md#先跑一次)在局域网或已有的 Tailscale 网络中配对。控制端输入 `/pair`，按 **C** 复制邀请。另一端粘贴邀请并核对拥有者 ID。收到请求后，控制端按 **R** 查看，核对另一端的完整设备 ID 后再批准。

配对后输入 `/doctor` 和 `/start`，对端用 `/review` 审阅脚本。控制端确认计划后，每台设备各跑 6 个样本，最后得到 3 组对比。

| 操作 | 在终端输入 |
| --- | --- |
| 找回待审批的请求 | 发送端用 `/sent` 和 `/launch ID`，接收端用 `/inbox` |
| 切换到已有实验 | `/runs`，再输入 `/watch ID` |
| 恢复停止的控制器 | 回到原设备输入 `/resume ID` |
| 保存并复跑 | `/save quick`，再输入 `/run quick --offline` |
| 核对原始文件和比较结果 | `/report` |

**等到显示 `All samples received` 再断网。** 保持唤醒的执行端可以独立完成已接收的队列。取回文件、重试和选择下一阶段参数需要控制器。退出终端不会结束后台任务，设备休眠会暂停本机计算。

要扩大实验规模，可以使用[分阶段复测](docs/workflow.md#从实测结果选优复测)。先按第一台设备的平均吞吐量给 10 组参数排名，再让两台设备复测前两组。两轮数据分别统计。

## 按需使用编程助手

本机已配置 Codex 或 Claude Code 时，可以在 Sundancer 里输入一句目标。

```text
/design @codex @local @mission-math 计算 2 和 3 的平方，各重复两次，写到 value.txt
```

程序会先请求确认模型调用，生成源码后再分别确认授权和执行计划。运行结束后可用 `/analyze @claude` 加问题，请 Claude 分析结果，也可以让[另一台已授权设备上的助手](crates/pilot/README.md#hand-off-to-another-device)接着分析。登录凭据保留在各自设备上。

## 项目资源

- [使用与验收记录](docs/v1.md) · [架构](docs/architecture.md) · [终端操作](docs/tui.md)
- [参与贡献](CONTRIBUTING.md) · [行为准则](CODE_OF_CONDUCT.md) · [获取帮助](SUPPORT.md)
- [变更记录](CHANGELOG.md) · [安装和升级](docs/distribution.md) · [私密报告漏洞](SECURITY.md)

Sundancer 采用 [MIT 许可证](LICENSE)。
