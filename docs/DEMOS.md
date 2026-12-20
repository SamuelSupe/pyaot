# PyAOT 0.1.0 · 独立示例

这些文件已经编译为 GNU/Linux 原生程序。按 `uname -m` 选择 `aarch64` 或 `x86_64` 压缩包。程序需要对应的 Linux 动态加载器、glibc 提供的 `libc.so.6` 和 `libm.so.6`，以及 `libgcc_s.so.1`。验证环境为 Ubuntu 25.10。运行时无需安装 Python、编译器、Rust 或 LLVM。

示例在 glibc 2.42 上运行通过。用 `readelf -WV bin/integers` 可查 ELF 的版本需求。这里的最高非弱 glibc 版本为 `GLIBC_2.38`，`GLIBC_2.39` 标记为 `WEAK`。如果系统加载器报告缺少所需的版本，请在与目标系统相匹配的工具链和开发库环境重新构建并验证。

进入解压目录后执行

```sh
sha256sum --quiet -c SHA256SUMS
./bin/integers 7
./bin/dispatch
./bin/log_summary < data/requests.jsonl
./bin/validate data/example.json
./bin/backends missing upper retry retry
```

| 程序 | 可以观察到的行为 |
|---|---|
| `integers` | 从命令行读整数，打印加一、除以三的商和余数、30 的阶乘。换成 `-7` 可观察向下取整。 |
| `dispatch` | 同一个加法函数接收整数、Unicode 字符串和浮点数。混合错误类型时捕获 `TypeError`，最后执行清理。 |
| `log_summary` | 从标准输入读取 JSON Lines。样例有两个服务各一次错误，另有 5 行无效记录。可改接自己的输入。 |
| `validate` | 按清单相对路径校验文件。样例输出 `OK hello.txt`。文件内容不符返回 1，文件缺失返回 2，JSON 语法错误返回 3，参数数量不符返回 64。 |
| `backends` | 演示插件缺失、正常处理、初始化失败后重试。运行所需的插件代码和默认配置已嵌进 ELF。 |

`programs.json` 记录每个文件的构建平台、目标、大小、摘要及动态库名称。`notices/` 收录第三方声明。对应源码在 PyAOT 编译器工具包的 `examples/` 中。
