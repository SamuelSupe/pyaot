# 兼容缺口与后续工作

本表对应 **PyAOT 0.1.0、ABI 22、Linux GNU**。数据来自本地候选验证，开发期间的失败和复测分别记录。源码仓库不包含本地运行报告。可参考[验证步骤](docs/VALIDATION.md)和[迁移指南](docs/MIGRATION.md)。

**建议先根据目标项目选择后续功能。** 代码和依赖可在构建时确定的程序适合先试编。若应用依赖动态执行、CPython 二进制扩展或共享 Python 对象的工作线程，应先处理相应的架构缺口。完整 Python 3 兼容仍未达到。

## 1. 交接时的问题已有对应实现和回归

[历史对照脚本](scripts/compare-checkpoint.sh)逐条检查此前两端都通过的记录。部分上游用例会在可选导入失败后省略相应类型，复验时还需强制导入三种代理、进程池结果和三种队列，检查泛型别名、弱引用和 `spawn` 上下文中的日志读写。

| 原问题 | 当前实现与复核入口 |
|---|---|
| `ValueProxy[int]`、`ListProxy[int]`、`DictProxy[int]` 无法构造别名 | [代理类型](compiler/stdlib/multiprocessing.managers.py) 使用 `types.GenericAlias`。检查 [test_genericalias](tests/psf/test/test_genericalias.py) 的 `BaseTest.test_subscriptable` 与 `BaseTest.test_weakref`，另有[代理嵌套及读写](tests/cases/lib_mp_manager_nested.py)。 |
| `get_context("spawn")` 失败并影响日志配置 | [上下文](compiler/stdlib/python315/multiprocessing/context.py) 已有 `fork`、`spawn` 和 `forkserver`。检查 [ConfigDictTest.test_111615](tests/psf/test/test_logging.py)、[重新进入已链接入口](tests/cases/lib_spawn_reentry.py)、[进程池](tests/cases/lib_mp_forkserver_pool.py) 和 [Manager 返回代理](tests/cases/lib_mp_manager_rpc.py)。 |
| 子进程清理、队列与中断语义 | 新增[进程清理](tests/boundary/process_cleanup.py)、[不可序列化对象之后继续收发](tests/cases/lib_mp_pickle_recovery.py)、[信号打断管道及套接字](tests/cases/lib_interrupt_io.py) 等行为测试。 |
| 进程启动继承全局套接字超时 | [内部启动通道](compiler/stdlib/multiprocessing.spawn.py) 显式进入阻塞模式，避免父进程的 `socket.setdefaulttimeout()` 中断握手。[复现用例](tests/cases/lib_mp_timeout_defaults.py) 检查普通套接字保留原设置、两种启动方式和重复启动。 |
| 异步 I/O 完成后紧接着 `fork` 偶发 `EAGAIN` | [I/O 工作线程](runtime/src/stdlib/net/jobs.rs)区分未取走的请求和正在收尾的操作。[派生进程前](runtime/src/stdlib/os/fork.rs)分别给 I/O 收尾和任务目录复查计时，避免等待线程退出耗尽复查时间。仍无法确认单线程时拒绝创建子进程。[复现用例](tests/boundary/fork_after_io.py)检查回调次数、重复创建线程池和未取走的结果。[延迟读目录](scripts/check-fork-recheck.sh)检查遇到旧线程项时是否重新确认。 |
| 工作进程退出后，进程池清理可能卡在 `Queue.get_nowait()` | [进程队列](compiler/stdlib/multiprocessing.queues.py)用随进程退出释放的记录锁串行化访问，限时操作的等待共用一个截止时间。两份游标交替提交，避免半写入的记录覆盖已发布状态。[中断读写用例](tests/boundary/queue_contention.py)分别检查三种启动方式下的竞争、超时、旧消息和容量复用。 |
| 生成器长期不产出时信号延迟，周期计时器在回调内重复触发 | [迭代与恢复入口](runtime/src/ffi.rs) 检查待发信号。[信号处理](runtime/src/signals.rs) 区分内核计时器与主动发送的信号。见[生成器中断](tests/cases/lib_signal_generator.py)、[主动发送与重设](tests/cases/lib_signal_origins.py)和[重复验证](scripts/repeat-signals.sh)。 |
| 包入口、归档和版本不一致 | 已支持脚本、包、模块、ZIP、pyz、纯源码 wheel、分发元数据、插件组、控制台入口、静态 `pyproject.toml`、依赖组及单文件脚本元数据。见[归档](scripts/check-archives.sh)、[打包场景](scripts/check-wheels.sh)、[依赖预检](scripts/check-dependencies.sh)、[项目与脚本预检](scripts/check-pyproject.sh)、[本地 wheel 选择](scripts/check-wheelhouse.sh)和[显式适配](scripts/check-adapters.sh)。 |
| 队列有余量时 `put(timeout=float("nan"))` 错误地拒绝写入 | [信号量](runtime/src/stdlib/semaphore.rs)与[队列](compiler/stdlib/multiprocessing.queues.py)区分参数转换、立即获取和需要等待的路径。[队列用例](tests/cases/lib_mp_queue.py)覆盖非有限值和自定义数字转换。[竞争检查](tests/boundary/queue_contention.py)覆盖等待和中途中断。 |
| 重复声明、注解和类私有名称造成错误的变量绑定 | [作用域分析](compiler/src/sema.rs)按源码顺序检查声明，区分导入和普通赋值，先解析私有名称。见[非法声明](compiler/src/project/declarations.rs)和[闭包用例](tests/cases/check_closure_cells.py)。 |
| 修改异常的 `args` 改变了生成器返回值或退出码 | [原生异常字段](runtime/src/fault/members.rs)分别保存 `StopIteration.value`、`SystemExit.code` 等属性。见[异常协议](tests/cases/check_exception_protocol.py)和[可回收引用](tests/cases/lib_gc_graph.py)。 |
| 反射遗漏原生对象的类属性 | 补齐了一批[成员描述符](tests/cases/lib_reflection_members.py)、[SQLite 游标属性](tests/cases/lib_sql_basic.py)及[套接字超时](tests/cases/lib_socket_pair.py)。原生对象的属性范围仍需按用例确认。 |
| 缺少部分 Linux 进程和终端接口 | 新增 `os.system`、会话、进程组和控制终端操作。见[进程](tests/cases/lib_process_basic.py)与[终端](tests/cases/lib_pty_spawn.py)用例。 |
| 等待中的条件变量未释放递归锁 | [同步接口](compiler/stdlib/threading.py)保存和还原递归层数。[信号等待](runtime/src/stdlib/clock.rs)在信号回调后复查持锁状态。见[定时唤醒、异常和迭代器](tests/cases/lib_threading.py)。 |
| 一些 Linux 文件控制和网络选项缺失 | 增加描述符查询、范围克隆、映射建议及常用 TCP 和 IP 选项。见[控制记录](tests/cases/lib_file_controls.py)、[映射](tests/cases/lib_mapped_io.py)、[套接字](tests/cases/lib_socket_tcp.py)。 |
| Unix 套接字路径超长时异常错误，`connect_ex` 将地址转换或审计回调的异常当作连接结果 | [地址转换](compiler/stdlib/_socket.py)先取得不可变的地址副本并按字节检查。Linux 文件系统路径最多 107 字节，抽象名称含前导零最多 108 字节。审计回调仍能看到原对象。[数据报用例](tests/cases/lib_socket_datagrams.py)检查五种调用、非连续缓冲区、审计顺序、地址变更和错误传播。 |
| 超大分配造成进程异常退出 | [申请容量检查](runtime/src/capacity.rs) 在分配前拦截超过可寻址范围的长度。[回归用例](tests/cases/lib_allocation_limits.py) 同时检查异常类型、导出缓冲区优先级和失败后原内容。仍需按工作负载规划真实可用内存。 |
| `print` 后续参数转换失败时丢失已输出的前缀 | [输出实现](runtime/src/builtins/mod.rs)逐次查找并调用 `write`，保留已经写出的内容。见[自定义流和异常用例](tests/cases/check_redirect.py)及[生成样例回归](scripts/check-generated.sh)。 |

