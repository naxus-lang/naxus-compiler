//! Kaleidoscope チュートリアル第3章相当の最小例:
//! 定数式 `1.0 + 2.0` を LLVM IR に落として JIT 実行する。

use inkwell::builder::Builder;
use inkwell::context::Context;
use inkwell::execution_engine::{ExecutionEngine, JitFunction};
use inkwell::module::Module;
use inkwell::values::FloatValue;
use inkwell::OptimizationLevel;

type ExprFn = unsafe extern "C" fn() -> f64;

struct KaleidoscopeJit<'ctx> {
    context: &'ctx Context,
    module: Module<'ctx>,
    builder: Builder<'ctx>,
    execution_engine: ExecutionEngine<'ctx>,
}

impl KaleidoscopeJit<'_> {
    fn compile_sum(&self, a: f64, b: f64) {
        let f64_type = self.context.f64_type();
        let function = self
            .module
            .add_function("expr", f64_type.fn_type(&[], false), None);
        let entry = self.context.append_basic_block(function, "entry");
        self.builder.position_at_end(entry);

        let lhs = f64_type.const_float(a);
        let rhs = f64_type.const_float(b);
        let sum: FloatValue = self
            .builder
            .build_float_add(lhs, rhs, "sum")
            .expect("float add");

        self.builder
            .build_return(Some(&sum))
            .expect("return from expr");
    }

    fn verify_and_dump_ir(&self) {
        if let Err(message) = self.module.verify() {
            eprintln!("{message}");
            panic!("LLVM module verification failed");
        }
        eprintln!("--- LLVM IR ---");
        self.module.print_to_stderr();
    }

    fn jit_expr(&self) -> JitFunction<'_, ExprFn> {
        self.compile_sum(1.0, 2.0);
        self.verify_and_dump_ir();
        unsafe {
            self.execution_engine
                .get_function("expr")
                .expect("JIT symbol `expr`")
        }
    }
}

fn main() {
    let context = Context::create();
    let module = context.create_module("naxus");
    let execution_engine = module
        .create_jit_execution_engine(OptimizationLevel::None)
        .expect("create JIT execution engine");

    let jit = KaleidoscopeJit {
        context: &context,
        module,
        builder: context.create_builder(),
        execution_engine,
    };

    let expr = jit.jit_expr();
    let result = unsafe { expr.call() };
    println!("JIT result: {result}");
    assert!((result - 3.0).abs() < f64::EPSILON);
}