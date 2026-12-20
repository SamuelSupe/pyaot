use super::*;
mod exit;
pub(crate) mod metadata;

pub struct StackEntry {
    pub id: u64,
    pub reflected: V,
    pub owner: V,
    pub env: V,
    pub fun: V,
    pub code: u32,
    pub position: u32,
}

pub struct Vm {
    pub mixed_classes: Vec<std::rc::Weak<Obj>>,
    pub interned: RefCell<HashMap<String, std::rc::Weak<Obj>>>,
    pub code_cache: Vec<std::cell::OnceCell<V>>,
    pub frame_template: V,
    pub formal_names: RefCell<HashMap<String, V>>,
    pub program: metadata::Loaded,
    pub entries: Vec<Native>,
    pub constants: Vec<std::cell::OnceCell<V>>,
    pub builtins: V,
    pub modules: V,
    pub lazy_modules: V,
    pub lazy_filter: V,
    pub lazy_all: bool,
    pub classes: HashMap<String, V>,
    pub descriptors_by_name: RefCell<HashMap<String, V>>,
    pub abc_registry: Vec<(std::rc::Weak<Obj>, std::rc::Weak<Obj>)>,
    pub abc_token: i64,
    pub context: V,
    pub handled: Vec<V>,
    pub stack: Vec<StackEntry>,
    pub next_frame: u64,
    pub origin_depth: usize,
    pub unsupported: V,
    pub repr_stack: HashSet<u64>,
    pub parameter_stack: HashSet<u64>,
    pub comparisons: HashSet<(u64, u64)>,
    stack_floor: usize,
    pub recursion_limit: usize,
    pub max_digits: usize,
    pub switch_interval_us: u64,
    pub argv: Vec<String>,
    pub base: std::path::PathBuf,
    pub image: Option<std::path::PathBuf>,
    pub stdin: V,
    pub stdout: V,
    pub stderr: V,
    pub tracing: tracing::Hooks,
    pub depth: usize,
    pub hash_depth: usize,
    pub scheduler: tasks::Scheduler,
    pub asyncgen_hooks: [V; 2],
    pub finalizing: bool,
    pub audit_hooks: Vec<V>,
    pub fork_hooks: [Vec<V>; 3],
    pub signals: signals::Signals,
    pub descriptors: HashMap<i32, descriptors::Handle>,
    pub io_workers: stdlib::IoWorkers,
    pub children: HashSet<i32>,
    pub lineage: stdlib::ProcessLineage,
    pub uuid_clock: stdlib::uuid::Clock,
    pub system_log: stdlib::syslog::Log,
    pub no_default: V,
    pub placeholder: V,
    pub at_exit: Vec<Rc<(V, Vec<V>, Kw)>>,
}
impl Vm {
    #[inline]
    pub fn stack_exhausted(&self) -> bool {
        let marker = 0_u8;
        std::ptr::addr_of!(marker).addr() <= self.stack_floor
    }
    pub fn new(
        program: metadata::Loaded,
        entries: Vec<Native>,
        argv: Vec<String>,
        stack_floor: usize,
    ) -> Self {
        let constants = (0..program.literals.len())
            .map(|_| std::cell::OnceCell::new())
            .collect();
        let interned = RefCell::default();
        let formal_names = RefCell::default();
        let image = argv.first().and_then(|p| std::fs::canonicalize(p).ok());
        let base = files::program_base(&argv);
        let mut vm = Self {
            mixed_classes: vec![],
            formal_names,
            frame_template: Self::frame_attributes(),
            code_cache: (0..program.functions.len())
                .map(|_| std::cell::OnceCell::new())
                .collect(),
            interned,
            base,
            program,
            entries,
            constants,
            builtins: V::dict(),
            modules: V::dict(),
            lazy_modules: V::set(false),
            lazy_filter: V::NONE,
            lazy_all: false,
            classes: HashMap::new(),
            descriptors_by_name: RefCell::default(),
            abc_registry: vec![],
            abc_token: 0,
            context: V::dict(),
            handled: vec![],
            stack: vec![],
            next_frame: 0,
            origin_depth: 0,
            unsupported: V::NONE,
            repr_stack: HashSet::new(),
            parameter_stack: HashSet::new(),
            comparisons: HashSet::new(),
            stack_floor,
            recursion_limit: 1000,
            switch_interval_us: 5000,
            max_digits: 4300,
            argv,
            image,
            stdin: files::standard(0),
            stdout: files::standard(1),
            stderr: files::standard(2),
            tracing: tracing::Hooks::default(),
            depth: 0,
            hash_depth: 0,
            scheduler: tasks::Scheduler::default(),
            asyncgen_hooks: Default::default(),
            finalizing: false,
            audit_hooks: vec![],
            fork_hooks: Default::default(),
            signals: signals::Signals::default(),
            descriptors: HashMap::new(),
            io_workers: Default::default(),
            children: HashSet::new(),
            lineage: Default::default(),
            uuid_clock: Default::default(),
            system_log: Default::default(),
            at_exit: vec![],
            placeholder: V::new(Obj::Sentinel("Placeholder".into())),
            no_default: V::new(Obj::Sentinel("typing.NoDefault".into())),
        };
        vm.init_builtins();
        vm
    }
    pub fn builtin(&self, name: &str) -> Py {
        self.builtins
            .attr(name)
            .ok_or_else(|| fault::undefined_name(name))
    }
    pub fn resolve_builtin(&mut self, name: &str) -> Py {
        if let Some(v) = self.builtins.attr(name) {
            return Ok(v);
        }
        // A dictionary exposed through builtins.__dict__ can have an
        // equivalent non-string key. Comparing it can re-enter Python code.
        self.lookup(&self.builtins.clone(), &V::str(name))?
            .ok_or_else(|| fault::undefined_name(name))
    }
    pub fn run(&mut self) -> i32 {
        let exit_code = match self.run_entry() {
            Ok(_) => 0,
            Err(e) if e.is_err("SystemExit") => self.system_exit(&e),
            Err(e) if e.is_unsupported() => 78,
            Err(e) => self.uncaught_exception(&e),
        };
        self.run_exit_callbacks();
        self.finalizing = true;
        gc::shutdown(self);
        if !self.unsupported.is_none() {
            let e = self.unsupported.clone();
            let f = e.fault().expect("unsupported is a native fault");
            let trace = f.trace.borrow();
            let sites = trace
                .iter()
                .map(|p| serde_json::json!({"file":p.file,"function":p.name,"line":p.line}))
                .collect::<Vec<_>>();
            let first = f.first();
            let detail = first.as_str().unwrap_or("unsupported operation");
            let dynamic = detail
                .strip_prefix("dynamic builtin ")
                .and_then(|s| s.split_whitespace().next());
            let diagnostic = serde_json::json!({"kind":"Unsupported","code":if dynamic.is_some(){"R301"}else{"R300"},
                "target":dynamic,"message":detail,"site":sites.first(),"stack":sites});
            eprintln!("{diagnostic}");
            return 78;
        }
        exit_code
    }
}
