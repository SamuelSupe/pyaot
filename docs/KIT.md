# PyAOT 0.1.0 · Linux 工具包

选择文件名与**运行编译器的机器**架构一致的压缩包。进入解压目录后可直接执行。保留 `bin/` 与 `lib/` 的相对位置，两个包均含 AArch64 和 x86-64 两套目标支持库。

在构建第三方项目时，可以先用 `check --target` 配合 `--check-dependencies` 或 `--require` 核对依赖。见[解包目录、插件、资源和版本检查](MIGRATION.md#离线检查分发包和插件)。

## 五分钟试用

在 Linux 终端执行。当前开发环境的编译、运行和测试均在本地 OrbStack Ubuntu 内进行。

```sh
sha256sum --quiet -c SHA256SUMS
./bin/pyaot --version
./bin/pyaot doctor --run
./bin/pyaot check examples/integers.py --report check.json >/dev/null
./bin/pyaot build examples/integers.py -o factorial --release --emit-dir evidence
./factorial 7
./bin/pyaot inspect factorial --manifest factorial.build.json --evidence-dir evidence >inspection.json
```

程序依次打印 `8`、`(2, 1)` 和 `265252859812191058636308480000000`。`check` 解析依赖并生成中间表示，不执行用户程序。`build` 生成原生 ELF 和旁边的 `.build.json` 清单，`--emit-dir` 额外保留中间表示、目标文件及链接资料。`inspect` 核对 ELF、链接依赖和元数据，指定清单及证据目录后还核对对应摘要。清单不提供发布者签名。

部署时通常只需复制 ELF 和应用运行时读取的外部数据。目标系统要有匹配的 GNU/Linux 加载器、glibc 提供的 `libc.so.6` 和 `libm.so.6`，以及 `libgcc_s.so.1`。自研 Rust 支持库已链接到程序中，无需安装 Python、PyAOT、Rust 或 LLVM。用户代码主动启动的外部命令、访问的网络及所需系统数据仍由部署者提供。

## 同一份机器码如何处理不同类型

同一个 `add` 函数可以处理大整数、Unicode 文本和自定义对象。下面的程序从命令行读取全部操作数。编译一次后可以反复改变输入。

```sh
cat > add.py <<'PY'
import sys

class Label:
    def __init__(self, text):
        self.text = text

    def __add__(self, other):
        return f"{self.text}/{other.text}"

def add(a, b):
    return a + b

x, y, left, right = sys.argv[1:]
print(add(int(x), int(y)))
print(add(left, right))
print(add(Label(left), Label(right)))
PY
./bin/pyaot build add.py -o add --release
./add 9223372036854775807 1 观测 云
./add -7 3 north west
```

第一次输出 `9223372036854775808`、`观测云` 和 `观测/云`。第二次输出 `-4`、`northwest` 和 `north/west`。最后一行中的斜杠由 `Label.__add__` 添加。

## 编译环境

- 验证环境为 OrbStack Ubuntu 25.10、glibc 2.42、LLVM 和 Clang 20.1.8。ARM64 直接执行，x86-64 经同一虚拟机的架构转换执行。其他发行版、旧 glibc 与独立 x86-64 机器需要另行验证。
- 本批两个编译器的 ELF 版本表中，最高的非弱 glibc 版本为 `GLIBC_2.34`，60 个样例程序均为 `GLIBC_2.38`。另有标为 `WEAK` 的 `GLIBC_2.39`。可用 `readelf -WV ./app` 核对自己的程序，尤其要检查编译机和部署机不同的情况。版本表不能单独确定可用的最低系统版本。
- `check`、`modules`、`inspect` 使用编译器自身功能。`build` 还需 `opt`、`llc`、`clang`、链接器和目标架构的 Linux 开发文件，保留证据时还要有 `ar`。优先使用已验证的 LLD，GCC 开发文件和目标 sysroot 按 Ubuntu 的 `/usr` 布局查找。工具包未内置这套工具链。
- `doctor` 用内置样例走完解析、优化、链接和 ELF 审计。`./bin/pyaot doctor --target x86_64` 可在交叉编译机上检查工具链。只有加上 `--run` 才会启动临时程序，并核对大整数运算结果。输出为 JSON，`stage` 表示最后检查到的阶段。失败时命令返回非零。临时目录需有写权限，执行时还要有执行权限。
- 需要确认本机可以运行目标程序时，检查 `doctor --run` 的退出码为 0，且 `status` 为 `ready`、`executed` 为 `true`。单看 `executed` 无法确定运行结果。例如交叉链接成功后，架构转换程序仍可能因找不到目标加载器而退出。此时 `stage` 为 `run`，诊断码为 `E505`。
- 可设置 `PYAOT_LLVM_BIN` 指向含 LLVM 命令的目录，或用 `PYAOT_LLD` 指向指定版本的链接器。运行库优先采用 `--runtime FILE`，也可用 `PYAOT_LIB` 指向含两个目标子目录的 `lib` 目录。
- 使用 `--target aarch64` 或 `--target x86_64` 交叉编译。目标架构不同时，宿主仍需对应的交叉开发文件。只在目标环境或已配置的翻译环境里执行生成的程序。
- 默认通用模式可以直接生成机器码。`--release` 启用 LLVM 优化与带条件检查的特化。大项目会拆分后端编译任务，`--jobs 1` 可压低并发内存占用。`--cache-dir DIR` 启用本地模块缓存，请使用可信且由当前用户管理的目录。首次构建较大的标准库依赖图可能耗时数分钟。

## 三个应用示例

```sh
./bin/pyaot build examples/log_summary.py -o log-summary --cache-dir .cache
printf '%s\n' '{"service":"api","status":503}' 'bad' | ./log-summary
./bin/pyaot build examples/validate/main.py -o validate --cache-dir .cache
./validate examples/validate/example.json
./bin/pyaot build examples/backends/main.py -o backends --cache-dir .cache \
    --include engines.upper --include engines.retry --resource defaults.json
./backends upper retry missing
```

第一个示例从标准输入读取 JSON Lines，按服务汇总错误并统计坏行。第二个示例需要清单及相邻的 `hello.txt`，验证成功时输出 `OK hello.txt`。第三个示例演示显式声明可选导入、资源嵌入、初始化失败后重试和找不到插件时的回退。

## 从项目配置生成命令

```sh
./bin/pyaot build --pyproject examples/text_filters/pyproject.toml \
  --project-root src --console-script pyaot-text \
  --entry-point pyaot_text.filters --collect-data text_filters -o pyaot-text
./pyaot-text --version
./pyaot-text initials A native command
./pyaot-text shout '你好 Straße'
```

三条命令依次输出 `pyaot-text 1.0.0`、`ANC` 和 `你好 STRASSE!`。后两条命令通过项目入口表选择插件，最后一个还会读取包内的后缀文件。默认示例不需要第三方包。要启用 `slug`，构建时还需加 `--extra slug` 并用 `--wheelhouse vendor` 指向含 `python-slugify` 和 `text-unidecode` 纯源码 wheel 的目录。也可用 `--root` 分别固定两个文件。

## 编译声明了依赖的单文件脚本

`examples/domain.py` 的注释声明了 Python 版本条件和 `idna` 的版本范围。将已有的 `idna-3.10-py3-none-any.whl` 放在工具包根目录下的 `vendor/` 中，再运行

```sh
./bin/pyaot build examples/domain.py --script-metadata \
  --wheelhouse vendor -o domain
./domain '例子.中国' 'café.example' www.example.org
```

输出如下。

```text
xn--fsqu00a.xn--fiqs8s
xn--caf-dma.example
www.example.org
```

工具包不附带第三方 wheel。编译器在本地检查版本并编译所需源码，不会联网安装依赖。目录中缺少兼容 wheel 时，依赖检查会报 `E213`。目录不存在时会报 `E216`。编译成功后，可以将 `domain` 单独复制到兼容的目标环境。

## 查看实际兼容范围

- `./bin/pyaot modules` 的输出与工具包内的 `compatibility/modules.json` 一致。源码清单的路径相对于源代码仓库的 `compiler/stdlib/`。原生名称与源码名称可能重叠，包含内部辅助模块。
- `compatibility/support.json` 区分部分支持和明确限制。差分矩阵 `compatibility/matrix.json` 逐项列出目标、模式、输入、摘要与受限位置。每项以固定的 CPython 3.15.3 对照为准，无法推导整个 Python 生态的兼容比例。
- 迁移项目时阅读[迁移与故障定位](MIGRATION.md)。第三方来源与许可见工具包内的 `notices/README.md`。
