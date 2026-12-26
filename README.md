# PyAOT 0.1.0 · ABI 22

PyAOT 用 Rust 把 Python 3 源码提前编译为 **Linux AArch64 或 x86-64 原生 ELF**。编译器从文件解析依赖，生成 LLVM IR 和目标文件，再静态链接自研的对象、异常、内存管理及系统接口支持库。成品可以脱离源码树、编译器和 Python 环境运行。

目标语义为 Python 3.15，差分参考为 CPython 3.15.3。当前覆盖 Python 3 的一部分。适合能在构建时确定代码和依赖的命令行程序、数据处理、网络和异步应用。迁移前请先用真实输入验证所有业务分支。

**本地候选版已完成双架构固定样例对照。** AArch64 和 x86-64 的通用、优化模式各有 585/588 个入口与参考结果一致，另有 3 个因运行时生成代码受限。按清单声明模块根目录和数据文件时，30 个应用全部通过，去掉这些配置后有 24 个通过。上游定时器用例的计时偏差曾超出断言允许的范围，详见[已知缺口](GAPS.md#3-如何读覆盖数据)。x86-64 使用同一台 ARM64 虚拟机的架构转换。

仓库包含编译器、支持库、示例、测试和复验脚本。预编译工具包和本地报告不随源码发布。本地交付中的 `reports/candidate-abi22/README.md` 说明了测试条件、原始记录和复验方法。

- **第一次使用**　先[从源码构建](#从源码试跑)，再选择[示例](examples/)或编译自己的脚本。
- **已有本地工具包**　参阅[工具包指南](docs/KIT.md)与[运行示例](docs/DEMOS.md)。
- **判断能否迁移**　参阅[兼容范围](docs/support.json)、[迁移指南](docs/MIGRATION.md)和[已知缺口](GAPS.md)。
- **了解编译过程**　[从源码到原生 ELF](docs/IMPLEMENTATION.md)以整数乘积示例说明控制流、函数入口、值表示和特化失败后的处理。
- **核验结果**　按[验证步骤](docs/VALIDATION.md)生成本机的差分矩阵和隔离构建记录。

## 用现成编译器生成第一个程序

本地交付目录中的 `pyaot-dist/` 与源码目录同级。仅有源码时，可以[从源码试跑](#从源码试跑)或按[打包步骤](docs/VALIDATION.md#6-组装和复核本地工具包)生成工具包。在 OrbStack 的 Ubuntu 终端进入本目录，准备好[原生编译工具](docs/KIT.md)。编译应用时无需 Rust 或 Python。

```bash
kit="pyaot-0.1.0-abi22-$(uname -m)-linux-gnu"
work=$(mktemp -d)
tar -xf "../pyaot-dist/$kit.tar.xz" -C "$work"
cd "$work"
(cd "$kit" && sha256sum --quiet -c SHA256SUMS)
cat > square.py <<'PY'
import sys

x = int(sys.argv[1])
print(x * x + 1)
PY
"$kit/bin/pyaot" doctor --run
"$kit/bin/pyaot" build square.py --release -o square
./square 7
./square 4294967296
```

同一个 ELF 分别输出 `50` 和 `18446744073709551617`。第二个结果超出无符号 64 位整数范围。部署这个示例只需复制 `square` 到架构与系统库兼容的 Linux 环境。`square.build.json` 可留作构建记录。

## 从源码试跑

以下命令在本地 OrbStack 的 Ubuntu 终端执行，当前目录为本文件所在的工作区。无需激活 Python 环境。

1. 准备 [Rust 工具链](rust-toolchain.toml)、C 编译器、Perl、Make、LLVM 的 `opt` 和 `llc`、Clang、LLD、GNU binutils 与目标开发文件。已经验证的组合是 Rust 1.100.1、Ubuntu 25.10、LLVM 20.1.8 和 glibc 2.42。若 PATH 中没有 `ld.lld`，编译器也会查找 Rust 工具链中的 LLD。
2. 构建整个工作区以同时生成编译器和本机目标库。下面的 `--frozen` 要求本地已有 `Cargo.lock` 锁定的依赖源码。首次准备联网开发机可先运行 `cargo fetch --locked`。离线重建流程见[验证说明](docs/VALIDATION.md)。

```bash
cargo build --workspace --release --frozen
PYAOT="$PWD/target/release/pyaot"
"$PYAOT" doctor --run
"$PYAOT" check examples/integers.py --report check.json >/dev/null
"$PYAOT" build examples/integers.py -o factorial --release --emit-dir evidence
./factorial 7
"$PYAOT" inspect factorial --manifest factorial.build.json --evidence-dir evidence >inspection.json
```

示例读取运行时参数。输出三行，最后一行是 30 的阶乘。

```text
8
(2, 1)
265252859812191058636308480000000
```

若设置了 `CARGO_TARGET_DIR`，请相应替换 `target`。从 ARM64 Ubuntu 生成 x86-64 产物时，先准备 Rust 的 `x86_64-unknown-linux-gnu` 目标和 `x86_64-linux-gnu-gcc` 交叉开发环境，然后运行

```bash
export CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER=x86_64-linux-gnu-gcc
cargo build --frozen --release --target x86_64-unknown-linux-gnu -p pyaot-runtime
"$PYAOT" build examples/log_summary.py -o log-summary-x86 --target x86_64
"$PYAOT" inspect log-summary-x86 --manifest log-summary-x86.build.json
```

目标系统需要对应的 Linux 动态加载器、glibc 和 libgcc_s。应用主动访问的证书、配置、外部命令和用户数据也要随部署环境准备。当前 x86-64 执行验证使用同一台 ARM64 虚拟机的架构转换。

## 编译自己的项目

```bash
"$PYAOT" build examples/log_summary.py -o log-summary --cache-dir .pyaot-cache --jobs 4
printf '%s\n' '{"service":"api","status":503}' 'bad' | ./log-summary
```

结果为 `{"errors": {"api": 1}, "invalid": 1}`。更复杂的示例见[校验清单](examples/validate/main.py)与[插件和资源](examples/backends/main.py)。

| 需要 | 用法与边界 |
|---|---|
| 环境自检 | `doctor` 在临时目录里编译、链接并审计一个小程序。`--run` 会运行它并验证大整数结果。交叉编译可先用 `doctor --target x86_64` 检查构建环境。 |
| 预检 | `check` 解析依赖、绑定作用域并生成中间表示。不会执行用户模块。查看警告后仍需验证实际执行路径。 |
| 选择入口 | 指定脚本、含 `__main__.py` 的目录、ZIP 或 pyz，或用 `-m pkg`、`--console-script NAME`。 |
| [源码项目](examples/text_filters/pyproject.toml) | `--pyproject pyproject.toml --project-root src` 读取静态项目元数据。用 `--console-script` 选择入口，`--extra` 启用可选依赖。 |
| [单文件依赖](examples/domain.py) | `--script-metadata` 检查脚本的版本条件和依赖。配合 `--pyproject` 时还能用 `--dependency-group` 选择依赖组。 |
| 收集依赖 | 重复 `--root` 指定目录、纯源码 wheel 或 ZIP。用 `--include` 声明模块，`--resource` 嵌入只读文件。目录中的分发元数据、插件和包数据可用 `--distribution`、`--entry-point` 和 `--collect-data` 选择。 |
| [选择依赖版本](docs/MIGRATION.md#从本地-wheel-目录选择版本) | `--wheelhouse DIR` 根据项目或脚本声明、`--require` 或 `--distribution` 从本地纯源码 wheel 中选择兼容版本及传递依赖。显式 `--root` 保持固定。 |
| [检查依赖](docs/MIGRATION.md#离线检查分发包和插件) | `check` 和 `build` 支持 `--check-dependencies` 与 `--require 'requests[socks]>=2'`。按目标架构检查已提供的包、版本和可选依赖。不会下载或安装包。 |
| 选择优化 | 默认通用模式与 `--release` 都生成原生代码。后者启用 LLVM 优化和带条件检查的特化。首次排查语义差异可先运行通用模式。 |
| 核对产物 | `inspect` 检查文件格式、目标与动态依赖。提供清单和证据目录可进一步核对摘要。摘要不能证明发布者身份。 |
| 了解覆盖 | `modules` 给出编译器可见的模块名称、来源、摘要与适配选项。实际接口和行为请对照测试和自己的程序。 |

源码工作区内可直接试用离线依赖选择。下面的命令会从测试归档目录中选择 `python-slugify` 及其依赖 `text-unidecode`，然后编译控制台入口。

```bash
"$PYAOT" build --console-script slugify --require 'python-slugify~=8.0' \
  --wheelhouse tests/ecosystem/archives -o slugify
./slugify 'Café & 工作'
```

预期输出为 `cafe-gong-zuo`。编译完成后，运行这个命令无需再提供 wheel 文件。

**三项迁移边界尤其重要。** 运行时生成并执行代码会受到 `E301` 或 `R301` 限制。CPython 扩展、C API 和字节码不在支持范围。多个线程不能并行操作同一个 Python 对象堆。可使用已经验证的协程、子进程和多进程接口。详见[限制与替代路径](docs/MIGRATION.md)。

## 代码导航

| 目录 | 职责 |
|---|---|
| [compiler/src](compiler/src) | CLI、Ruff 解析前端、模块发现、作用域、控制流、LLVM 生成、分批编译、缓存与 ELF 检查 |
| [abi](abi) | 编译器与静态库共享的调用约定和元数据布局 |
| [runtime/src](runtime/src) | Rust 值表示、动态分派、引用和循环回收、异常、生成器、协程、系统接口 |
| [compiler/stdlib](compiler/stdlib) 与 [compiler/adapters](compiler/adapters) | 随编译器提供的可编译源码、原生接口包装和按版本选择的源码适配 |
| [unicode](unicode) | Unicode 属性、规范化和字符编码数据 |
| [verify](verify)、[tests](tests) 与 [scripts](scripts) | 差分、最小化、基准、验收样例、独立构建及交付脚本 |

[原技术方案](docs/DESIGN.md)记录了项目范围和阶段目标。当前能力见[实现说明](docs/IMPLEMENTATION.md)与[缺口清单](GAPS.md)。项目自身尚未指定发行许可。第三方源码、数据与测试材料保留各自的许可，详见[第三方说明](docs/THIRD_PARTY.md)。仓库里的 TLS 测试密钥来自 CPython 公开测试夹具，仅用于复验。
