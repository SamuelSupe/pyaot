# 从 Python 源码到原生 ELF

本文跟踪 PyAOT 0.1.0、ABI 22 的实际实现。要编译项目，先读[工具包指南](KIT.md)。要确认兼容性，先看[兼容范围](support.json)与[已知缺口](../GAPS.md)。

## 代码在哪里执行

```text
.py、包、wheel、资源
    ↓ 读取输入，解析依赖和作用域
带位置的语法树 → 控制流图 → LLVM IR → 目标文件
                                        ↓ 链接 Rust 原生支持库
                                     Linux ELF
                                        ↓ 加载
                               入口函数 → 本机函数表
```

生成的程序包含用户函数、所需模块、运行时数据和静态链接的 Rust 支持代码。它仍使用 GNU/Linux 加载器和系统库。编译器、LLVM、Python 解释器和原始源码树都不需要随应用安装。外部数据和应用主动启动的命令由部署环境提供。

[LLVM 代码生成](../compiler/src/llvm.rs)为每个函数生成机器码入口。进程的 `main` 把参数、只读元数据和函数地址表传给 `pyaot_start_v22`。[启动入口](../runtime/src/ffi.rs)核验元数据版本、函数数目与地址表长度，再初始化执行上下文。[调用帧](../runtime/src/frame.rs)按函数编号取入口并直接调用。类型判定、哈希、方法查找和异常构造等动态操作可以进入 Rust 函数。

代码里的 `Vm` 保存对象、模块、异常和当前调用栈。程序的控制流已经编入机器码。[ABI](../abi/src/lib.rs) 和[元数据格式](../abi/src/metadata.rs)描述函数签名、名称、常量、来源位置和资源。调试信息中可能有源码文本。运行时不会逐条解释语法树、Python 字节码或编译器的中间表示。

## 分发包与导入图

[元数据收集](../compiler/src/project/packages.rs)按用户指定的搜索根定位 wheel 和解包目录。分发包名称、插件入口和模块名称分别处理。选择插件后，在导入图中加入延迟加载的边，并核对目标根。只有运行中的应用会加载或调用它。收集的只读数据和显式资源使用同一套名称冲突检查。

[源码项目配置](../compiler/src/project/packages/manifest.rs)将选中的静态字段转换为内存中的 `METADATA` 和 `entry_points.txt`，复用分发包检查、入口解析和运行时元数据查询。可选组在原有条件整体外再加一层 extra 条件，避免原表达式含有 `or` 时错误激活依赖。项目后端、工具配置和原始 TOML 文件不会被当成模块执行。

[脚本元数据](../compiler/src/project/packages/script.rs)和后续解析使用同一份已解码的源码。只有显式要求时才检查脚本与[依赖组](../compiler/src/project/packages/groups.rs)。依赖组通过栈展开引用，区分当前路径内的循环和不同分支上的合法重复。预检在入口无效时也可能写出诊断结果，因此[输出检查](../compiler/src/publish.rs)在发现模块之前就核实显式输入与待创建路径。

[依赖预检](../compiler/src/project/packages/dependencies.rs)先验证各包的 Python 版本条件，再按目标环境遍历基础需求和每个已启用的 extra。每一对分发名和 extra 只入队一次，因此循环声明也会终止。涉及部署内核的条件保留未知值。只有可能的分支都得到同一个结果时才作确定判断。失败发生在生成 LLVM IR 和替换输出文件之前。

[本地 wheel 选择](../compiler/src/project/packages/wheelhouse.rs)仅在给出 `--wheelhouse` 时运行。先按文件名建立索引，再按缺少的分发名打开候选。每次试选都重新检查当前分支的全部需求、可选项和目标条件。无解时退回上一个选择并丢弃本分支的归档。只有完整解才会加入搜索路径、入口表与报告。已显式选中的目录或归档保持原顺序。[回归脚本](../scripts/check-wheelhouse.sh)覆盖真实依赖、条件循环、冲突回退、归档身份和输出保护。