## 2. 当前影响最大的限制

| 优先级 | 触发方式与影响 | 可行路径与后续验收 |
|---|---|---|
| 高 | 运行时执行字符串或新代码对象。`eval`、`exec`、`compile` 默认触发 `E301`。延后检查后，实际走到受限调用仍会以 `R301` 退出。 | 先改成显式注册、已生成的源码或受控的构建期变换。保留原版包和适配版的独立测试。运行时执行任意源码超出本期的纯 AOT 范围。 |
| 高 | `.pyc`、CPython C API、`abi3`、原生扩展和混合 wheel 无法直接复用。 | 先找纯源码后端，或按公开接口实现并测试独立 Rust 模块。优先看目标应用的实际导入与首个阻塞点。 |
| 高 | [线程实现](compiler/stdlib/threading.py) 不启动共享 Python 堆的线程。依赖 `ThreadPoolExecutor`、隐式后台线程或线程回调的库可能在运行时失败。 | I/O 先验证事件循环，独立计算使用进程。若推进共享堆线程，需一起解决对象所有权、循环回收、阻塞 I/O、解释器状态隔离及关停顺序。 |
| 高 | 构建后新增的模块、运行时写入的源码和未声明的插件无法加入导入图。可用 `--wheelhouse` 在已有纯源码包中求解依赖。没有联网安装或构建源码包的功能。 | 固定依赖并核对搜索顺序。按需声明 `--distribution`、`--entry-point`、`--collect-data` 或 `--include`。通过 `--check-dependencies`、`--pyproject` 或 `--script-metadata` 验证所选版本，实际运行各个入口。项目构建后端、动态分发元数据、直接引用和依赖未知部署内核的条件仍需单独处理。 |
| 中 | [进程执行器](compiler/stdlib/concurrent.futures.process.py) 由调用线程或事件循环推动结果和回调。主线程长期停在无关阻塞调用中，回调时机可能不同。私有 forkserver 地址和控制字段不兼容。 | 验证超时、取消、重复关闭、回调重入、长时间不轮询和异常退出。远程 Manager 的当前验证限于本机进程之间的连接。 |
| 中 | [子进程接口](compiler/stdlib/python315/subprocess.py)检查 `os.setreuid`、`os.setregid` 和 `os.setgroups`。当前没有提供这些接口，所以 `Popen` 拒绝 `user`、`group` 和 `extra_groups`。 | [上游用例](tests/psf/test/test_subprocess.py)中的 `test_user_error` 和 `test_group_error` 验证了拒绝行为。它们只在原生端通过，不能作为支持切换执行身份的证据。迁移前先确认服务所需的身份和权限。 |
| 中 | `multiprocessing.Queue` 在调用进程内序列化并写入内存文件。大消息会占用调用者时间，竞争时非阻塞操作可能立即失败。强制终止工作进程还可能发生在取走消息后、应用确认前。 | 使用有限非负超时。需要确认处理结果时单独记录任务 ID 和完成状态。对 `Queue` 的中途读写测试不能推及 `JoinableQueue` 的未完成计数、`SimpleQueue` 的管道或任意崩溃时刻。 |
| 中 | 同一周期计时器在回调期间的后续到期通知会合并，等待回调退出。回调内停表会清掉该计时器的待处理重复通知。在回调中等待同一计时器重入可能无法返回，时序与 CPython 有差别。 | 回调应尽快返回。在回调中主动发信号或重设计时器仍可嵌套调用。[重叠回调样例](tests/boundary/timer_overlap.py)单独验证 PyAOT 的调度行为。 |
| 中 | 调试、回溯和 `sys.monitoring` 使用源码位置。字节码级偏移、跳转写入 `frame.f_lineno`、解释器内部布局和精确引用计数不兼容。 | 先按源码行列、调用顺序与异常链检验工具行为。两个缺少缩进的 `case` 样例中，CPython 使用列号 0，PyAOT 使用第 1 列。 |
| 中 | [UUID v1](runtime/src/stdlib/uuid.rs) 对本进程保持时间单调，同一运行环境中的 PyAOT 进程可保留不同序列。不会和其他实现及后续开机协调，明确返回 `SafeUUID.unsafe`。 | 现有[跨进程压力用例](tests/boundary/uuid_processes.py) 仅验证具体样本，不能用来承诺跨实现、跨重启唯一性。 |
| 中 | 验证环境为单台 OrbStack ARM64 Ubuntu，x86-64 使用架构转换。系统库基线、CPU 行为及性能不能代表其他发行版或物理机。 | 下一批应在独立 x86-64 环境、不同 glibc 基线复验。Mach-O、PE、musl 和其他指令集尚未支持。 |

