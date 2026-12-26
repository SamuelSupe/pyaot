# 复验 PyAOT

在本地 OrbStack 的 ARM64 Ubuntu 里，从源码工作区根目录运行。所有路径都以 Linux 环境为准。完整流程耗时较长，请给两次离线构建各预留约 60 GiB，再为对象缓存、临时 ELF 和证据预留空间。每次选择全新的输出目录，避免不同编译器或输入混用。以下步骤中的参考解释器仅用于差分、互读和基准。

## 已有本地候选报告时核对交付

源码仓库不附带 `reports/`、预编译工具包或历史运行日志。仅有源码时，从下一节开始。后续依赖历史报告的命令单独标明。

若已取得本地报告和压缩包，可先在源码工作区执行以下命令。它核对工作区的源码及测试输入、两次独立构建的摘要、工具包内的矩阵与文件清单、独立示例、安装测试以及各组运行记录。它还会[从分项记录重新汇总](../scripts/summarize-candidate.sh)并比对 `summary.json`。只读取已有文件，不重新构建。需要 Bash、GNU 工具、jq、tar 和 XZ。摘要用于检查文件是否相互一致，不能确认发布者身份。

```bash
bash scripts/check-candidate.sh reports/candidate-abi22 ../pyaot-dist
```

## 1. 准备与快速回归

先按 [README](../README.md) 构建工作区并安装两种目标的开发文件。将 `ORACLE_PYTHON` 指向本地 CPython 3.15.3 的绝对路径。全套检查还用到 GNU 工具、jq、XZ、zip、unzip、patch、Perl、Make、Rust 文档组件、bubblewrap、strace、Valgrind、已配置的异架构执行与目标动态加载器。

完整对照需要一个路径短、支持 `FICLONERANGE` 的临时目录。此处在 OrbStack Ubuntu 的 Btrfs 卷上单独创建。参考端和原生端应使用同一文件系统。若使用 tmpfs，[文件控制用例](../tests/cases/lib_file_controls.py)会报告范围克隆不可用，与冻结结果不同。目录太深还会导致 `pathlib` 跳过真实的 Unix 套接字绑定。候选核验会逐项检查三个 Linux `test_is_socket_true` 事件，任一缺失或跳过均会报告失败。

```bash
set -euo pipefail
OUT=$(mktemp -d /var/tmp/pyaot-check.XXXXXXXX)
TMPDIR=$(mktemp -d /var/tmp/pa.XXXXXX)
export TMPDIR
export CARGO_TARGET_DIR="$OUT/target"
export CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER=x86_64-linux-gnu-gcc
export PYAOT_CACHE_DIR="$OUT/objects" PYAOT_JOBS=4 PYAOT_COMPILER_JOBS=3
cargo fmt --all --check
cargo clippy --frozen --workspace --all-targets --release -- -D warnings
cargo clippy --frozen --workspace --all-targets --release \
    --target x86_64-unknown-linux-gnu -- -D warnings
cargo test --frozen --workspace --release
cargo build --frozen --workspace --release
cargo build --frozen --workspace --release --target x86_64-unknown-linux-gnu
export PYAOT="$CARGO_TARGET_DIR/release/pyaot"
export PYAOT_VERIFY="$CARGO_TARGET_DIR/release/pyaot-verify"
export PYAOT_GENERATE="$CARGO_TARGET_DIR/release/pyaot-generate"
PYAOT_SUITES=semantics PYAOT_ARCHES=aarch64 PYAOT_MODES=generic \
    bash scripts/verify.sh "$OUT/smoke"
```

快速检查只使用已冻结的参考结果。它不涉及重录。完整回归前，确认未设置用于筛选个别套件或模块的环境变量。未在 OrbStack 配置跨架构执行时，保留单架构结果并单列缺测内容。

## 2. 两次独立的离线构建

在同一套已固定摘要的工具链和离线依赖下使用两个空目标目录。准备脚本从本地 Cargo 缓存导出版本锁定的依赖，并复制构建所需二进制、头文件和系统库。脚本按 Ubuntu ARM64 的目录布局编写。实际构建阶段使用独立的文件系统视图、网络及进程命名空间。