[显式适配](../compiler/src/project/adapters.rs)以实际解析到的模块为单位校验原文摘要。一个适配器可以包含多份独立规则。例如只导入 `pygments.lexers` 时只校验并改写词法分析器入口。若随后引入 `pygments.formatters`，则另外验证格式化器入口。每份改写都保留外部行号，记录源文件和变换后的摘要。用户提供的文件保持原样。

## 作用域、诊断和对象字段

[名称绑定](../compiler/src/sema.rs)按词法作用域检查 `global` 和 `nonlocal`。声明前的普通赋值、读取、参数和注解各有不同的限制。导入也会绑定名称，但允许在同名导入之后声明。在推导式中，第一段可迭代对象由外层作用域求值，后续子句中的普通变量属于内部作用域。

[诊断定位](../compiler/src/diagnostics/syntax.rs)使用解析器的词元范围识别出错的参数、表达式、绑定目标和插值字符串。位置经源文件映射还原，行列从 1 起算，列按 Unicode 码点计算。重复参数的检查使用类私有名称改写后的绑定名，并把错误指向实际冲突的形参。CPython 3.15.3 在部分作用域错误中按 UTF-8 字节偏移报告位置。例如 `def f(标识, 标识): pass` 的第二个形参从第 11 个码点、第 15 个字节开始。PyAOT 报第 11 列。对照测试保留双方原始列号，包括 CPython 的列号 0。

[异常字段](../runtime/src/fault/members.rs)由原生描述符访问。构造时 `args` 可参与初始化其他字段，重新赋值后各字段独立。用户属性仍由实例字典保存。[循环回收器](../runtime/src/gc.rs)遍历两类引用，包括异常值反向指到异常自身的情况。

## 同一个加法函数可以接收什么

在[工具包示例](KIT.md)里，`add(a, b)` 只写了一行 `return a + b`。两个参数为整数时，超过机器字范围的和仍然精确。传入字符串时会拼接文本。传入两个 `Label` 实例时则会执行类中定义的 `__add__`，在两个标签之间插入斜杠。三种调用都在同一份程序里，操作数来自运行时参数。

[安装测试脚本](../scripts/check-kits.sh)从工具包说明中提取示例，分别传入三组参数，核对计算结果和输出。最后一次运行的文本在链接完成后才从程序文件的摘要中取得。

## 以整数乘积为例

[整数示例](../examples/integers.py)从命令行读取一个数，计算加一、除以三的商和余数，并用循环计算阶乘。可以在本地 OrbStack Ubuntu 中检查编译过程。在源码目录执行，`PYAOT` 指向已经构建或解压的编译器。

```bash
out=$(mktemp -d)
"$PYAOT" build examples/integers.py --release -o "$out/product" --emit-dir "$out/evidence"
"$out/product" 9223372036854775807
"$PYAOT" inspect "$out/product" --manifest "$out/product.build.json" --evidence-dir "$out/evidence"
jq '.optimizations[] | select(.function == "product")' "$out/product.build.json"
```

使用 [`doctor`](../compiler/src/doctor.rs) 可以单独验证本机工具链。它创建临时入口，复用下面的编译和链接路径，并返回目标库、工具和 ELF 信息。请求 `--run` 时，它还会在清空环境、禁用命令搜索的条件下运行临时程序，以命令行参数触发整数溢出并验证结果。

1. [命令入口](../compiler/src/main.rs)调用[项目发现](../compiler/src/project.rs)。这里使用 Ruff 的 Python 3.15 解析目标。作用域和名称绑定由[语义分析](../compiler/src/sema.rs)及[闭包捕获分析](../compiler/src/lower/captures.rs)处理。`check` 在生成中间表示和诊断后即可返回，不运行用户模块。
2. [控制流转换](../compiler/src/lower/mod.rs)将表达式、循环、异常处理等写成[函数与基本块](../compiler/src/mir.rs)。一次调用有目标寄存器、参数、源码位置和失败去向。普通分支、异常分支和循环退出可以有不同的释放集合。
3. [标量特化](../compiler/src/scalar.rs)分析局部值和循环。满足条件时以带标记的整数执行。假设失效时将局部状态还原到通用路径，继续当前操作，避免重复计算此前已执行的表达式。乘积超过小整数范围后仍需精确计算。示例第一行应为 `9223372036854775808`，最后一行为 `265252859812191058636308480000000`。
4. [工具链](../compiler/src/toolchain.rs)驱动 `opt`、`llc` 和链接器，记录目标、工具版本、摘要、优化决定和各阶段耗时。[产物检查](../compiler/src/artifact.rs)核验 ELF。保留 `--emit-dir` 后可以复查 IR、目标文件及链接输入。[审计脚本](../scripts/audit-evidence.sh)可核对两个目标的链接输入。