## 3. 如何读覆盖数据

AArch64 和 x86-64 的通用、优化模式分别执行同一批固定输入。以下四组结果一致，不能据此推断其他 Python 程序的通过率。

| 范围 | 每个组合的结果 | 适用条件 |
|---|---:|---|
| 全部固定样例 | 585 / 588 | 9 个套件共 616 组输入，显式适配与未适配入口分开列出。 |
| [真实程序](tests/applications.json) | 30 / 30 | 保留模块根目录和资源声明，三类各 10 个入口，共 41 组输入。 |
| [省略根目录和资源的对照](scripts/apps-defaults.sh) | 24 / 30 | 30 个都能编译。C09、C10 缺数据，M01、M02、M09、M10 缺模块搜索根目录。 |
| [原始第三方依赖](tests/ecosystem.json) | 28 / 30 | 保留各入口的延后诊断配置。强制使用默认策略时为 21 / 30。 |
| [额外生成样例](scripts/check-generated.sh) | 4,096 / 4,096 | 四个种子，共 64 批。未并入固定样例。 |

真实程序与原始第三方依赖均是固定样例的子集。其余两项对照使用不同条件或额外输入，不相加。

- 1,029 个非法源码都被拒绝，首报行号全部一致，1,027 个首报列号一致。仅 `test_syntax` 中两个 `case` 后缺少缩进的样例存在列号差异。PyAOT 的位置从 1 开始，测试不会把 CPython 的列号 0 转换为 1。可用[非法语法检查](scripts/check-syntax.sh)和[列号差异提取脚本](scripts/syntax-columns.jq)逐项核对。
- [ELF 版本审计](scripts/audit-versions.sh)列出各目标程序的库名、版本和弱引用标志。此前检查两个编译器和 60 个样例时，编译器的最高非弱 glibc 版本为 `GLIBC_2.34`，样例程序为 `GLIBC_2.38`。部署时须单独验证成品和系统库的组合。
- 固定原版用例中，`legacy_six`、`attrs_define` 和 `augassign` 分别依赖运行时构造或编译代码。它们仍受限。可显式适配 `six 1.17.0` 和 `attrs 25.4.0`，必须同时匹配版本和源码摘要。详见[适配定义](compiler/src/project/adapters.rs)。适配后的通过记录不会替换原版结果。
- [第三方包组](tests/ecosystem.json)的 30 个程序中，有 11 个声明了 `--defer-dynamic-code`。保留原依赖和资源，改用默认策略预检时，21 个完成预检，9 个得到 `E301`。其中 3 个首先遇到 `typing_extensions.py` 的 `eval`，4 个遇到 Pygments 的 `exec`，其余两个涉及 `six` 和 `attrs`。按全部位置统计，`typing_extensions` 和 `pygments.lexers` 各涉及 4 个入口，其中 `http_clients` 同时依赖二者。`pygments.formatters` 涉及 2 个入口。该统计按模块分组，不能简单求和。可用[第三方包检查脚本](scripts/check-ecosystem-policy.sh)生成逐例导入链和运行结果。延后诊断只允许未触发受限调用的路径继续工作。
- [适配组](tests/adapters.json)单独测试上述 9 个入口，并检查注解别名、插件、模型和校验器等行为。对 `typing_extensions 4.15.0` 选择 3.15 的注解接口，对 Pygments 2.19.2 支持构建期声明的插件。通过文件加载未编译的词法分析器或格式化器时抛出 `ClassNotFound`。
- 在修复 `print` 之前的一次预检中，x86-64 优化版完成 405 个模块主轮后，首次追加运行 `os.test_os` 时有一条纳秒定时器断言失败。从读取当前时钟到获取绝对定时器剩余时间，偏差为 10.919694 毫秒，上游要求小于 1 毫秒。此前的预检也出现过剩余时间偏短和周期计数偏大的情况。单独测量时能观察到超限，返回值反推的时刻仍在调用前后的时钟窗口内。原失败瞬间缺少完整时间线，不能确定具体延迟来源。不保证亚毫秒级响应。详见[复测步骤](docs/VALIDATION.md#复核额外轮次的计时差异)。
- 在修复 `fork` 的复查时间之前，AArch64 通用版主轮和第一次追加运行 `os.test_os` 通过，第二次追加运行的 `test_timerfd_TFD_TIMER_ABSTIME` 读到剩余 0.994839732 秒，偏差 5.160268 毫秒，未满足两位小数断言。用摘要相同的 ELF 与 CPython 单独执行原断言，各 12 次都通过。两端另各取 10,000 个无附加延迟的样本，未复现该偏差。各加 8 次 11 毫秒延迟后，两端均超过阈值。原失败瞬间没有系统调用时间线，不能确定原因。历史记录在本地报告的 `quality/psf-preflight/`，补充测量不计入通过数。
- 修复后的 AArch64 通用版完成主轮后，第一次追加运行 `os.test_os` 的 `test_timerfd_select` 读到 2 次到期，断言要求 1 次。使用相同 ELF 和 CPython 分别独立运行原方法 12 次，均通过。在首次可读后额外等待 160 毫秒，两个系统均能读到 2 次。单独跟踪的 96 次读数都与内核返回的 8 个字节一致，原始失败原因仍未确定。周期计时器的使用方应处理一次读取累计多次到期的情况。此前失败在本地报告的 `quality/psf-attempts/` 单列。
- 本批 x86-64 通用版首次主轮的 `test_timerfd_ns_TFD_TIMER_ABSTIME` 偏差为 3.325935 毫秒，超过 1 毫秒上限。保留原 ELF 后单独运行同一方法，未跟踪时 20 次通过，跟踪时 19 次通过、1 次失败。该次失败的内核剩余时间为 998,894,592 纳秒，和断言中的 1,105,408 纳秒偏差相符。初次失败没有跟踪记录，具体原因仍未确定。详见本地报告的 `quality/psf-main-attempts/`。
- 本批 x86-64 优化版首次主轮通过，第二次追加 `os.test_os` 时同一断言偏差 25.461797 毫秒。使用独立构建、摘要相同的 ELF 单测该方法，未跟踪时 20 次中有 2 次超限，跟踪时 20 次中有 6 次超限。6 次偏差均与对应的内核读数相符。依赖亚毫秒响应的场景应在目标硬件上单独测量。
- `pyaot modules` 输出的清单有 530 个源码模块和 63 个原生名称。两类有重叠，含内部模块。不能把 592 个去重名称当作完整实现的标准库模块数。
- [选择规则](tests/psf/selection.json) 中的 1,526 个选择器在 CPython 参考端产生 3,747 条排除事件。按唯一原因分类，涉及共享堆线程的有 1,416 条，解释器命令行 813 条，动态代码 647 条，CPython 专有扩展 351 条。另有 11 条同时匹配多个原因，单列且只计一次。其余涉及调试器跳转、运行时导入、套接字族、外部网络、平台条件等。可用[上游汇总脚本](scripts/summarize-psf.sh)生成 `exclusions.json` 逐项检查。
- 排除、执行时跳过、预期失败、仅一端通过和两端实际通过分别记录。选集以 `unittest.TestCase` 为单位，包含测试辅助层调整与固定模板展开，未覆盖完整的 CPython 回归套件。第三方样本以小型程序和有限输入为主，不能给出通用兼容百分比。

## 4. 下一轮建议

1. 选一个实际准备部署的项目，锁定源码、依赖和输入。保存 CPython 的标准输出、标准错误、文件变化及退出状态，先跑通用模式。
2. 将首个失败归为依赖未收集、明确限制、行为差异或环境缺失。在同一个可观察边界补回归，先修静默错误和进程异常退出，再扩展模块数量。
3. 在两种架构、两种模式下重新跑受影响组。只有前后结果稳定一致时才缩小排除规则。按[验证步骤](docs/VALIDATION.md)复验整套候选，保留分项结果和未覆盖项。
