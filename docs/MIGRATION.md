# 把 Python 项目迁移到 PyAOT

当前目标为 Python 3.15 语义和 Linux GNU ELF。先选定一个已有测试输入的真实入口。保存 CPython 3.15.3 运行时的参数、环境、标准输入、输出、错误输出、退出码和文件变化。用工具包构建应用时，准备 PyAOT、目标支持库、LLVM 工具、链接器和目标系统开发文件。构建好的 ELF 已包含 PyAOT 支持库。部署机需要匹配的 Linux 加载器、系统库与应用使用的外部数据。参考解释器仅用于生成对照数据。

## 1. 确定入口和依赖

下面的命令假设 `pyaot` 在 `PATH` 中，项目和依赖文件名需替换为自己的路径。一次只使用一种入口。

```sh
pyaot check main.py --root vendor --report check.json >/dev/null
pyaot build main.py --root vendor -o app
pyaot build -m mypkg.cli --root src -o my-cli
pyaot build myapp.pyz -o archive-app
pyaot build --console-script slugify \
  --root python_slugify-8.0.4-py2.py3-none-any.whl \
  --root text_unidecode-1.3-py2.py3-none-any.whl -o slugify
```

- `check` 默认将 JSON 写入标准输出。`--report check.json` 还会保存一份文件。大型项目的报告可能很长，示例中将重复的输出重定向到 `/dev/null`。先检查命令退出码，再核对报告中的 `status` 和 `diagnostics`，避免误读之前的结果。
- 目录和 ZIP 入口需含 `__main__.py`。以 `-m` 构建包时保留包上下文和相对导入。编译目录会影响模块查找，建议在干净项目目录执行。
- 按优先级重复指定 `--root`。目录、ZIP 和纯 Python wheel 都可以参与解析。编译器不读取宿主 Python 的 `site-packages`，不会运行安装钩子或下载依赖。可用 `--wheelhouse DIR` 从本地目录选择传递依赖。供应同名模块前，核对构建报告中的 `sources`、`archives` 和导入边。
- `W201` 提示静态依赖未找到。程序可能按设计捕获 `ModuleNotFoundError`，需实际运行使用该依赖的分支。`W202` 提示运行时才知道模块名。为所有允许选取的插件添加 `--include mypkg.plugins.csv` 等参数。部署后向磁盘添加新源码无法扩充已生成的程序。
- 包内数据可通过资源接口读取。额外文件用 `--resource defaults.json` 或 `--resource config/defaults.json=assets/defaults.json` 登记。虚拟资源只读，要求可变文件、真实系统路径或文件描述符的接口应显式接收外部路径。不要把凭据等敏感数据嵌入 ELF。

### 使用源码项目配置

项目在 `pyproject.toml` 的 `[project]` 下静态声明了名称、版本和命令入口时，可以直接选择命令。以下命令从示例项目所在目录执行。

```sh
pyaot check --pyproject pyproject.toml --project-root src \
  --console-script pyaot-text --entry-point pyaot_text.filters \
  --collect-data text_filters --report plan.json
pyaot build --pyproject pyproject.toml --project-root src \
  --console-script pyaot-text --entry-point pyaot_text.filters \
  --collect-data text_filters -o pyaot-text
./pyaot-text initials A native command
```