```bash
AUDIT="$OUT/clean"
bash scripts/audit-prepare.sh "$AUDIT"
for trial in first second; do
    bash scripts/audit-build.sh "$AUDIT" "$trial"
    bash scripts/audit-run.sh "$AUDIT/$trial"
done
bash scripts/audit-compare.sh "$AUDIT/first" "$AUDIT/second" "$OUT/rebuild"
bash scripts/audit-evidence.sh "$AUDIT/first" "$OUT/links"
bash scripts/audit-versions.sh "$AUDIT/first" >"$OUT/elf-versions.json"
```

每次比对相同的源码、测试输入和工具链清单，核对两份编译器、两份静态库及 60 个应用 ELF 的逐文件 SHA-256。两次隔离运行按程序、参数、退出码及输出摘要比较。时间、临时路径、进程号和构建日志不要求逐字节一致。审计检查实际执行的工具、加载的库和网络连接。源码依赖里可能带有测试用的 `.py` 文本。

[链接审计](../scripts/audit-evidence.sh)逐文件复算构建清单中的证据摘要，将 LLD 链接映射中的对象与本次生成的目标文件、目标库归档成员及工具链清单核对。`links.tar.xz` 收录 60 个程序的链接记录、符号表、反汇编和构建清单。`integers`、`dispatch`、`s15` 另存完整的 MIR、LLVM IR、优化后位码和目标文件。`build.strace.xz` 为构建进程跟踪。映射解析针对上面的 Linux 和 LLD 组合。

后续验收应指向同一轮干净构建的产物。这里使用 ARM64 编译器并让它从相邻的 Cargo 目录找到目标静态库。若改用搬迁后的安装布局，请把两个库分别放到 `lib/<完整目标三元组>/`。

```bash
unset PYAOT_LIB PYAOT_ARCHES PYAOT_MODES PYAOT_SUITES PYAOT_PSF_GROUPS PYAOT_PSF_REPLAYS
TOOLS="$AUDIT/first/build/target/release"
export PYAOT="$TOOLS/pyaot" PYAOT_VERIFY="$TOOLS/pyaot-verify"
export PYAOT_GENERATE="$TOOLS/pyaot-generate" PYAOT_CACHE_DIR="$OUT/release-objects"
```

## 3. 差分、边界与真实依赖

字符映射检查会离线编译 Rust 的 `codec_map` 示例。如果工作区原有的 Cargo 索引或缓存不可用，可以先指定第 2 节核验过的依赖目录。以下设置只写到本轮输出目录。

```bash
export CARGO_HOME="$OUT/validation-cargo"
mkdir -p "$CARGO_HOME"
sed "s|/vendor|$AUDIT/root/vendor|" "$AUDIT/vendor.toml" >"$CARGO_HOME/config.toml"
export CARGO_NET_OFFLINE=true
```

```bash
bash scripts/check-build-timeout.sh "$OUT/build-timeout"
bash scripts/replay-checkpoint.sh "$OUT/checkpoint-replay"
bash scripts/replay-oracle.sh "$OUT/reference-replay"
PYAOT_COMPILER_JOBS=1 bash scripts/verify.sh "$OUT/matrix"
bash scripts/summarize-matrix.sh "$OUT/matrix" "$OUT/matrix.json"
bash scripts/apps-defaults.sh "$OUT/apps-defaults"
bash scripts/check-ecosystem-policy.sh "$OUT/eco-policy"
bash scripts/check-boundaries.sh "$OUT/boundaries"
bash scripts/summarize-acceptance.sh "$OUT/matrix.json" \
    "$OUT/boundaries/diagnostics/results.tsv" >"$OUT/acceptance.json"
jq -e -f scripts/syntax-columns.jq "$OUT/boundaries/syntax-aarch64-generic/rejections.json" >"$OUT/syntax-columns.json"
bash scripts/check-specialization.sh "$OUT/specialization"
bash scripts/repeat-spawn.sh "$OUT/spawn" 12
bash scripts/repeat-signals.sh "$OUT/signals" 12 48
bash scripts/check-generated.sh "$OUT/generated"
```

