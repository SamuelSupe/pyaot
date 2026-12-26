# PyAOT 第三方组件与来源

本说明随工具包中的 `notices/` 目录交付。目录中的 `SHA256SUMS` 覆盖清单与许可原文。将编译产物交给其他人时，应同时核对所用标准库、业务依赖、数据文件及原生组件的再分发条件。项目本身尚未指定对外发行许可。

## 工具链与 Rust 依赖

编译器使用 `toml` 读取源码项目配置，使用 `pep508_rs` 和 `pep440_rs` 解析分发包的依赖与版本。两者的 `License-Apache`、`License-BSD` 随包保留。间接依赖 `version-ranges` 的 Rust 源码和清单在对应许可目录的 `source/` 下。应用程序运行时不解析依赖声明。

- `Cargo.lock` 固定工作区依赖版本和注册表归档摘要。`cargo.tsv` 逐个列出名称、版本、包声明的许可表达式、仓库、摘要和相对路径。两列架构标记来自工作区 `cargo tree --edges normal,build`，包括构建依赖。仅供其他平台、开发或可选功能使用的包也保留在锁文件清单中。某个 ELF 实际链接的输入须结合它自己的链接映射核对。
- `cargo/<包名>-<版本>/` 保留依赖包分发的许可和作者文件。Ruff 的五个子包以及两个 BLAKE2 包未附仓库根目录的许可文件。已按各包 `.cargo_vcs_info.json` 中的提交补齐 [Ruff 许可](https://raw.githubusercontent.com/astral-sh/ruff/9c57bfb5156c57d704518ceee4fbbc39545a5ace/LICENSE) 和 [blake2_simd 许可](https://raw.githubusercontent.com/oconnor663/blake2_simd/47714dc3c424e82213d7f2eb4a833e3843017be5/LICENSE)。`cargo/upstream.tsv` 记录原地址与摘要。`r-efi` 的许可声明和授权原文位于其 `AUTHORS`。
- `rust/version.txt`、`rust/COPYRIGHT-library.html` 和 `rust/licenses/` 来自固定的 Rust 工具链。LLVM、Clang、LLD 和 Linux 目标开发环境由构建机提供。工具包不分发这些编译工具或整套 Linux 系统库。

## 原生组件和数据

| 组件 | 使用位置 | 工具包内原文 |
|---|---|---|
| Expat | `runtime/vendor/expat` 中的 XML 解析库，编译进 Rust 支持库 | `native/Expat.txt` |
| SQLite | `libsqlite3-sys` 的 bundled 构建，附 SQLite 合并源码的版本与声明 | `native/SQLite.txt` |
| OpenSSL | `openssl-src` 构建的 EVP 与 TLS 实现 | `native/OpenSSL.txt` |
| XZ Utils / liblzma | `liblzma-sys` 的静态库构建 | `native/xz/` |
| Zstandard | `zstd-sys` 中的 zstd 库 | `native/zstd/` |
| zlib 和 bzip2 接口 | 使用 Rust 实现，详见 `libz-rs-sys`、`zlib-rs`、`libbz2-rs-sys` 对应行 | `cargo.tsv` 与 `cargo/` |
| Unicode 字符数据库 | Unicode 17.0.0 属性、归一化、字符名称和分段数据。原始目录与校验方法见源码 `unicode/data/README.md` | `native/Unicode.txt` |

## Python 源码及适配

- CPython 3.15.3 的许可和历史声明见 `python/PSF.txt`。`python/stdlib.sha256` 对应源码中 `compiler/stdlib/python315/` 的原版文件。编译器把被选入的模块 AOT 编译为本机代码。
- `compiler/stdlib/` 直接存放自行实现的模块及改写版本。改写包括将解释器内部接口替换为原生支持库调用，将运行期生成源码的部分方法改为工厂函数，使用编译时确定的模块和资源，以及适配单线程事件循环和进程工作器。CPython 衍生材料还包括部分字符映射、旧版 Unicode 差异数据、TLS 信任策略数据与接口签名。测试辅助层的改动在源码 `tests/psf/support.patch` 中列出。
- `python/attrs.txt`、`python/six.txt`、`python/typing_extensions.txt` 和 `python/pygments.txt` 对应显式选择的 attrs 25.4.0、six 1.17.0、typing_extensions 4.15.0 和 Pygments 2.19.2 源码适配。使用者提供相符的包，编译器在内存中改写选中的模块。适配器不会下载或安装依赖。
- 回归测试素材与用户的应用依赖单独管理。源码中的 `tests/apps/SOURCES`、`tests/ecosystem/SOURCES.tsv`、各目录校验清单、分发包元数据及源文件头保留它们各自的来源与许可。工具包不捆绑这些测试项目或 wheel。`--wheelhouse` 使用构建者提供的本地归档。每个实际选择的文件名、版本与摘要见构建报告的 `archives`，分发时另行核对这些包的许可。测试中产生的 ELF 也不作为示例程序分发。

## 重新生成

在准备好锁定的离线 Cargo 源码和 Rust 文档组件后，从工作区根目录在 Linux 中运行 `bash scripts/collect-notices.sh /tmp/pyaot-notices`，输出路径须为新目录。脚本校验补充文件的来源提交和摘要，遇到缺失的包或许可文件会失败。此项检查只核对本次采集范围和文件完整性。