- `--project-root` 相对于项目文件目录，省略时取项目文件目录。对 `-m` 和 `--console-script`，它替代启动编译器时的工作目录。显式文件入口仍先查脚本目录，再查项目源码及其他 `--root`。
- 默认核验 `requires-python`、`dependencies` 和已启用的 `optional-dependencies`。用 `--extra NAME` 选择可选组，可重复。选择某个组会要求提供相应分发包。缺少依赖会阻止构建。未选择的包若已在搜索路径中仍可能被静态导入。
- `[project.scripts]` 可用作控制台入口。`[project.entry-points]` 与 `[project.gui-scripts]` 的元数据也能供程序查询。按需用 `--entry-point` 声明要编译的插件。报告的 `pyproject` 字段记录文件名、摘要、搜索根编号和可选组。
- 只生成名称、版本、摘要、依赖、可选组和入口表等运行时元数据。不会把完整 TOML 或 `[tool]` 配置自动装入程序。项目文件须为不超过 4 MiB 的普通 UTF-8 文件。编译器不会调用构建后端、下载依赖或生成缺失源码。元数据需要动态计算时，请先准备含已解析元数据的纯源码 wheel。项目里的直接 URL 依赖会被拒绝。详见 [PyPA 项目配置规范](https://packaging.python.org/en/latest/specifications/pyproject-toml/)。

### 单文件脚本与依赖组

`--script-metadata` 要求入口文件包含一个完整的 [PEP 723 脚本元数据块](https://packaging.python.org/en/latest/specifications/inline-script-metadata/)。用法可以参考工具包中的 `examples/domain.py`。如果已在本地准备了 `idna` 的纯源码 wheel，在工具包根目录执行

```bash
./bin/pyaot build examples/domain.py --script-metadata \
  --root vendor/idna-3.10-py3-none-any.whl -o domain
./domain 例子.中国 café.example
```

输出依次为 `xn--fsqu00a.xn--fiqs8s` 和 `xn--caf-dma.example`。脚本声明的 `requires-python` 及 `dependencies` 会参与离线检查。省略选项时，编译器按普通注释处理。扫描按入口文件的源码编码解码后逐行匹配，只处理顶格的 `# /// script` 块。避免在多行字符串中放置外观完全相同的块。未闭合的块被忽略，多个完整块会报错。单个块最多 4 MiB。`[tool]` 不参与依赖检查。

有些项目会把测试或开发依赖放在 `[dependency-groups]` 表。此时配合 `--pyproject pyproject.toml` 使用可重复的 `--dependency-group NAME`。例如

```toml
[dependency-groups]
base = ["idna>=3.9"]
cli = [{include-group = "base"}, "idna<4"]
```

`--dependency-group cli` 会按顺序核对两条约束，允许同名依赖重复出现。这种用法允许文件只有依赖组，没有 `[project]` 表。循环引用、组名归一化后冲突、未找到组以及所选组含无法解释的条目都会中断构建。单次调用最多展开 65,536 个条目，包含组引用，依赖字符串累计上限为 8 MiB。依赖组与 `--extra` 分开处理，组约束不会作为项目的 `Requires-Dist` 写入分发元数据。见 [PyPA 依赖组规范](https://packaging.python.org/en/latest/specifications/dependency-groups/)。

### 离线检查分发包和插件

下面的 `vendor/` 是用户已解包的纯 Python 依赖目录，包含模块和各自的 `.dist-info/`。在项目目录执行。先检查再生成程序时，两条命令应使用相同的目标和依赖参数。

```sh
pyaot check --target x86_64 --console-script slugify --root vendor \
  --distribution python-slugify --distribution text-unidecode \
  --collect-data text_unidecode --require 'python-slugify~=8.0' --report plan.json
pyaot build --target x86_64 --console-script slugify --root vendor \
  --distribution python-slugify --distribution text-unidecode \
  --collect-data text_unidecode --require 'python-slugify~=8.0' -o slugify
```

- 分发名 `python-slugify` 和导入名 `slugify` 可以不同。每个 wheel 根自动提供元数据。目录按 `--distribution NAME` 选择，匹配时忽略大小写并归一化连字符、下划线和点。只收集标准元数据、入口和许可等文件，跳过安装器写入的 `direct_url.json`。同名分发包只能选一份。
- 应用若通过 `importlib.metadata` 查找插件，使用 `--entry-point markdown.extensions` 收集整组模块，或 `--entry-point markdown.extensions=tables` 只收集指定项。还需选择提供入口的分发包，例如 `--distribution Markdown`。此操作不调用插件。入口引用的对象和插件内部的其他动态导入仍需运行验证。
- `--collect-data PACKAGE` 按导入名递归收集包内只读文件。跳过隐藏项、Python 源码、缓存和常见可执行文件，拒绝遍历符号链接。目录收集共限 65,536 项、256 MiB，单文件上限 64 MiB。提交成品前复核报告中的 `resources`，尤其是配置和用户数据。只需要少数文件时优先用 `--resource`。
- `--check-dependencies` 校验全部已选元数据的 `Requires-Python`、`Requires-Dist` 和请求的 `Provides-Extra`。可重复的 `--require '包名[可选项]>=版本'` 增加应用约束并自动开启检查。未给出 `--wheelhouse` 时，所有基础依赖和逐级启用的可选依赖都要显式提供。依赖检查不会自动把包中的每个模块加入导入图。
- 检查按目标 Linux、`aarch64` 或 `x86_64`、Python 3.15.3、`implementation_name=pyaot` 和 `platform_python_implementation=PyAOT` 判断条件。无法从架构确定的内核版本条件、需要核验来源的直接 URL 均会明确报错。未开启检查时沿用按导入图编译的行为。
- 查看 `plan.json` 中的 `dependency_check`。其中 `requirements` 逐项列出来源、要求、已选版本和状态，`enabled_extras` 记录启用的可选项。预检失败会返回非零，`errors` 汇总各个问题。请保管好含有原始分发元数据的构建清单和程序。

### 从本地 wheel 目录选择版本

将候选包放在 `vendor/` 目录下。例如目录里已有 `python_slugify-8.0.4-py2.py3-none-any.whl` 和 `text_unidecode-1.3-py2.py3-none-any.whl`，可以让编译器根据前者的元数据选择后者。

```sh
pyaot check --console-script slugify --require 'python-slugify~=8.0' \
  --wheelhouse vendor --report slugify.json
pyaot build --console-script slugify --require 'python-slugify~=8.0' \
  --wheelhouse vendor -o slugify
./slugify 'Café & 工作'
```

- 直接需求来自 `--require`、`--distribution`、选中的项目、脚本、依赖组或已选分发包的元数据。编译器不会根据 `import` 语句猜测分发名。目录可以重复指定。已用 `--root` 选中的 wheel 会固定在本次构建中。
- 每个目录只扫描一层普通文件。支持纯源码、无平台限制的 wheel，如 `py3-none-any`、`py2.py3-none-any` 和不晚于目标版本的 `py3N-none-any`。选中时核对文件名、`METADATA` 的名称和版本、`WHEEL` 的纯源码标记及兼容标签。源码包、符号链接、依赖 CPython ABI 的包及平台专用包不进入候选集。参见 [wheel 格式](https://packaging.python.org/en/latest/specifications/binary-distribution-format/) 与[兼容标签](https://packaging.python.org/en/latest/specifications/platform-compatibility-tags/)。
- 在满足[版本约束](https://packaging.python.org/en/latest/specifications/version-specifiers/)的候选中，PyAOT 先尝试稳定版，按版本号、构建号从高到低选择，再比较目录顺序和文件名。若后续约束冲突，回退到其他选择。最终导入图只会接收成功分支。损坏或元数据不一致的候选在打开时会中断检查。最多尝试 4,096 次，超过后可收紧版本范围或用 `--root` 固定一个包。
- 以上是 PyAOT 的离线选择规则。它不安装包，也不读取 pip 配置或锁文件。需要复现选择时保留选中的归档，对照 `archives[].sha256` 核验内容，并用相同的目标和项目参数构建。

### 能编译，运行时却找不到文件或模块

在固定的 30 个应用中，只传入口时四种目标与模式组合均能构建 30 个程序，其中 24 个运行结果与参考一致。另六个应用需要显式声明资源或包目录。下表以源码仓库的 `tests/apps/` 为当前目录。编译器工具包不含这份测试库。

| 编号 | 入口 | 需追加的构建参数 |
|---|---|---|
| C09 | `Python/project_euler/problem_018/solution.py` | `--resource triangle.txt` |
| C10 | `Python/project_euler/problem_022/sol1.py` | `--resource p022_names.txt` |
| M01 | `Python/data_structures/suffix_tree/example/example_usage.py` | `--root Python` |
| M02 | `Python/project_euler/problem_005/sol2.py` | `--root Python` |
| M09 | `colorama/demos/demo01.py` | `--root colorama` |
| M10 | `colorama/demos/demo02.py` | `--root colorama` |

这两种参数使用不同的路径基准。上表的资源文件相对于入口脚本所在目录查找。包根目录相对于运行编译命令的工作目录解析，应当包含待导入的顶层包。可在 `.build.json` 里检查 `resources`、`sources` 与 `imports`，然后把生成的程序移到独立目录测试。

## 2. 处理不兼容路径

| 现象 | 迁移办法 |
|---|---|
| `E100` 到 `E103` | 检查首个语法、作用域或编码诊断。当前按 3.15 解析，旧项目需复核保留字、导入及注解行为。 |
| `E204`、`E205` | 检查源码根边界、资源名、路径冲突和文件是否存在，避免把代码作为数据登记。 |
| `E206` 到 `E210` | 检查 wheel 元数据、适配摘要、入口名称、重复分发包以及 `console_scripts` 指向的对象。 |
| `E211` | 检查插件组名、入口名、所属分发包及搜索路径顺序，确认目标模块未被同名源码遮蔽。 |
| `E212`、`E213` | 先修正依赖声明或补充分发元数据，再根据 `dependency_check` 中的来源、缺包、版本冲突和环境条件修改选择。 |
| `E214` | 检查 TOML 格式、静态名称与版本、源码目录、依赖组、插件分组以及是否声明了动态元数据。 |
| `E215` | 查看入口文件的脚本元数据块、起止标记、TOML 字段类型和位置。该选项只接受单文件脚本。 |
| `E216` | 核对 `--wheelhouse` 目录、归档文件名与内部元数据。若搜索次数超限，可缩小版本范围。 |
| `E501` | 检查输出路径、输入文件、硬链接与符号链接。诊断报告应放在收集的包数据和分发元数据目录外，避免覆盖输入或在下一次构建时引入自身。 |
| `E301`、`R301` | 用静态函数、注册表或构建前已生成的源码替代运行时 `eval`、`exec`、`compile`。`--defer-dynamic-code` 可保留未执行的可选分支。调用受限内建时仍报告带位置的 `R301` 并以 78 退出，异常捕获不能把它变成成功。 |
| `E302` | 换用纯源码实现，或为所需功能实现独立的 Rust 接口。CPython 二进制扩展、`abi3` 和字节码不属于支持的输入。 |
| `E502`、`E503` | 查看外部工具命令、版本、目标开发文件和目标支持库。交叉编译要区分编译器架构与目标架构，支持库必须匹配版本、ABI 和目标。可用 `pyaot doctor --target 目标` 独立检查。 |
| `E505` | `doctor --run` 已生成探针，但无法在当前环境启动或结果异常。检查加载器、系统库、临时目录执行权限和架构。 |

若依赖包含动态代码，先用 `check` 找到触发 `E301` 的具体文件和导入链。仅当该分支对目标工作负载可选时，再试 `--defer-dynamic-code`，并覆盖会切换分支的输入。固定测试中有程序在延后检查后可以处理全部给定输入，也有程序会在初始化阶段执行 `exec` 或 `compile` 并以 `R301` 退出。延后检查不会提供动态代码执行能力。

默认策略会将分析到的直接调用逐项写入 `diagnostics`，包含 `module`、`builtin`、行列和 `import_chain`。若报告有 `dynamic_code`，其中的 `calls` 按源码位置计数。遇到其他错误提前中断时，`scan_complete` 为 `false`，修复最后一条错误后要重新检查。即使扫描完成，通过别名、属性或条件绑定间接调用的情况也可能只能在运行时发现。

`dynamic_code.adapter_candidates` 只列出模块名、源码摘要和调用行均与内置适配规则匹配的候选，`sites` 表示该规则覆盖的调用位置数。检查候选的语义差异后再显式选用。编译器不会自动改写第三方源码。

`six 1.17.0` 与 `attrs 25.4.0` 可分别使用 `--adapter six` 和 `--adapter attrs`。例如使用两个锁定 wheel 的项目可以执行

```sh
pyaot build main.py -o app \
  --root six-1.17.0-py2.py3-none-any.whl --adapter six \
  --root attrs-25.4.0-py3-none-any.whl --adapter attrs
```

适配器仅对指定模块的已知源码摘要生效，在编译时改写内存中的源码。请求的适配器没有匹配实际导入、版本不符或源文件受修改时会报告 `E207`。只给实际使用的包启用对应适配器。产物清单 `adapters` 记录改写前后的摘要，回归测试要保留未适配和适配两组。

`--adapter typing-extensions` 匹配 `typing_extensions 4.15.0`，使用 Python 3.15 的 `annotationlib.get_annotations` 和 `typing.evaluate_forward_ref`。旧版 Python 的字符串求值回退分支不会编入产物。前向引用仍受当前注解实现的限制。

`--adapter pygments` 匹配 Pygments 2.19.2。可以用名称选择内置词法分析器和格式化器，也可在构建时登记插件。从文件运行新源码的 `load_lexer_from_file` 和 `load_formatter_from_file` 会抛出 `pygments.util.ClassNotFound`。

下面的绘制命令插件示例需要源码仓库中的 `tests/ecosystem/ports/local_paint.py` 和配套依赖。工具包不含这份测试库。将编译器的 `bin/` 目录加入 `PATH`，再从源码仓库根目录执行。

```bash
pyaot build tests/ecosystem/port_plugin_styles.py -o paint \
  --root tests/ecosystem/ports --root tests/ecosystem/wheels \
  --distribution local-paint --entry-point pygments.lexers \
  --entry-point pygments.formatters --include pygments.styles.default \
  --adapter pygments
./paint
```

## 3. 核对运行语义

- `os.system(command)` 依赖目标主机的 shell，并返回原始等待状态。取得退出码可使用 `os.waitstatus_to_exitcode`。调用 `setsid`、`setpgid`、`login_tty` 或修改调度优先级时仍受当前 Linux 会话、权限和终端条件约束。
- `subprocess.Popen` 暂不支持 `user`、`group` 和 `extra_groups`。提供非 `None` 的值会在创建子进程前触发 `ValueError`。迁移依赖这些参数的程序时，应在部署环境中明确设置所需的执行身份。不要捕获异常后直接去掉这些参数重试。
- `vars(exc)` 只列实例字典里的属性。若要读取异常的标准字段，直接访问 `exc.args`、`exc.filename` 或 `exc.value` 等属性。为进程间传输自定义异常时，同时检查构造参数和反序列化结果。
- `os.fork()`、`os.forkpty()` 和需要执行子进程回调的路径要能读取 `/proc/self/task` 并确认只剩一个线程。先取走异步 I/O 的结果，尚有未取结果时会立即收到 `BlockingIOError`。运行库先等待已取消或正在收尾的 I/O，再回收线程并检查任务目录。I/O 仍在执行、任务目录仍有其他线程时，各有约 100 毫秒的独立复查时间。回收线程和系统调度还可能增加耗时。无法确认单线程时返回 `EAGAIN`，复查不会重复执行用户回调。普通外部命令的直接执行路径单独处理。
- 对象和语法兼容性按具体用例判断。`pyaot modules` 列出编译器能提供的实现，内部辅助模块也在其中。已导入模块中的单个方法、罕见参数或实现细节仍可能缺失。
- `threading.Thread.start()` 不能启动共享 Python 堆的工作线程。独立计算可以考虑多进程，确保入口使用 `if __name__ == "__main__"` 保护，工作函数可导入，参数可序列化。`spawn` 与 `forkserver` 会重新进入同一可执行程序，不能依赖 `sys.executable -c` 运行脚本。
- `threading` 的锁、条件变量、迭代器封装和跟踪钩子可用于单个 Python 执行线程。有限时等待可以被信号回调唤醒。当前线程无法满足的无限等待会报告 `RuntimeError`。直接调用 `Timer.run()` 会在当前线程等待和执行，`Timer.start()` 与 `Thread.start()` 均不支持。 `fork` 后会按子进程重设主线程的 `native_id`。
- Linux 文件控制支持一组固定布局的 `fcntl` 和 `ioctl` 请求。文件区间克隆、写入周期提示、内存映射建议和套接字选项受目标内核及文件系统限制。常量存在不保证设备实现了操作，未支持的设备请求会抛出 `NotImplementedError`。
- 使用同一个 `multiprocessing` 上下文创建进程和队列。`Queue.put()` 在调用者内完成序列化和数据写入，大消息可能延长调用时间。竞争时 `get_nowait()` 或 `put_nowait()` 可能立即抛出 `queue.Empty` 或 `queue.Full`。需要等待时用有限的非负超时，超时约束的是等待锁和队列条件的时间。不要根据 `qsize()` 预判下次操作一定成功。源码仓库中的 `tests/boundary/queue_contention.py` 演示了工作进程在读写中途被强制终止时的行为。
- 进程池的结果和回调依靠调用方或事件循环推进。需要确定回调已交付时，显式等待结果、处理错误并关闭和回收资源。事件循环中的原生辅助工作不代表任意 Python 函数可在共享堆线程运行。
- 反射、回溯、跟踪、监控及性能分析以原生程序保存的源码信息为基础。依赖 CPython 字节码、精确指令偏移、引用计数、对象内存布局或解释器内部钩子的库需调整。运行时 `ast.parse` 可以产生数据结构，不能执行该结构。
- 原生进程保留用户代码自身的文件、子进程和网络行为。编译器不会隔离任意业务代码。部署前确认外部命令、时区、CA 证书、配置文件和系统库满足实际使用的路径。

## 4. 验证和回退

先比较通用模式与 CPython 的可观察输出，再启用 `--release`。同一项目的调试版本和优化版本请使用不同输出名和证据目录。定位差异时，用 `--release --no-specialize` 区分 LLVM 优化与编译器特化，还可分别禁用 `--no-integer-guards`、`--no-scalar`、`--no-range`、`--no-slot-opt` 所指的优化。

保留输入摘要、构建清单和复现输入。运行 `pyaot inspect app --manifest app.build.json` 核对产物，生成过证据目录时加 `--evidence-dir DIR`。失败的构建可能保留上次成功的输出，自动化必须先检查退出码。只有原生程序的业务测试通过之后再替换线上产物。