- [构建时限复验](../scripts/check-build-timeout.sh)注入一次超时和一次快速返回 125 的失败。两次都必须判为失败，只有前者能标记为达到时限。历史[混合功能样例](../scripts/replay-checkpoint.sh)单独使用 `PYAOT_BUILD_TIMEOUT`，未设置时为 1,800 秒。这个脚本为两架构和两种模式逐次核对实际输出与 ELF 摘要。
- [本地 wheel 选择](../scripts/check-wheelhouse.sh)需要 `zip` 命令生成小型测试归档。它与[项目依赖检查](../scripts/check-pyproject.sh)已纳入边界脚本。后者在执行前移走输入文件，比较原生程序和 CPython 的输出、标准错误和状态。
- [参考复验](../scripts/replay-oracle.sh)独立执行 CPython，比较新记录和工作区冻结文件，分别存放两个摘要与差异。早期报告没有 `restricted` 汇总字段。只允许新增顶层 `"restricted": 0` 这一行，其余内容须逐字节相同。不会覆盖冻结文件。
- [verify.sh](../scripts/verify.sh) 用两种架构和两种模式运行九组程序。固定输入、案例定义及输出摘要均参与核验。`ecosystem` 和 `upstream` 中预先登记的限制单独计数，`adapters` 的通过结果不会覆盖原始版本。 适配组还覆盖 `typing_extensions` 注解别名及从分发元数据发现 Pygments 插件。[来源检查](../scripts/check-adapters.sh)分别验证多文件摘要、搜索顺序、归档和运行期文件加载限制。
- [附加生成检查](../scripts/check-generated.sh)复用 Rust 生成器，用四个独立种子各生成 16 份源码，每份含 64 个片段。运行 CPython 记录结果后，再为四种组合编译运行。[复核脚本](../scripts/summarize-generated.sh)逐批检查源码、ELF 摘要、退出状态、标准流和输出编号。这些片段使用八种模板，包含重复的表达式和结构，不能把片段数当成不同功能数，也不加到固定矩阵。末尾另取八段，插入一处预期触发 `E301` 的调用，确认 `pyaot-reduce` 能将这份受控反例缩减到该调用。当前缩减器仅处理可信、本机可执行且各片段相互独立的生成程序。它保留构建失败、退出状态或输出差异的类别，定位后还需核对具体原因。
- 一次预检中，种子 `161803` 的第 624 号片段触发了真实的输出差异。可选用[生成样例检查](../scripts/check-generated.sh)重新生成这一批次，另见[输出回归](../tests/cases/check_redirect.py)。
- [第三方包策略对照](../scripts/check-ecosystem-policy.sh)保留 30 个程序的依赖位置、资源和显式导入，单独去掉 `--defer-dynamic-code`。先记录 `check` 的全部直接调用诊断，核对导入链、扫描完整性和调用总数，按模块归集受影响的入口与调用位置，再对四种组合实际构建。每个可编译的入口都要运行并对照冻结的 CPython 结果，预检发现的 `E301` 也须在实际构建时重现。复核 `summary.json` 与 `runs.jsonl` 时要区分静态拒绝和运行结果。
- [分阶段验收](../scripts/summarize-acceptance.sh)逐项核对便携矩阵中的编号、程序和用例摘要、输入组数与受限名单，并检查四种组合中的 17 个指定语义用例、三组应用和 37 个不同的诊断场景。应用组 C、O、M 的最低要求分别是 8、7、6 个入口，另行检查受限名单使先前通过的入口不能被替换。该步骤读取已保存的记录，不执行程序。若要重比标准流、文件结果和退出状态，请从原始结果重做 `summarize-matrix.sh`。
- [默认配置对照](../scripts/apps-defaults.sh)再次运行 `applications` 的全部程序，通过命令包装器仅移除 `--root` 和 `--resource`。程序、参考结果、参数和工作目录规则不变。逐组查看 `summary.json` 与 `raw/`。原本依赖声明的入口可能生成 ELF 后在运行中找不到文件或模块，原始日志中的相应失败保留在内。该项单列，不能加到矩阵的通过数。
- [check-boundaries.sh](../scripts/check-boundaries.sh) 汇总不适合放进单个程序的多进程交互和工具行为。包含诊断、语法拒绝与 PEP 646、HTTPS 与本地协议、编码表、数据互读、包入口和归档、真实 wheel、适配器、进程清理、UUID、缓存与分批编译。网络对端均在本机。
- [离线依赖检查](../scripts/check-dependencies.sh)使用 13 个真实 wheel 和合成的循环依赖，核对目标条件、可选项传播、版本冲突、失败报告和旧产物保护。[打包回归](../scripts/check-wheels.sh)在两种架构和两种模式下分别运行 7 个显式配置的程序，再让 `--wheelhouse` 为其中 4 个从本地选择依赖并按默认动态代码策略重建。比较归档摘要和适配结果，移走输入目录，再核对退出状态和输出。
- [源码项目检查](../scripts/check-pyproject.sh)覆盖静态配置、插件、命令入口、搜索顺序、目标条件和输入保护。在独立目录给 CPython 提供对照元数据，移走原生程序的项目源码和 wheel 后逐个对照输出、错误流和退出状态。 包括脚本元数据、依赖组展开、无效入口的输出保护和真实 IDNA 域名转换。
- 边界脚本用 CPython 的 `compile` 单独核对 [12 个语法和作用域诊断](../tests/boundary/reject.tsv)，记录到 `reject-oracle.tsv`。其中还列有一个语法合法、受动态代码策略限制的样例，参考端只确认它能编译。原生编译器由 [D 组](../scripts/diagnostics.sh)在四种组合下分别验证。
- [列号差异](../scripts/syntax-columns.jq)按 CPython 用例来源分组，保留文件、方法、行号和双方首条诊断。候选报告在确认四份拒绝记录逐字节一致后保留一份未压缩副本。若有漏拒或行号不同，先查看各组的 `rejections.json`。 当前基线的 1,029 个非法输入均被拒绝，1,027 个行列完全一致。两个缺少缩进的 `case` 在 CPython 中列号为 0，在 PyAOT 中为 1。
- [进程边界](../scripts/check-processes.sh)中，每个组合先核对进程清理、错误的控制通道和跨进程 UUID。另用[异步后派生进程](../tests/boundary/fork_after_io.py)验证仍有待取结果时禁止 `fork` 且结果可继续读取，随后连续 64 次执行地址查询、派生进程、检查父子回调和回收子进程。
- 在 AArch64 上另运行 `bash scripts/check-fork-recheck.sh "$OUT/fork-recheck"`。[慢目录读取检查](../scripts/check-fork-recheck.sh)用 `strace` 将 `getdents64` 返回推迟 125 毫秒，延长内核已经复制的线程列表与实际状态不同的窗口。默认四轮，每轮 64 次。每次创建子进程前最后一次非空读取必须只有主线程、`.` 和 `..`。退出码 2 表示没有观察到滞后的线程项，无法验证重读路径，可以用第二个参数增加轮数。[交付复核](../scripts/summarize-fork.sh)会从原始系统调用记录重算每轮结果。这组跟踪不计入主矩阵和性能数据。
- [优化开关检查](../scripts/check-specialization.sh)让 `s15`、`scalar_exit` 和 `scalar_effects` 分别在两种架构、七种配置下运行。核对 CPython 的完整输出、进程退出清理和每个函数的生成记录。除了通用与优化模式，还检查 `--no-specialize`、`--no-integer-guards`、`--no-slot-opt`、`--no-scalar`、`--no-range`。其中 `--no-scalar` 同时关闭依赖标量特化的范围循环优化。
- [重复启动验证](../scripts/repeat-spawn.sh)在每个目标与优化模式组合下执行指定轮数。每轮切换零超时和极短超时，分别用 `spawn` 与 `forkserver` 创建子进程，对照冻结的完整输出。
- [队列中断验证](../tests/boundary/queue_contention.py)随进程边界检查运行。在子进程实际读写队列文件后、提交游标前暂停，父进程验证立即返回和限时等待，再强制终止子进程。最后检查之前发布的消息可取出、没有额外消息、容量可重用。每轮覆盖 `fork`、`spawn` 与 `forkserver` 三种方式的读写两侧。这项测试会访问本项目的队列内部字段，单独计数。
- [重复信号验证](../scripts/repeat-signals.sh)按两个参数分别设置普通场景和上游计时器用例的轮数。每个组合检查生成器中断、主动发信号与重设计时器、回调期间多次到期，以及原版 `ItimerTest.test_itimer_virtual`。前两项对照 CPython，第三项验证 PyAOT 的回调调度约定，最后一项核对单个测试的通过事件、汇总和执行轨迹。这些重复执行均不计入新增兼容用例。
- 对语法拒绝样例分别报告是否拒绝、首个诊断的行号和列号。成功拒绝不计入可运行应用数。