`--release` 开启优化。`--no-specialize` 可以保留 LLVM 优化并关闭 PyAOT 的特化。进一步定位时可分别使用 `--no-integer-guards`、`--no-scalar`、`--no-range`、`--no-slot-opt`。请看[开关检查](../scripts/check-specialization.sh)中的整数边界、自定义运算、替换 `range` 和副作用样例。构建清单记录生成了哪些路径，实际运行采取的分支还取决于输入。

## 扩展语言语义时应维护的约定

| 边界 | 实现和检查方法 |
|---|---|
| 值与所有权 | [值表示](../runtime/src/value.rs)用一个 64 位字表示值。奇数编码有符号小整数，范围为 −2⁶² 至 2⁶²−1。小的偶数值保留给单例和内部状态。堆值拥有一个强引用。[原生调用接口](../runtime/src/ffi.rs)在调用期间借用输入槽，成功返回一个拥有所有权的值。新增操作要同时检查成功、异常和提前退出路径。 |
| 异常与清理 | `ERROR` 与 `None` 有不同编码。失败调用沿已生成的边进入处理块。修改 [try、循环及清理控制流](../compiler/src/lower/control.rs)时，复验 [finally](../tests/cases/s09.py)、[上下文管理器解包](../tests/cases/s12.py)和[生成器异常隔离](../tests/cases/s13a.py)。 |
| 生成器和协程 | [恢复逻辑](../runtime/src/generator.rs)保存调用帧、异常上下文和恢复位置。挂起函数入口按恢复编号跳到已生成的基本块。测试 `send`、`throw`、`close`、取消和重入，以及[长时间不产出的过滤条件](../tests/cases/lib_signal_generator.py)。 |
| 内存和终结 | [引用计数和循环回收](../runtime/src/gc.rs)跟踪仍可能成环的对象。弱引用、终结器与复活会使清理顺序可见。修改堆引用时同时检查对象遍历和断环逻辑，用[压力回收与 Memcheck](../scripts/memory.sh)及[生命周期样例](../tests/soak/lifecycle.py)复验。 |
| 模块与资源 | [文件解析](../compiler/src/project/resolver.rs)按父包选择搜索路径。[运行时导入](../runtime/src/modules.rs)负责执行已链接的模块。收集依赖与执行模块分开发生。检查循环导入、首次初始化失败后重试、命名空间包和显式插件。新增模块需复核 `pyaot modules` 与实际可调用接口。 |
| 缓存与输出 | [模块缓存](../compiler/src/cache.rs)按 IR、目标、ABI、优化参数和 LLVM 工具标识匹配。缓存命中后仍链接本次指定的原生支持库。只使用可信的本地缓存。[发布逻辑](../compiler/src/publish.rs)在目标旁暂存，安装出错时尝试回退。跨多个文件的替换不具备断电原子性，中断后使用 `inspect` 复核。 |

若调整共享布局或调用约定，请同步核对 ABI 版本、编译器、两个目标静态库、缓存与报告。扩展前先冻结一个可观察的 Python 行为，再运行[验证流程](VALIDATION.md)。CPython 只用于参考结果和测试工具，生产构建与执行的独立性由[离线构建](../scripts/audit-build.sh)、[链接审计](../scripts/audit-evidence.sh)及[隔离执行](../scripts/audit-run.sh)分别验证。
