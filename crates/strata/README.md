# Strata · 输入快照

Strata 是独立的 Rust 库，记录一次实验用到的输入版本。它不依赖网络、模型或 Runtime，设计见[虚拟文件系统与快照](../../docs/vfs.md)。

- **小文件按内容固定。** 脚本和配置以 SHA-256 存进 `strata/objects/<digest>`，相同内容只存一份。写入用 `fs::copy`，在 APFS 和支持 reflink 的 Linux 文件系统上是写时复制克隆。快照创建后修改源文件不影响快照。
- **大数据只记位置。** `--external` 记录绝对路径和用户声明的版本，不读取、不扫描、不复制。Strata 无法验证声明的版本，因此物化结果里外部输入始终标为 `verified: false`。
- **每个任务一份私有视图。** 物化时复制（克隆）文件并逐个核对摘要，外部输入以符号链接指向原位置。任务可以随意改写自己的副本，不影响快照和其他任务。外部位置缺失时报 `Unavailable`，不会当作空目录继续。
- **快照 ID 由内容决定。** 条目按逻辑路径排序后取哈希，ID 形如 `s-<32 位十六进制>`。名称（如 `baseline`）只是别名，不能改指到另一份内容。

```sh
sundancer snapshot create --name baseline \
    --file bench.sh=examples/bench.sh --file conf=configs/ \
    --external data=/data/imagenet --data-version data=2024-06
sundancer snapshot show baseline
sundancer snapshot list
```

逻辑路径限 ASCII 字母、数字、`.`、`-`、`_` 和 `/` 分隔，不能以点开头，也不能同时是文件和目录。复制部分合计不超过 1 GiB，大文件请用外部条目。首版不做跨节点物化，快照在使用它的设备上创建。符号链接只提供原地读取，不提供写保护或系统隔离。