## 4. 上游测试选集

[选择文件](../tests/psf/selection.json) 记录组、模块和排除原因。[辅助层差异](../tests/psf/support.patch) 可与 [原始摘要](../tests/psf/UPSTREAM.sha256) 一起检查。参考端运行同一选择规则。标记 `linked` 的固定模板在原生端使用预先生成的源码，参考端保留原有动态生成路径。生成工具只用于更新测试数据，见 [export_cases.py](../tests/psf/export_cases.py) 和 [export_class.py](../tests/psf/export_class.py)。

使用独立的 CPython 3.15.3 源码树复核输入时，将 `CPYTHON_SRC` 设为包含 `Lib/` 和 `LICENSE` 的目录。运行 `bash scripts/check-sources.sh "$CPYTHON_SRC" "$OUT/sources"` 可比对 406 个原版库文件、上游测试文件、补丁还原结果和重新生成的用例。这个步骤在临时目录操作。自写的测试驱动和已修改的标准库文件单独核算。

建议用独立的前台命令运行每组。Shell 的后台任务可能继承忽略 `SIGINT` 的设置。参考端驱动在检测到这种情况后会恢复默认中断处理，再启动 CPython，避免误判事件循环取消和进程中断用例。原生产物保留启动环境的信号约定。

```bash
export PYAOT_PSF_JOBS=3 PYAOT_PSF_MEMORY_KB=4194304
export PYAOT_PSF_TIMEOUT=2700 PYAOT_PSF_LARGE_TIMEOUT=7200
PYAOT_PSF_BACKEND=oracle bash scripts/verify-psf.sh "$OUT/oracle"
for arch in aarch64 x86_64; do
    for mode in generic optimized; do
        PYAOT_ARCH=$arch PYAOT_MODE=$mode PYAOT_PSF_BACKEND=native \
            PYAOT_PSF_REPLAYS="concurrent_futures.test_init=4 os.test_os=2" \
            bash scripts/verify-psf.sh "$OUT/native/$arch-$mode"
    done
done
bash scripts/summarize-psf.sh "$OUT/oracle" "$OUT/native" "$OUT/psf"
```

以下为可选的历史对照。默认使用原有的 `reports/checkpoint-abi18/psf/` 记录。候选报告的 `baseline/` 保留了同一组原始文件，可以将其作为第三个参数，在新工作区复验。前面的混合功能样例已经纳入源码，无需历史目录。

```bash
bash scripts/compare-checkpoint.sh "$OUT/psf" "$OUT/checkpoint-delta"
# 若只有候选报告，改用以下命令
bash scripts/compare-checkpoint.sh "$OUT/psf" "$OUT/relocated-delta" reports/candidate-abi22/baseline
```

[交接前后对照](../scripts/compare-checkpoint.sh)读取 ABI 18 交接目录里保存的 ABI 17 原始事件。旧版有两个模块出错，所以只从两端都记录 `PASS` 的事件建立基线。按模块、测试标识和出现次数对比四种组合，保留新增与丢失清单。新版本的模块、选择规则和测试辅助实现都有变化，新增事件不能直接解释为修复数。上游的泛型测试在可选导入失败时会省略一组类型，所以另用强制导入样例直接验证别名、弱引用和日志读写。

`PYAOT_PSF_REPLAYS` 可选，格式为用空格分开的 `模块名=额外轮数`。全组成功后，脚本复用本次构建的 ELF 和选择规则，在新工作目录中重新运行这些模块。每轮比较除耗时外的统计字段和排序后的通过 ID，保留重复出现次数。结果在 `replays/<模块名>/`，核对失败会使脚本以非零状态退出。额外轮次不加入主表。建议另外核对 `concurrent_futures.test_init` 和 `os.test_os` 的各轮错误输出。

统计键为模块、测试标识与出现次数。子测试、类级跳过和排除会使事件数与方法总数不同。`matched_pass` 要求两端都记录通过。应分别查看 `oracle_pass_only`、`native_pass_only` 以及按优化等级对照的 `*-mode.diff`。模块没有完整结束记录时，即使未输出失败事件也不能通过。比较优化模式时，只在 `io.test_general` 和 `urlparse` 的 `SKIP` 子测试名称中统一函数表示里的内存地址。每次替换都记入 `normalized-skips.tsv`，所有原始 ID 仍保留在 `native.tsv.xz`。空白的模式差异文件表示上述处理后两模式的状态事件一致。该处理不影响通过计数。`exclusions.json` 按参考端排除事件列出匹配的规则。单条规则可以排除一整个类，同一事件命中多个不同原因时单列 `overlap`，无法从 ID 确认的事件归入 `unresolved`。每种组合的 `exclusion-differences.tsv` 列出两端排除次数不一致的 ID。`one-sided.tsv` 记录只在一端通过的事件及另一端的跳过记录。`same_id` 代表同一 ID，`subtest` 和 `setUpClass` 代表相关子测试或整个类的跳过。关联记录用于定位问题，不能补记为通过。`reasons.json` 按原因汇总，保留无对应跳过记录的项目。上游选择范围有限，不能外推到所有 Python 项目。

### 复核额外轮次的计时差异

主轮的 `summary.json` 在额外轮次开始前生成。还要核对脚本退出状态、`replays/` 中实际完成的轮数及错误输出。若某个模块的附加检查失败，保留该目录，在新的输出目录中复核相同输入和产物。不能用主轮成功或后来通过替换失败记录。

交付报告在 `upstream.prior_failed_attempts` 分别列出主轮断言失败和附加检查失败的记录。[复测汇总脚本](../scripts/summarize-psf-attempts.sh)检查留存的非零退出状态、失败事件及其轮次，并按分组核对编译器、目标库和 ELF 摘要。仅附加检查失败时，完整复测的主轮通过标识、重复次数和各模块状态计数都应一致。主轮出现断言失败时，复测必须保留原先通过的所有事件，新增通过的标识与次数须逐一对应原失败。两种情况都保留首次结果。单独执行某条断言无法替代整轮复验。

修复 `print` 之前的预检中，x86-64 优化版追加运行 `os.test_os` 时发生过纳秒定时器断言失败。以下第一条命令用两个并发测试进程重跑整组选集，原版断言保持不变。仅在拥有本地计时报告和测量脚本时执行第二条，在五种环境独立测量系统时钟与剩余时间。测量结果不计入上游通过数。

```bash
PYAOT_ARCH=x86_64 PYAOT_MODE=optimized PYAOT_PSF_BACKEND=native PYAOT_PSF_JOBS=2 \
    PYAOT_PSF_REPLAYS="concurrent_futures.test_init=4 os.test_os=2" \
    bash scripts/verify-psf.sh "$OUT/repeat-x86_64-optimized"
# 可选，需要本地计时报告
bash reports/candidate-abi22/timerfd-replay/nanoseconds/run.sh "$OUT/timer-window"
```

对比各分组的 `.build.json` 中 `compiler_sha256`、`runtime_sha256`、`target` 与 `artifact.sha256`。还要比对实际通过的事件。可用 `bash scripts/compare-psf.sh --export "$OUT/repeat-x86_64-optimized"` 取得按模块名和测试标识排序的记录。

## 5. 内存、持续运行和性能

```bash
bash scripts/memory.sh "$OUT/memory"
bash scripts/soak-matrix.sh 3600 "$OUT/soak"
bash scripts/summarize-soak.sh "$OUT/soak" "$OUT/lifecycle"
"$TOOLS/pyaot-bench" --compiler "$PYAOT" --oracle "$ORACLE_PYTHON" \
    --advise-cold --rounds 15 --launches 40 --output "$OUT/perf.json"
jq -ef scripts/summarize-bench.jq "$OUT/perf.json" >"$OUT/measurements.json"
```

内存脚本在本机目标上对比常规运行与压力回收，并运行 Memcheck。持续运行按四个进程各自的单调时钟核对至少 3,600 秒，记录批次、对象计数、回收、RSS 和文件描述符。[持续运行汇总](../scripts/summarize-soak.sh)会核对每个程序的摘要、目标、构建模式、单调时间、回收和清理结果。`first_mean` 与 `last_mean` 是首末各十分之一采样窗口的算术平均数。采样包括进程启动，异架构进程包含转换环境的额外消耗。验收不要求连续 24 小时。

基准请避开并发编译和其他重负载。对比 CPython、原生通用和优化版本，按轮换序运行并检查答案。`--advise-cold` 只向内核建议回收主文件映射的缓存，无法保证整台机器的冷缓存。峰值 RSS 使用 `wait4` 记录，并发进程的占用未求和。显式模块缓存请另传 `--cache-dir DIR` 和独立的 `--output`。保留所有单轮数据。[性能汇总](../scripts/summarize-bench.jq)复算中位数和 P95，校验各轮顺序及样本数。比值 `optimized_over_generic` 使用优化版耗时除以通用版耗时。大于 1 代表优化版更慢。用 `--only` 加逗号分隔的名称复测 `repeat_over_10pct` 中列出的项目。

## 6. 组装和复核本地工具包

```bash
bash scripts/collect-notices.sh "$OUT/notices"
for trial in first second; do
    bash scripts/assemble-kits.sh "$AUDIT/$trial" "$OUT/notices" \
        "$OUT/matrix.json" "$OUT/kits-$trial"
done
cmp "$OUT/kits-first/SHA256SUMS" "$OUT/kits-second/SHA256SUMS"
bash scripts/check-kits.sh "$OUT/kits-first" "$OUT/installed"
bash scripts/check-offline-kit.sh "$OUT/kits-first" "$AUDIT/first" "$OUT/offline-kit"
```

[断网安装检查](../scripts/check-offline-kit.sh)在 AArch64 机器上复用隔离构建的工具目录，隐藏 `cargo`、`rustc`、Rust 目标库和依赖源码，保留原生开发文件及 LLD。它用解压出的编译器构建 README 的 `square.py` 和本地 wheel 的 `slugify`，对两个目标都执行 `inspect`。运行时再换到只放程序、加载器和系统库的目录，验证六次调用。

两个工具包共用同一份经核验的兼容矩阵、文档与第三方说明。另有两份独立示例包，直接采用干净构建中对应的优化版 ELF。安装测试解压到含空格的路径，清除支持库覆盖变量，核验编译器与两套支持库摘要，再交叉构建、检查并执行示例。安装测试还会核验 `doctor` 的成功报告和缺少工具、运行库时的结构化诊断。每个安装目录还会重建三个应用示例、一个源码项目、一个 wheel 命令和一个内联声明依赖的单文件脚本。两个安装包的域名转换结果均与独立 CPython 运行比对，另行检查源码项目缺少可选依赖时的错误输出。

每个编译器、目标和优化模式的组合都会从随包说明提取 [`add.py`](KIT.md)，编译一次再换三组操作数。前两组为整数溢出与负数，第三组把刚生成的 ELF 摘要分成两段作为文本输入，在链接完成后才确定内容。检查整数结果、字符串拼接和自定义类的运算符分派，并要求不同编译器架构对同一目标和模式生成相同的 ELF。明细保存在 `$OUT/installed/dispatch/results.tsv`。

[安装后项目验证](../scripts/check-kit-projects.sh)还会用每个解压后的编译器构建日志统计、清单校验、动态插件和 `slugify` 命令行入口。后者使用测试库中锁定的两个 wheel。运行目录仅提供生成的程序和清单示例的外部文件。独立示例包另测两种架构共十八个场景，包含校验成功、内容不符、文件缺失、JSON 语法错误和参数缺失。该流程不包含上传或对外发布。
